use std::path::PathBuf;

use tauri::AppHandle;

use crate::{
    config::schema::{MonitorWallpaperPatch, WallpaperEngineSettingsPatch, WallpaperFit},
    error::AppError,
    wallpaper::{
        self,
        catalog::WallpaperItem,
        engine::WallpaperEngineStatus,
        library,
        quality::{self, WindowsQualityStatus},
    },
};

#[tauri::command]
#[specta::specta]
pub async fn wallpaper_catalog(app: AppHandle) -> Result<Vec<WallpaperItem>, AppError> {
    crate::commands::blocking("wallpaper_catalog", move || library::build_catalog(&app)).await
}

#[tauri::command]
#[specta::specta]
pub async fn wallpaper_apply(
    window: tauri::Window,
    app: AppHandle,
    wallpaper_id: String,
    monitor: Option<String>,
    fit: Option<WallpaperFit>,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    wallpaper::apply_wallpaper(&app, wallpaper_id, monitor, fit).await
}

#[tauri::command]
#[specta::specta]
pub fn wallpaper_update_assignment(
    window: tauri::Window,
    app: AppHandle,
    monitor: Option<String>,
    patch: MonitorWallpaperPatch,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    wallpaper::update_assignment(&app, monitor, patch)
}

#[tauri::command]
#[specta::specta]
pub fn wallpaper_engine_patch(
    window: tauri::Window,
    app: AppHandle,
    patch: WallpaperEngineSettingsPatch,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    wallpaper::update_engine_settings(&app, patch)
}

#[tauri::command]
#[specta::specta]
pub fn wallpaper_stop_live(
    window: tauri::Window,
    app: AppHandle,
    monitor: Option<String>,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    wallpaper::stop_live(&app, monitor)
}

#[tauri::command]
#[specta::specta]
pub async fn wallpaper_import(
    window: tauri::Window,
    app: AppHandle,
    path: String,
) -> Result<WallpaperItem, AppError> {
    crate::commands::ensure_control_window(&window)?;
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput(
            "Stien til filen må ikke være tom".into(),
        ));
    }
    wallpaper::import_and_save(&app, &PathBuf::from(trimmed)).await
}

#[tauri::command]
#[specta::specta]
pub fn wallpaper_delete_custom(
    window: tauri::Window,
    app: AppHandle,
    id: String,
) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    wallpaper::delete_custom(&app, &id)
}

#[tauri::command]
#[specta::specta]
pub fn wallpaper_engine_status(app: AppHandle) -> Result<WallpaperEngineStatus, AppError> {
    Ok(wallpaper::engine_status(&app))
}

#[tauri::command(async)]
#[specta::specta]
pub fn wallpaper_windows_quality_get() -> Result<WindowsQualityStatus, AppError> {
    Ok(quality::read_windows_quality())
}

#[tauri::command(async)]
#[specta::specta]
pub fn wallpaper_windows_quality_set(
    window: tauri::Window,
    app: AppHandle,
    enabled: bool,
) -> Result<WindowsQualityStatus, AppError> {
    crate::commands::ensure_control_window(&window)?;
    let status = quality::set_windows_lossless_quality(enabled)?;
    wallpaper::reapply_static_assignments(&app);
    Ok(status)
}
