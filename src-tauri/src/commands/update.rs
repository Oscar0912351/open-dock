use tauri::{AppHandle, Manager};

use crate::{
    error::AppError,
    update::{UpdateStatus, UpdateTracker, WhatsNew},
};

/// Henter manifestet fra GitHub, sammenligner remote build-id med det indlejrede
/// og downloader automatisk i baggrunden hvis et nyt build findes. Status og
/// download-fremdrift sendes som update://status- og update://progress-events.
#[tauri::command]
#[specta::specta]
pub async fn update_check(app: AppHandle) -> Result<UpdateStatus, AppError> {
    let result = crate::update::check_and_stage(&app).await;
    if let Err(error) = &result {
        log::error!(target: "cmd", "update_check fejlede: {error:?}");
    }
    result
}

/// Sidst kendte opdateringsstatus uden netværkskald (null indtil første tjek).
#[tauri::command]
#[specta::specta]
pub fn update_status(app: AppHandle) -> Option<UpdateStatus> {
    app.try_state::<UpdateTracker>()
        .and_then(|tracker| tracker.last.lock().clone())
}

/// Lukker appen og lader en frakoblet kæde køre den verificerede installer
/// silent (/S) og genstarte appen bagefter. Bruger den stagede download hvis
/// den findes, ellers hentes og verificeres den først.
#[tauri::command]
#[specta::specta]
pub async fn update_install(window: tauri::Window, app: AppHandle) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    let result = crate::update::install(&app).await;
    if let Err(error) = &result {
        log::error!(target: "cmd", "update_install fejlede: {error:?}");
    }
    result
}

/// Ændringsnoterne fra den seneste gennemførte opdatering, hvis de ikke er set.
#[tauri::command]
#[specta::specta]
pub fn update_whats_new() -> Option<WhatsNew> {
    crate::update::whats_new()
}

/// Markerer noterne som set, så de ikke vises igen ved næste opstart.
#[tauri::command]
#[specta::specta]
pub fn update_whats_new_dismiss(window: tauri::Window) -> Result<(), AppError> {
    crate::commands::ensure_control_window(&window)?;
    let result = crate::update::dismiss_whats_new();
    if let Err(error) = &result {
        log::error!(target: "cmd", "update_whats_new_dismiss fejlede: {error:?}");
    }
    result
}
