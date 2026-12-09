use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    config::schema::{Appearance, AppearancePatch, Config, GeneralPatch},
    error::AppError,
    state::AppState,
    windows::widget,
};

#[tauri::command]
#[specta::specta]
pub fn config_get(app: AppHandle) -> Result<Config, AppError> {
    Ok(std::sync::Arc::unwrap_or_clone(
        app.state::<AppState>().config.get(),
    ))
}

#[tauri::command]
#[specta::specta]
pub fn config_take_restore_notice(app: AppHandle) -> Result<Option<String>, AppError> {
    Ok(app.state::<AppState>().config.take_restore_notice())
}

#[tauri::command]
#[specta::specta]
pub fn appearance_get(app: AppHandle) -> Result<Appearance, AppError> {
    Ok(app
        .state::<AppState>()
        .config
        .read_with(|c| c.appearance.clone()))
}

#[tauri::command]
#[specta::specta]
pub fn appearance_patch(
    window: tauri::Window,
    app: AppHandle,
    patch: AppearancePatch,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    let glass_plate_affected = patch.theme_id.is_some() || patch.glass_strength.is_some();
    let scene_changed = patch.integrate_widgets.is_some();
    app.state::<AppState>().config.mutate(|cfg| {
        cfg.appearance.apply_patch(patch);
        Ok(())
    })?;
    widget::reapply_glass_all(&app);
    if scene_changed {
        crate::desktop::fullscreen::trigger_check();
    }
    if glass_plate_affected || scene_changed {
        crate::desktop::wallpaper::trigger_refresh_debounced();
    }
    Ok(())
}

pub fn sync_autostart(app: &AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    if manager.is_enabled().ok() == Some(enabled) {
        return;
    }
    let res = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(error) = res {
        log::warn!("Kunne ikke opdatere autostart ({enabled}): {error}");
    }
}

#[tauri::command(async)]
#[specta::specta]
pub fn general_patch(
    window: tauri::Window,
    app: AppHandle,
    patch: GeneralPatch,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    let autostart_change = patch.autostart;
    let control_theme_change = patch.control_theme;
    let include_in_capture_change = patch.include_in_capture;
    let state = app.state::<AppState>();

    state.config.mutate(|cfg| {
        cfg.general.apply_patch(patch);
        Ok(())
    })?;

    if let Some(enabled) = autostart_change {
        sync_autostart(&app, enabled);
    }

    if let Some(include) = include_in_capture_change {
        let handle = app.clone();
        if let Err(error) = crate::desktop::run_on_ui_thread_sync(&app, move || {
            crate::desktop::capture_protection::set_include_in_capture(include);
            widget::reapply_glass_all(&handle);
        }) {
            log::warn!("Kunne ikke opdatere capturebeskyttelse på UI-tråden: {error}");
        }
    }

    if let Some(theme) = control_theme_change {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(control) = handle.get_webview_window("control") {
                crate::windows::control::apply_theme(&control, theme);
            }
        });
    }

    Ok(())
}

#[tauri::command(async)]
#[specta::specta]
pub fn onboarding_complete(window: tauri::Window, app: AppHandle) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    let state = app.state::<AppState>();
    state.config.mutate(|cfg| {
        cfg.onboarded = true;
        Ok(())
    })?;
    state.config.flush()?;
    let autostart = state.config.get().general.autostart;
    sync_autostart(&app, autostart);
    Ok(())
}
