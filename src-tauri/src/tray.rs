use std::sync::{atomic::Ordering, OnceLock};

use parking_lot::Mutex;
use tauri::{
    image::Image,
    menu::{Menu, MenuBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

use crate::{
    commands,
    config::schema::{Language, WidgetKind},
    desktop::{drag, zorder},
    error::AppError,
    state::AppState,
    windows::{control, widget},
};

const TRAY_ID: &str = "open-dock-tray";
const ICON_SIZE: u32 = 32;
const SUPERSAMPLE: u32 = 4;

#[derive(Clone, PartialEq, Eq)]
struct TraySyncKey {
    language: Language,
    edit_mode: bool,
    visible: bool,
    widget_count: usize,
    minimized: Vec<(String, WidgetKind)>,
    paused: bool,
    update_ready: bool,
}

static LAST_KEY: OnceLock<Mutex<Option<TraySyncKey>>> = OnceLock::new();
static TRAY_ICONS: OnceLock<(Vec<u8>, Vec<u8>)> = OnceLock::new();

pub fn install(app: &AppHandle) -> Result<(), AppError> {
    let key = current_key(app);
    let menu = build_menu(app, &key)?;
    let icon = tray_icon_image(key.paused);
    let tip = tooltip_text(key.language, key.paused);

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip(tip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                if let Err(error) = control::open(tray.app_handle(), None) {
                    log::warn!(target: "tray", "Kunne ikke åbne kontrolcentret fra tray: {error:?}");
                }
            }
            _ => {}
        })
        .build(app)?;

    *last_key_lock().lock() = Some(key);
    Ok(())
}

pub fn sync(app: &AppHandle) {
    if app.tray_by_id(TRAY_ID).is_none() {
        return;
    }
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        sync_on_main_thread(&handle);
    }) {
        log::warn!(target: "tray", "Kunne ikke planlægge tray-opdatering: {error}");
    }
}

fn sync_on_main_thread(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let next = current_key(app);
    {
        let guard = last_key_lock().lock();
        if guard.as_ref() == Some(&next) {
            return;
        }
    }

    if let Err(error) = tray.set_icon(Some(tray_icon_image(next.paused))) {
        log::warn!(target: "tray", "Kunne ikke opdatere tray-ikon: {error}");
    }
    if let Err(error) = tray.set_tooltip(Some(tooltip_text(next.language, next.paused))) {
        log::warn!(target: "tray", "Kunne ikke opdatere tray-tooltip: {error}");
    }
    match build_menu(app, &next) {
        Ok(menu) => {
            if let Err(error) = tray.set_menu(Some(menu)) {
                log::warn!(target: "tray", "Kunne ikke opdatere tray-menu: {error}");
                return;
            }
        }
        Err(error) => {
            log::warn!(target: "tray", "Kunne ikke bygge tray-menu: {error:?}");
            return;
        }
    }

    *last_key_lock().lock() = Some(next);
}

