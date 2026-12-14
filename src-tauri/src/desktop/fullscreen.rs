use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock,
    },
    time::{Duration, Instant},
};
use tauri_specta::Event as _;

use tauri::{AppHandle, Manager};
use tokio::sync::Notify;
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST},
    UI::{
        Shell::{
            SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        },
        WindowsAndMessaging::GetWindowRect,
    },
};

use crate::{
    config::schema::Layer,
    providers::scheduler::Scheduler,
    state::{AppPaused, AppState, PauseReason},
    windows::widget,
};

use super::{showdesktop, zorder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullscreenTarget {
    pub monitor: isize,
    pub rect: Option<(i32, i32, i32, i32)>,
}

fn rects_intersect(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}

pub fn hwnd_covered_by_fullscreen(hwnd: HWND, target: Option<FullscreenTarget>) -> bool {
    let Some(target) = target else {
        return false;
    };
    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }.0 as isize;
    if mon != 0 && mon == target.monitor {
        return true;
    }
    if let Some(fg_rect) = target.rect {
        let mut w_rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut w_rect) }.is_ok() {
            return rects_intersect(
                fg_rect,
                (w_rect.left, w_rect.top, w_rect.right, w_rect.bottom),
            );
        }
    }
    false
}

static CHECK_NOTIFY: LazyLock<Arc<Notify>> = LazyLock::new(|| Arc::new(Notify::new()));
static STOPPED: AtomicBool = AtomicBool::new(false);

pub fn trigger_check() {
    CHECK_NOTIFY.notify_one();
}

pub fn shutdown() {
    STOPPED.store(true, Ordering::Release);
    CHECK_NOTIFY.notify_one();
}

pub fn start(app: AppHandle) {
    STOPPED.store(false, Ordering::Release);
    trigger_check();
    tauri::async_runtime::spawn(async move {
        let notify = Arc::clone(&CHECK_NOTIFY);
        let mut last_fullscreen = false;
        let mut last_target: Option<FullscreenTarget> = None;
        let mut last_sync_key: Option<(Option<FullscreenTarget>, bool)> = None;
        let mut icons_read: Option<Instant> = None;
        let mut moving = false;

        loop {
            if STOPPED.load(Ordering::Acquire) {
                break;
            }
            // A window moved onto a free monitor without a foreground change
            // is only found here, so keep the wait short while scenes are on,
            // and follow a window closely while it is being dragged. Foreground
            // and move events wake the loop through `trigger_check`, so the
            // periodic look can be a full second apart.
            let scenes_on = app
                .state::<AppState>()
                .config
                .read_with(|cfg| cfg.appearance.integrate_widgets && !cfg.widgets.is_empty());
            let sleep_dur = if moving {
                Duration::from_millis(150)
            } else if scenes_on || last_sync_key.map(|k| k.1).unwrap_or(false) {
                Duration::from_secs(2)
            } else {
                Duration::from_secs(5)
            };
            tokio::select! {
                _ = tokio::time::sleep(sleep_dur) => {}
                _ = notify.notified() => {
                    if STOPPED.load(Ordering::Acquire) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(120)).await;
                }
            }
            if STOPPED.load(Ordering::Acquire) {
                break;
            }

            let state = app.state::<AppState>();
            let (has_top_widgets, has_widgets, integrate) = state.config.read_with(|cfg| {
                (
                    cfg.widgets.iter().any(|w| w.layer == Layer::Top),
                    !cfg.widgets.is_empty(),
                    cfg.appearance.integrate_widgets,
                )
            });
            let edit_mode = state.edit_mode.load(Ordering::Acquire);
            let scenes = integrate && has_widgets && !edit_mode;
            moving = scenes && showdesktop::move_in_progress();
            let clear = if scenes {
                let control = app
                    .get_webview_window("control")
                    .and_then(|window| window.hwnd().ok())
                    .map(|raw| HWND(raw.0 as _));
                let mut clear = clear_monitors(&state, showdesktop::scene_blockers(control));
                if moving {
                    // A window on its way across must not flash a scene on
                    // and off. Until it is dropped, a monitor can lose its
                    // scene but not gain one.
                    let current = state.scene_monitors.read();
                    clear.retain(|name| current.contains(name));
                }
                clear
            } else {
                Vec::new()
            };
            let mut scene_changed = {
                let mut current = state.scene_monitors.write();
                let changed = *current != clear;
                *current = clear.clone();
                changed
            };
            // Ask Explorer when a scene appears, then only now and then: the
            // icons rarely move, and every look costs its UI thread a little.
            let icons_stale = icons_read.is_none_or(|at| at.elapsed() > Duration::from_secs(30));
            if !clear.is_empty() && (scene_changed || icons_stale) {
                icons_read = Some(Instant::now());
                scene_changed |= refresh_desktop_icons(&state).await;
            }
            let has_live_wallpaper = state.wallpaper_status.read().active_surfaces > 0;
            let need_fullscreen_check = has_widgets || has_live_wallpaper;

            let is_fullscreen = if need_fullscreen_check {
                !showdesktop::foreground_is_desktop()
                    && !showdesktop::foreground_is_shell_or_own()
                    && (shell_reports_fullscreen()
                        || showdesktop::foreground_is_borderless_fullscreen())
            } else {
                false
            };

            let current_target = if is_fullscreen {
                showdesktop::foreground_monitor_and_rect().map(|(monitor, rect)| FullscreenTarget {
                    monitor,
                    rect: rect.map(|r| (r.left, r.top, r.right, r.bottom)),
                })
            } else {
                None
            };

            if current_target != last_target {
                last_target = current_target;
                *state.fullscreen_target.write() = current_target;
            }

            if is_fullscreen != last_fullscreen {
                last_fullscreen = is_fullscreen;
                state
                    .fullscreen_active
                    .store(is_fullscreen, Ordering::Release);
                crate::wallpaper::notify_pause_changed(&app);
            }

            // "Altid øverst"-widgets bliver liggende over fuldskærmsapps (spil-overlay),
            // mens skrivebordswidgets suspenderes når de er dækket. Alt pr. skærm –
            // et spil på én skærm påvirker ikke widgets på de øvrige.
            let overlay_on = is_fullscreen && has_top_widgets && !edit_mode;
            let sync_key = (current_target, overlay_on);
            if last_sync_key != Some(sync_key) {
                last_sync_key = Some(sync_key);
                state
                    .game_overlay_active
                    .store(overlay_on, Ordering::Release);
                widget::sync_fullscreen_widgets(&app, current_target);
            } else {
                if scene_changed {
                    widget::reapply_glass_all(&app);
                }
                if overlay_on {
                    zorder::reassert_game_overlay();
                }
            }
        }
    });
}

