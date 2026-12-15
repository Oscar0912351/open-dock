mod commands;
pub mod config;
pub mod desktop;
pub mod elevation;
pub mod error;
pub mod events;
mod ipc_bindings;
mod paths;
pub mod providers;
mod state;
mod tray;
pub mod update;
pub mod util;
pub mod wallpaper;
mod windows;

use config::store::ConfigStore;
use desktop::monitors::{list_tauri_monitors, MonitorInfo};
use log::{error, warn, LevelFilter};
use state::AppState;
use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{Target, TargetKind};

fn shutdown_app(app: &tauri::AppHandle) {
    static SHUTDOWN_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if SHUTDOWN_DONE.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }

    if let Some(state) = app.try_state::<AppState>() {
        if let Err(error) = state.config.flush() {
            error!("Kunne ikke gemme konfiguration ved lukning: {error:?}");
        }
    }
    if let Some(timers) = app.try_state::<providers::timer::TimerManager>() {
        timers.flush();
    }
    if let Some(scheduler) = app.try_state::<providers::scheduler::Scheduler>() {
        scheduler.shutdown();
    }
    desktop::shutdown();
    providers::cpu_sensor::shutdown();
}

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("ukendt panic-payload");
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "ukendt lokation".to_string());
        error!(target: "panic", "Panic på tråd '{thread_name}' ved {loc}: {payload}");

        let log_dir = paths::data_root().join("logs");
        if std::fs::create_dir_all(&log_dir).is_ok() {
            let panic_log = log_dir.join("panic.log");
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(panic_log)
            {
                use std::io::Write;
                let _ = writeln!(file, "[{ts}] thread={thread_name} at={loc} msg={payload}");
                let _ = file.flush();
            }
        }
        prev(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    providers::cpu_sensor::maybe_handle_cli_action();
    install_panic_hook();

    let log_level = if cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    };
    let mut log_targets = vec![Target::new(TargetKind::LogDir {
        file_name: Some("open-dock".into()),
    })];
    if cfg!(debug_assertions) {
        log_targets.push(Target::new(TargetKind::Stdout));
    }

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Err(error) = windows::control::open(app, None) {
                warn!("Kunne ikke åbne kontrolcentret fra single-instance: {error:?}");
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log_level)
                .targets(log_targets)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(ipc_bindings::builder().invoke_handler())
        .setup(|app| {
            ipc_bindings::builder().mount_events(app.handle());
            if let Ok(resource_dir) = app.path().resource_dir() {
                providers::cpu_sensor::configure(resource_dir);
            }
            paths::migrate_storage();
            update::cleanup_orphaned_installers();
            log::info!(
                "Open Dock starter (elevated={})",
                elevation::process_is_elevated()
            );

            let snapshots = list_tauri_monitors(app.handle());
            let initial_primary = snapshots
                .iter()
                .find(|m| m.is_primary)
                .or_else(|| snapshots.first())
                .map(MonitorInfo::from_snapshot);

            let config_store = ConfigStore::load(app.handle(), initial_primary.as_ref());
            let initial_cfg = config_store.get();
            let onboarded = initial_cfg.onboarded;
            let initial_autostart = initial_cfg.general.autostart;
            desktop::capture_protection::set_include_in_capture(
                initial_cfg.general.include_in_capture,
            );
            app.manage(AppState::new(config_store, Vec::new()));
            app.manage(update::UpdateTracker::default());
            app.manage(commands::central::ProfileLogin::default());
            let scheduler = providers::scheduler::Scheduler::new(app.handle().clone());
            scheduler.discord().configure(app.handle());
            app.manage(scheduler);
            providers::timer::install(app.handle());

            desktop::install(app.handle())?;
            wallpaper::install(app.handle());
            tray::install(app.handle())?;
            windows::widget::spawn_all(app.handle())?;
            update::install_background_check(app.handle());

            let launched_via_autostart = std::env::args().any(|arg| arg == "--autostart");
            if onboarded && (launched_via_autostart || !cfg!(debug_assertions)) {
                commands::config::sync_autostart(app.handle(), initial_autostart);
            }
            if !launched_via_autostart || !onboarded {
                if let Err(error) = windows::control::open(app.handle(), None) {
                    warn!("Kunne ikke åbne kontrolvinduet under opstart: {error:?}");
                }
            }
            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if id.starts_with("ctx:") {
                windows::menu::handle_event(app, id);
            } else if id.starts_with("tray:") {
                tray::handle_menu_event(app, id);
            }
        })
        .on_window_event(|window, event| {
            if window.label() == "control" {
                if matches!(
                    event,
                    WindowEvent::Focused(_)
                        | WindowEvent::CloseRequested { .. }
                        | WindowEvent::Destroyed
                ) {
                    desktop::fullscreen::trigger_check();
                }
                if let WindowEvent::CloseRequested { .. } = event {
                    windows::control::notify_closed_to_tray(window.app_handle());
                }
            }
            if matches!(event, WindowEvent::Destroyed) {
                if let Some(scheduler) = window
                    .app_handle()
                    .try_state::<providers::scheduler::Scheduler>()
                {
                    scheduler.unsubscribe_window(window.label());
                }
            }
        })
        .build(tauri::generate_context!());

    match result {
        Ok(app) => app.run(|app_handle, event| match event {
            tauri::RunEvent::ExitRequested { api, .. } => {
                let quitting = app_handle
                    .try_state::<AppState>()
                    .map(|s| s.quitting.load(std::sync::atomic::Ordering::Acquire))
                    .unwrap_or(true);
                if quitting {
                    shutdown_app(app_handle);
                } else {
                    api.prevent_exit();
                }
            }
            tauri::RunEvent::Exit => {
                shutdown_app(app_handle);
            }
            _ => {}
        }),
        Err(error) => error!("Open Dock stoppede med en fejl: {error}"),
    }
}