pub fn handle_menu_event(app: &AppHandle, menu_id: &str) {
    match menu_id {
        "tray:open" | "tray:settings" => {
            let route = (menu_id == "tray:settings").then(|| "/settings".to_string());
            if let Err(error) = control::open(app, route) {
                log::warn!(target: "tray", "Kunne ikke åbne kontrolcentret: {error:?}");
            }
        }
        "tray:restore" => {
            if let Err(error) = commands::app::set_widgets_visible(app, true) {
                log::warn!(target: "tray", "Kunne ikke gendanne widgets: {error:?}");
            }
        }
        "tray:edit" => {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let next = !state.edit_mode.load(Ordering::Acquire);
                if let Err(error) = drag::set_edit_mode(&handle, next) {
                    log::warn!(target: "tray", "Kunne ikke skifte redigeringstilstand: {error:?}");
                }
            });
        }
        "tray:visible" => {
            let visible = app
                .state::<AppState>()
                .widgets_visible
                .load(Ordering::Acquire);
            if let Err(error) = commands::app::set_widgets_visible(app, !visible) {
                log::warn!(target: "tray", "Kunne ikke skifte widget-synlighed: {error:?}");
            }
        }
        "tray:pause" => {
            let manual = app
                .state::<AppState>()
                .manual_paused
                .load(Ordering::Acquire);
            commands::app::set_manual_paused(app, !manual);
        }
        "tray:add:cluster:allInOne" => {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                ensure_widgets_visible(&handle);
                if let Err(error) =
                    commands::widgets::add_cluster_preset_internal(&handle, "allInOne", None)
                {
                    log::warn!(target: "tray", "Kunne ikke tilføje gruppen Alt i én: {error:?}");
                }
            });
        }
        "tray:update:check" => {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let lang = handle
                    .state::<AppState>()
                    .config
                    .read_with(|c| c.general.language);
                match crate::update::check_and_stage(&handle).await {
                    Ok(status) => notify_update_outcome(&handle, lang, &status),
                    Err(err) => {
                        log::warn!(target: "tray", "Opdateringstjek fra tray fejlede: {err:?}");
                        let body = match lang {
                            Language::Da => format!("Kunne ikke søge efter opdatering: {}", err),
                            Language::En => format!("Could not check for update: {}", err),
                        };
                        notify(&handle, &body);
                    }
                }
                crate::tray::sync(&handle);
            });
        }
        "tray:update:install" => {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let lang = handle
                    .state::<AppState>()
                    .config
                    .read_with(|c| c.general.language);
                if let Err(err) = crate::update::install(&handle).await {
                    log::warn!(target: "tray", "Install af opdatering fra tray fejlede: {err:?}");
                    let body = match lang {
                        Language::Da => format!("Opdateringen kunne ikke installeres: {}", err),
                        Language::En => format!("The update could not be installed: {}", err),
                    };
                    notify(&handle, &body);
                }
                crate::tray::sync(&handle);
            });
        }
        "tray:quit" => {
            commands::app::quit_app(app);
        }
        other => {
            if let Some(label) = other.strip_prefix("tray:restore:") {
                if let Some(window) = app.get_webview_window(label) {
                    if let Err(error) = widget::set_minimized(&window, false) {
                        log::warn!(target: "tray", "Kunne ikke gendanne {label}: {error:?}");
                        notify(app, copy_for(current_key(app).language).restore_failed);
                    }
                }
                return;
            }
            if let Some(kind_str) = other.strip_prefix("tray:add:") {
                if let Some(kind) = parse_add_kind(kind_str) {
                    let kind_label = kind_str.to_string();
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        ensure_widgets_visible(&handle);
                        if let Err(error) = commands::widgets::add_widget_internal(
                            &handle,
                            kind,
                            kind.default_size(),
                            None,
                        ) {
                            log::warn!(target: "tray", "Kunne ikke tilføje widget {kind_label}: {error:?}");
                        }
                    });
                }
            }
        }
    }
}

fn ensure_widgets_visible(app: &AppHandle) {
    let visible = app
        .state::<AppState>()
        .widgets_visible
        .load(Ordering::Acquire);
    if !visible {
        if let Err(error) = commands::app::set_widgets_visible(app, true) {
            log::warn!(target: "tray", "Kunne ikke vise widgets: {error:?}");
        }
    }
}

/// Om trackeren har en verificeret installer klar — styrer om tray-punktet
/// siger "Søg efter opdatering" eller "Installer opdatering og genstart".
pub(crate) fn update_ready_for_tray(app: &AppHandle) -> bool {
    app.try_state::<crate::update::UpdateTracker>()
        .map(|tracker| {
            update_ready_from_state(
                tracker.staged.lock().is_some(),
                tracker.last.lock().as_ref().map(|s| s.state),
            )
        })
        .unwrap_or(false)
}

fn update_ready_from_state(
    staged: bool,
    last_state: Option<crate::update::UpdateCheckState>,
) -> bool {
    staged || last_state == Some(crate::update::UpdateCheckState::Ready)
}

fn notify(app: &AppHandle, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    if let Err(err) = app
        .notification()
        .builder()
        .title("Open Dock")
        .body(body)
        .show()
    {
        log::warn!(target: "tray", "Kunne ikke vise notifikation: {err}");
    }
}

