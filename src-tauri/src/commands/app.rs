use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    sync::LazyLock,
    time::{Duration, Instant},
};
use tauri_specta::Event as _;

use sysinfo::{CpuRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::{
    config::schema::{Config, General, WallpaperConfig, WeatherConfig},
    desktop::{drag, fullscreen},
    error::AppError,
    providers::scheduler::{ProviderKind, ProviderSnapshot, Scheduler},
    state::{AppState, AppStats, AppStatus, AppVisible},
    windows::{control, widget},
};

#[tauri::command(async)]
#[specta::specta]
pub fn provider_subscribe(
    window: tauri::Window,
    kind: ProviderKind,
    key: Option<String>,
) -> Result<Option<ProviderSnapshot>, AppError> {
    let scheduler = window.state::<Scheduler>();
    Ok(scheduler.subscribe(window.label().to_string(), kind, key))
}

#[tauri::command(async)]
#[specta::specta]
pub fn provider_unsubscribe(
    window: tauri::Window,
    kind: ProviderKind,
    key: Option<String>,
) -> Result<(), AppError> {
    let scheduler = window.state::<Scheduler>();
    scheduler.unsubscribe(window.label(), kind, key);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn app_open_control(app: AppHandle, route: Option<String>) -> Result<(), AppError> {
    control::open(&app, route)
}

#[tauri::command]
#[specta::specta]
pub fn app_toggle_devtools(window: tauri::WebviewWindow) {
    // DevTools er kun tilgængelige i debug-builds (se Cargo.toml: `tauri` bygges
    // uden `devtools`-featuren). Kommandoen bliver stående i IPC-kontrakten, så
    // bindings og genvej ikke ændrer sig, men den er en no-op i release.
    #[cfg(debug_assertions)]
    {
        if window.is_devtools_open() {
            window.close_devtools();
        } else {
            window.open_devtools();
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = window;
}

#[tauri::command]
#[specta::specta]
pub fn app_quit(window: tauri::Window, app: AppHandle) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    quit_app(&app);
    Ok(())
}

pub fn quit_app(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state
            .quitting
            .store(true, std::sync::atomic::Ordering::Release);
    }
    // The updater can call this from a worker. Only the event-loop thread may
    // release the WinEvent hook and destroy the desktop watcher window.
    app.exit(0);
}

#[tauri::command]
#[specta::specta]
pub fn app_set_visible(
    window: tauri::Window,
    app: AppHandle,
    visible: bool,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    set_widgets_visible(&app, visible)
}

pub fn set_widgets_visible(app: &AppHandle, visible: bool) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    if !visible && state.edit_mode.load(std::sync::atomic::Ordering::Acquire) {
        drag::set_edit_mode(app, false)?;
    }
    state
        .widgets_visible
        .store(visible, std::sync::atomic::Ordering::Release);
    widget::set_all_visible(app, visible);
    crate::desktop::hover::poke();
    fullscreen::recompute_pause(app);
    if let Err(error) = crate::events::AppVisibleEvent(AppVisible { visible }).emit(app) {
        log::warn!(target: "cmd", "Kunne ikke sende app://visible: {error}");
    }
    crate::tray::sync(app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn app_set_paused(window: tauri::Window, app: AppHandle, paused: bool) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    set_manual_paused(&app, paused);
    Ok(())
}

pub fn set_manual_paused(app: &AppHandle, paused: bool) {
    let state = app.state::<AppState>();
    state
        .manual_paused
        .store(paused, std::sync::atomic::Ordering::Release);
    fullscreen::recompute_pause(app);
}

#[tauri::command]
#[specta::specta]
pub fn app_status(app: AppHandle) -> Result<AppStatus, AppError> {
    let state = app.state::<AppState>();
    let eff = state.effective_pause.read().clone();
    Ok(AppStatus {
        visible: state
            .widgets_visible
            .load(std::sync::atomic::Ordering::Acquire),
        paused: eff.paused,
        reason: eff.reason,
        edit_mode: state.edit_mode.load(std::sync::atomic::Ordering::Acquire),
        is_windows_11: crate::desktop::glass::is_windows_11(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn app_stats(app: AppHandle) -> Result<AppStats, AppError> {
    let warmup_app = app.clone();
    let needs_warmup = crate::commands::blocking("app_stats_warmup", move || {
        let state = warmup_app.state::<AppState>();
        let mut guard = state.process_monitor.lock();
        if guard.is_none() {
            let mut sys = System::new_with_specifics(
                RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing()),
            )
            .map_err(|err| AppError::Other(format!("Kunne ikke læse procesdata: {err}")))?;
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
            *guard = Some(sys);
            Ok(true)
        } else {
            Ok(false)
        }
    })
    .await?;

    if needs_warmup {
        tokio::time::sleep(Duration::from_millis(120)).await;
    }

    crate::commands::blocking("app_stats_sample", move || {
        let state = app.state::<AppState>();
        let mut guard = state.process_monitor.lock();
        let sys = guard
            .as_mut()
            .ok_or_else(|| AppError::Other("Procesovervågning ikke initialiseret".into()))?;
        let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
        let root_pid = Pid::from_u32(std::process::id());

        // En fuld optælling af systemets processer er den dyre del, så den læses
        // kun med mellemrum. Ellers genopfriskes appens egen procestree alene;
        // et nyt barn (fx et nyt widget-renderer) dukker op ved næste fulde scan.
        let full_scan_due = {
            let mut last = LAST_FULL_PROCESS_SCAN.lock();
            let due = last.is_none_or(|at| at.elapsed() >= FULL_PROCESS_SCAN_EVERY);
            if due {
                *last = Some(Instant::now());
            }
            due
        };
        if full_scan_due {
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        } else {
            let known: Vec<Pid> = process_tree(sys, root_pid).into_iter().collect();
            sys.refresh_processes_specifics(ProcessesToUpdate::Some(&known), true, kind);
        }
        let tree = process_tree(sys, root_pid);

        let processes = sys.processes();
        let mut total_mem: u64 = 0;
        let mut total_cpu: f32 = 0.0;
        for pid in tree {
            if let Some(proc_info) = processes.get(&pid) {
                total_mem = total_mem.saturating_add(proc_info.memory());
                total_cpu += proc_info.cpu_usage();
            }
        }

        let core_count = sys.cpus().len().max(1) as f32;
        let cpu_pct = (total_cpu / core_count).clamp(0.0, 100.0);

        Ok(AppStats {
            cpu_pct,
            mem_bytes: total_mem,
        })
    })
    .await
}

/// Hvor tit hele proceslisten læses. Mellem de scans genopfriskes kun appens
/// egen procestree.
const FULL_PROCESS_SCAN_EVERY: Duration = Duration::from_secs(15);
static LAST_FULL_PROCESS_SCAN: LazyLock<parking_lot::Mutex<Option<Instant>>> =
    LazyLock::new(|| parking_lot::Mutex::new(None));

/// Alle efterkommere af appens hovedproces (den kører også WebView2-vinduerne
/// og den forhøjede sensors-helper).
fn process_tree(sys: &System, root: Pid) -> HashSet<Pid> {
    let processes = sys.processes();
    let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (&pid, proc_info) in processes {
        if let Some(parent_pid) = proc_info.parent() {
            children.entry(parent_pid).or_default().push(pid);
        }
    }
    let mut tree: HashSet<Pid> = HashSet::new();
    let mut queue: VecDeque<Pid> = VecDeque::new();
    tree.insert(root);
    queue.push_back(root);
    while let Some(cur) = queue.pop_front() {
        if let Some(kids) = children.get(&cur) {
            for &kid in kids {
                if tree.insert(kid) {
                    queue.push_back(kid);
                }
            }
        }
    }
    tree
}

#[tauri::command]
#[specta::specta]
pub fn app_open_folder(
    window: tauri::Window,
    app: AppHandle,
    kind: String,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    let dir = match kind.as_str() {
        "logs" => crate::paths::logs_dir(),
        "data" => crate::paths::data_root(),
        _ => return Err(AppError::InvalidInput("Ukendt mappetype".into())),
    };
    fs::create_dir_all(&dir).map_err(AppError::ConfigWrite)?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|err| AppError::Other(format!("Kunne ikke åbne mappen: {err}")))?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn app_reset(window: tauri::Window, app: AppHandle) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    app.state::<super::central::ProfileLogin>().clear()?;
    let state = app.state::<AppState>();
    if state.edit_mode.load(std::sync::atomic::Ordering::Acquire) {
        drag::set_edit_mode(&app, false)?;
    }

    widget::close_all(&app);
    wait_for_widget_windows_closed(&app).await;

    let notes_dir = state.config.notes_dir();
    if notes_dir.exists() {
        if let Ok(entries) = fs::read_dir(&notes_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) == Some("txt") {
                    let _ = fs::remove_file(p);
                }
            }
        }
    }

    crate::wallpaper::stop_all(&app);
    crate::desktop::backdrop::clear_cached_state();
    state.cluster_sizes.write().clear();
    state.removed_history.lock().clear();
    state
        .widgets_visible
        .store(true, std::sync::atomic::Ordering::Release);
    state
        .manual_paused
        .store(false, std::sync::atomic::Ordering::Release);
    if let Err(err) = crate::events::AppVisibleEvent(AppVisible { visible: true }).emit(&app) {
        log::warn!("Kunne ikke sende app://visible: {err}");
    }

    state.config.mutate_and_flush(|cfg| {
        *cfg = Config {
            version: crate::config::schema::CONFIG_VERSION,
            general: General::default(),
            appearance: crate::config::schema::Appearance::default(),
            weather: WeatherConfig::default(),
            wallpaper: WallpaperConfig::default(),
            widgets: Vec::new(),
            onboarded: false,
        };
        Ok(())
    })?;
    let next = state.config.get();
    let include_in_capture = next.general.include_in_capture;
    if let Err(error) = crate::desktop::run_on_ui_thread_sync(&app, move || {
        crate::desktop::capture_protection::set_include_in_capture(include_in_capture);
    }) {
        log::warn!("Kunne ikke nulstille capturebeskyttelse på UI-tråden: {error}");
    }
    crate::commands::config::sync_autostart(&app, next.general.autostart);
    fullscreen::recompute_pause(&app);
    crate::tray::sync(&app);

    Ok(())
}

async fn wait_for_widget_windows_closed(app: &AppHandle) {
    for _ in 0..30 {
        let any_open = app
            .webview_windows()
            .keys()
            .any(|label| label.starts_with("w-"));
        if !any_open {
            return;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}