/// A monitor is free when no app window reaches meaningfully into it. A
/// maximised window overhangs its neighbours by a few pixels.
fn clear_monitors(state: &AppState, blockers: Option<Vec<RECT>>) -> Vec<String> {
    const OVERHANG: i32 = 16;
    let Some(blockers) = blockers else {
        return Vec::new();
    };
    state
        .monitors
        .read()
        .iter()
        .filter(|entry| {
            let m = entry.info.rect;
            !blockers.iter().any(|b| {
                b.right.min(m.x + m.width) - b.left.max(m.x) > OVERHANG
                    && b.bottom.min(m.y + m.height) - b.top.max(m.y) > OVERHANG
            })
        })
        .map(|entry| entry.info.name.clone())
        .collect()
}

/// Explorer answers from its own UI thread, so ask from a blocking thread.
/// Returns whether the icons moved since the last look.
async fn refresh_desktop_icons(state: &AppState) -> bool {
    let icons = match tauri::async_runtime::spawn_blocking(super::icons::desktop_icon_rects).await {
        Ok(Ok(rects)) => rects
            .into_iter()
            .map(|r| crate::config::schema::RectI {
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            })
            .collect::<Vec<_>>(),
        Ok(Err(error)) => {
            // Explorer restarting is normal; keep the last known layout.
            log::debug!("Kunne ikke læse skrivebordsikonernes placering: {error}");
            return false;
        }
        Err(error) => {
            log::warn!("Læsning af skrivebordsikoner blev afbrudt: {error}");
            return false;
        }
    };
    let mut current = state.desktop_icons.write();
    let changed = *current != icons;
    *current = icons;
    changed
}

fn shell_reports_fullscreen() -> bool {
    let result = unsafe { SHQueryUserNotificationState() };
    match result {
        // Bemærk: QUNS_BUSY udelades bevidst — Windows returnerer QUNS_BUSY ved
        // proceslinje-pil (^), Start-menu og system-popups. Borderless-fuldskærm
        // fanges i stedet præcist af `foreground_is_borderless_fullscreen()`.
        Ok(state) => matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE),
        Err(error) => {
            log::warn!("SHQueryUserNotificationState fejlede: {error}");
            false
        }
    }
}

pub fn recompute_pause(app: &AppHandle) {
    let state = app.state::<AppState>();
    let visible = state.widgets_visible.load(Ordering::Acquire);
    let manual = state.manual_paused.load(Ordering::Acquire);

    let ui_reason = if manual {
        Some(PauseReason::User)
    } else {
        None
    };
    let ui_paused = ui_reason.is_some();
    let scheduler_paused = ui_paused || !visible;

    state.paused.store(ui_paused, Ordering::Release);
    if let Some(scheduler) = app.try_state::<Scheduler>() {
        scheduler.set_paused(scheduler_paused);
    }

    let payload = AppPaused {
        paused: ui_paused,
        reason: ui_reason.clone(),
    };
    let changed = {
        let mut guard = state.effective_pause.write();
        if guard.paused != payload.paused || guard.reason != payload.reason {
            *guard = payload.clone();
            true
        } else {
            false
        }
    };

    if changed {
        if payload.paused {
            log::info!(
                "Pause aktiveret ({:?}); providers sættes på pause",
                payload.reason
            );
        } else {
            log::info!("Pause afsluttet; providers genoptager");
        }
        if let Err(error) = crate::events::AppPausedEvent(payload.clone()).emit(app) {
            log::error!("Kunne ikke sende app://paused: {error}");
        }
        crate::wallpaper::notify_pause_changed(app);
        crate::tray::sync(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_intersect_distinguishes_same_and_adjacent_monitors() {
        let primary = (0, 0, 1920, 1080);
        let widget_on_primary = (20, 20, 284, 340);
        let widget_on_second = (1940, 20, 2204, 340);
        let spanned = (0, 0, 3840, 1080);

        assert!(rects_intersect(primary, widget_on_primary));
        assert!(!rects_intersect(primary, widget_on_second));
        assert!(rects_intersect(spanned, widget_on_second));
        // Touching edge without overlap is not an intersection
        assert!(!rects_intersect(primary, (1920, 0, 2184, 320)));
    }
}