/// Notifikation efter et manuelt opdateringstjek fra tray. Ready notificerer
/// update.rs selv (notify_ready), så den ikke skal med her.
fn notify_update_outcome(app: &AppHandle, lang: Language, status: &crate::update::UpdateStatus) {
    let body = match status.state {
        crate::update::UpdateCheckState::Ready => return,
        crate::update::UpdateCheckState::UpToDate => match lang {
            Language::Da => "Du har den nyeste version.".to_string(),
            Language::En => "You have the latest version.".to_string(),
        },
        crate::update::UpdateCheckState::Dev => match lang {
            Language::Da => "Opdateringer virker kun i den installerede app.".to_string(),
            Language::En => "Updates only work in the installed app.".to_string(),
        },
        crate::update::UpdateCheckState::Available
        | crate::update::UpdateCheckState::Downloading => match lang {
            Language::Da => "Opdateringen hentes — du får besked når den er klar.".to_string(),
            Language::En => {
                "The update is downloading — you will be notified when it is ready.".to_string()
            }
        },
        crate::update::UpdateCheckState::Failed => match lang {
            Language::Da => "Opdateringen kunne ikke hentes. Prøv igen senere.".to_string(),
            Language::En => "The update could not be downloaded. Try again later.".to_string(),
        },
    };
    notify(app, &body);
}

fn parse_add_kind(raw: &str) -> Option<WidgetKind> {
    match raw {
        "clock" => Some(WidgetKind::Clock),
        "nowPlaying" => Some(WidgetKind::NowPlaying),
        "system" => Some(WidgetKind::System),
        "weather" => Some(WidgetKind::Weather),
        "note" => Some(WidgetKind::Note),
        "discord" => Some(WidgetKind::Discord),
        "timer" => Some(WidgetKind::Timer),
        "agents" => Some(WidgetKind::Agents),
        _ => None,
    }
}

fn last_key_lock() -> &'static Mutex<Option<TraySyncKey>> {
    LAST_KEY.get_or_init(|| Mutex::new(None))
}

fn current_key(app: &AppHandle) -> TraySyncKey {
    let state = app.state::<AppState>();
    let cfg = state.config.get();
    let update_ready = update_ready_for_tray(app);
    let minimized = zorder::minimized_labels();
    TraySyncKey {
        language: cfg.general.language,
        edit_mode: state.edit_mode.load(Ordering::Acquire),
        visible: state.widgets_visible.load(Ordering::Acquire),
        widget_count: cfg.widgets.len(),
        minimized: cfg
            .widgets
            .iter()
            .filter_map(|widget| {
                let label = widget.window_label();
                minimized.contains(&label).then_some((label, widget.kind))
            })
            .collect(),
        paused: state.paused.load(Ordering::Acquire),
        update_ready,
    }
}

fn tooltip_text(lang: Language, paused: bool) -> &'static str {
    match (lang, paused) {
        (Language::Da, false) => "Open Dock",
        (Language::Da, true) => "Open Dock – på pause",
        (Language::En, false) => "Open Dock",
        (Language::En, true) => "Open Dock – paused",
    }
}

struct TrayCopy {
    open: &'static str,
    settings: &'static str,
    restore: &'static str,
    restore_many: &'static str,
    restore_all: &'static str,
    restore_failed: &'static str,
    edit: &'static str,
    finish_edit: &'static str,
    hide_widgets: &'static str,
    show_widgets: &'static str,
    pause: &'static str,
    resume: &'static str,
    add_widget: &'static str,
    clock: &'static str,
    now_playing: &'static str,
    system: &'static str,
    weather: &'static str,
    note: &'static str,
    discord: &'static str,
    timer: &'static str,
    agents: &'static str,
    cluster: &'static str,
    all_in_one: &'static str,
    update_check: &'static str,
    update_install: &'static str,
    quit: &'static str,
}

fn copy_for(lang: Language) -> TrayCopy {
    match lang {
        Language::Da => TrayCopy {
            open: "Åbn Open Dock",
            settings: "Indstillinger",
            restore: "Gendan widget",
            restore_many: "Gendan widgets",
            restore_all: "Gendan alle",
            restore_failed: "Widgetten kunne ikke gendannes. Prøv igen.",
            edit: "Flyt widgets",
            finish_edit: "Afslut flytning",
            hide_widgets: "Skjul alle widgets",
            show_widgets: "Vis alle widgets",
            pause: "Sæt widgets på pause",
            resume: "Genoptag widgets",
            add_widget: "Tilføj widget",
            clock: "Ur",
            now_playing: "Afspiller",
            system: "System",
            weather: "Vejr",
            note: "Note",
            discord: "Discord",
            timer: "Timer",
            agents: "AI-agenter",
            cluster: "Widgetgruppe",
            all_in_one: "Alt i én",
            update_check: "Søg efter opdatering",
            update_install: "Installer opdatering og genstart",
            quit: "Afslut Open Dock",
        },
        Language::En => TrayCopy {
            open: "Show Open Dock",
            settings: "Settings",
            restore: "Restore widget",
            restore_many: "Restore widgets",
            restore_all: "Restore all",
            restore_failed: "Could not restore the widget. Please try again.",
            edit: "Edit layout",
            finish_edit: "Finish editing",
            hide_widgets: "Hide all widgets",
            show_widgets: "Show all widgets",
            pause: "Pause widgets",
            resume: "Resume widgets",
            add_widget: "Add widget",
            clock: "Clock",
            now_playing: "Player",
            system: "System",
            weather: "Weather",
            note: "Note",
            discord: "Discord",
            timer: "Timer",
            agents: "AI Agents",
            cluster: "Widget group",
            all_in_one: "All in one",
            update_check: "Check for update",
            update_install: "Install update and restart",
            quit: "Quit Open Dock",
        },
    }
}

impl TrayCopy {
    fn widget_name(&self, kind: WidgetKind) -> &'static str {
        match kind {
            WidgetKind::Clock => self.clock,
            WidgetKind::NowPlaying => self.now_playing,
            WidgetKind::System => self.system,
            WidgetKind::Weather => self.weather,
            WidgetKind::Note => self.note,
            WidgetKind::Discord => self.discord,
            WidgetKind::Timer => self.timer,
            WidgetKind::Agents => self.agents,
            WidgetKind::Cluster => self.cluster,
        }
    }
}

fn build_menu(app: &AppHandle, key: &TraySyncKey) -> Result<Menu<Wry>, AppError> {
    let copy = copy_for(key.language);
    let mut menu = MenuBuilder::new(app);
    if !key.visible {
        menu = menu.text("tray:visible", copy.show_widgets);
    } else {
        match key.minimized.as_slice() {
            [] => {}
            [(label, _)] => {
                menu = menu.text(format!("tray:restore:{label}"), copy.restore);
            }
            widgets => {
                let title = format!("{} ({})", copy.restore_many, widgets.len());
                let mut restore = SubmenuBuilder::new(app, title)
                    .text("tray:restore", copy.restore_all)
                    .separator();
                for (index, (label, kind)) in widgets.iter().enumerate() {
                    let name = copy.widget_name(*kind);
                    let text = if widgets.iter().filter(|(_, k)| k == kind).count() > 1 {
                        let n = widgets[..=index].iter().filter(|(_, k)| k == kind).count();
                        format!("{name} {n}")
                    } else {
                        name.to_string()
                    };
                    restore = restore.text(format!("tray:restore:{label}"), text);
                }
                menu = menu.item(&restore.build()?);
            }
        }
    }

    let add = SubmenuBuilder::new(app, copy.add_widget)
        .text("tray:add:clock", copy.clock)
        .text("tray:add:timer", copy.timer)
        .text("tray:add:weather", copy.weather)
        .text("tray:add:nowPlaying", copy.now_playing)
        .text("tray:add:system", copy.system)
        .text("tray:add:note", copy.note)
        .text("tray:add:discord", copy.discord)
        .text("tray:add:agents", copy.agents)
        .separator()
        .text("tray:add:cluster:allInOne", copy.all_in_one)
        .build()?;

    menu = menu
        .text("tray:open", copy.open)
        .text("tray:settings", copy.settings)
        .separator()
        .item(&add);
    if key.widget_count > 0 || key.edit_mode {
        let edit = if key.edit_mode {
            copy.finish_edit
        } else {
            copy.edit
        };
        menu = menu.text("tray:edit", edit);
    }
    if key.visible && key.widget_count > key.minimized.len() {
        menu = menu.text("tray:visible", copy.hide_widgets);
    }
    let pause = if key.paused { copy.resume } else { copy.pause };
    // Opdatering skal også virke, hvis kontrolcentret ikke kan åbne.
    let (update_id, update_text) = if key.update_ready {
        ("tray:update:install", copy.update_install)
    } else {
        ("tray:update:check", copy.update_check)
    };
    Ok(menu
        .text("tray:pause", pause)
        .separator()
        .text(update_id, update_text)
        .text("tray:quit", copy.quit)
        .build()?)
}

fn tray_icon_image(paused: bool) -> Image<'static> {
    let (normal, dimmed) = TRAY_ICONS.get_or_init(render_tray_icons);
    let rgba = if paused {
        dimmed.clone()
    } else {
        normal.clone()
    };
    Image::new_owned(rgba, ICON_SIZE, ICON_SIZE)
}

fn sd_round_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn tray_mark_coverage(x: f32, y: f32) -> f32 {
    // Three rounded bento tiles matching the Open Dock 512x512 mark
    let tl_sd = sd_round_box(x, y, 164.0, 180.0, 48.0, 64.0, 18.0);
    let tr_sd = sd_round_box(x, y, 316.0, 180.0, 80.0, 64.0, 18.0);
    let bot_sd = sd_round_box(x, y, 256.0, 332.0, 140.0, 64.0, 18.0);
    if tl_sd.min(tr_sd).min(bot_sd) <= 0.0 {
        1.0
    } else {
        0.0
    }
}

fn render_tray_icons() -> (Vec<u8>, Vec<u8>) {
    let mut normal = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);
    let mut dimmed = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);

    // Map 32x32 tray canvas onto the inner 280x280 bento block centered at (256, 256)
    let view_scale = 280.0_f32 / 28.0_f32;
    let samples = (SUPERSAMPLE * SUPERSAMPLE) as f32;

    for py in 0..ICON_SIZE {
        for px in 0..ICON_SIZE {
            let mut coverage_sum = 0.0_f32;
            for sy in 0..SUPERSAMPLE {
                let y = py as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32;
                let vy = 256.0 + (y - 16.0) * view_scale;
                for sx in 0..SUPERSAMPLE {
                    let x = px as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32;
                    let vx = 256.0 + (x - 16.0) * view_scale;
                    coverage_sum += tray_mark_coverage(vx, vy);
                }
            }

            let alpha = ((coverage_sum / samples) * 255.0).round().clamp(0.0, 255.0) as u8;
            let dim_alpha = ((alpha as f32) * 0.40).round().clamp(0.0, 255.0) as u8;
            normal.extend_from_slice(&[255, 255, 255, alpha]);
            dimmed.extend_from_slice(&[255, 255, 255, dim_alpha]);
        }
    }

    (normal, dimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_item_variant_follows_staged_state() {
        use crate::update::UpdateCheckState;
        assert!(update_ready_from_state(true, None));
        assert!(update_ready_from_state(
            false,
            Some(UpdateCheckState::Ready)
        ));
        assert!(!update_ready_from_state(
            false,
            Some(UpdateCheckState::UpToDate)
        ));
        assert!(!update_ready_from_state(
            false,
            Some(UpdateCheckState::Downloading)
        ));
        assert!(!update_ready_from_state(false, None));
    }

    #[test]
    fn renders_open_dock_tray_icons() {
        let (normal, dimmed) = render_tray_icons();
        let expected_len = (ICON_SIZE * ICON_SIZE * 4) as usize;
        assert_eq!(normal.len(), expected_len);
        assert_eq!(dimmed.len(), expected_len);

        let has_opaque_white = normal
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] == 255 && px[1] == 255 && px[2] == 255 && px[3] == 255);
        assert!(has_opaque_white);

        for (n_px, d_px) in normal
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dimmed.as_chunks::<4>().0.iter())
        {
            assert!(d_px[3] <= n_px[3]);
        }
    }
}
