//! "Vis kun når musen er over" — poller markørpositionen hvert 100 ms og
//! emitterer `widget://hover` til de widget-vinduer der har `reveal_on_hover`.
//! Widgets i spil-overlay (fuldskærms-spil i forgrunden) er også mål: de er
//! klik-igennem og fader ud når musen er over dem, så de ikke står i vejen.
//!
//! Hvorfor polling og ikke mus-events: en skjult widget er klik-igennem
//! (WS_EX_TRANSPARENT), så WebView2 får aldrig mouse-move-events. Derfor
//! må vi fra Rust-siden spørge Win32 om hvor markøren er i forhold til
//! vinduet.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock,
    },
    time::Duration,
};
use tauri_specta::Event as _;

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;
use uuid::Uuid;
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect},
};

use crate::state::AppState;

const POLL_MS: u64 = 100;
/// Satsen når markøren er langt fra alle mål — der kan alligevel ikke ske noget.
const IDLE_MS: u64 = 300;
/// Afstand (fysiske px, ud over margin) hvor vi skifter til det lave poll-tempo.
const FAR_PX: i32 = 200;
/// Ekstra margin omkring widget-rektanglet, i fysiske pixels.
const HOVER_MARGIN_PX: i32 = 8;

static WAKE: LazyLock<Arc<Notify>> = LazyLock::new(|| Arc::new(Notify::new()));
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Vækker hover-tasken — kaldes ved config-ændringer og edit-mode-skift.
pub fn poke() {
    WAKE.notify_one();
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WidgetHover {
    pub inside: bool,
}

/// Er punktet inde i rektanglet (udvidet med `margin` på alle sider)?
fn point_in_rect(p: (i32, i32), rect: &RECT, margin: i32) -> bool {
    p.0 >= rect.left - margin
        && p.0 <= rect.right + margin
        && p.1 >= rect.top - margin
        && p.1 <= rect.bottom + margin
}

/// Afstanden i px fra punktet til rektanglet — 0 når punktet er inden i.
fn distance_to_rect(p: (i32, i32), rect: &RECT) -> i32 {
    let dx = (rect.left - p.0).max(0).max(p.0 - rect.right);
    let dy = (rect.top - p.1).max(0).max(p.1 - rect.bottom);
    dx.max(dy)
}

fn expand(rect: &RECT, margin: i32) -> RECT {
    RECT {
        left: rect.left - margin,
        top: rect.top - margin,
        right: rect.right + margin,
        bottom: rect.bottom + margin,
    }
}

fn widget_rect(app: &AppHandle, label: &str) -> Option<(HWND, RECT)> {
    let window = app.get_webview_window(label)?;
    let hwnd = HWND(window.hwnd().ok()?.0 as _);
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some((hwnd, rect))
}

pub fn is_cursor_inside_widget(app: &AppHandle, label: &str) -> bool {
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) }.is_err() {
        return false;
    }
    widget_rect(app, label).is_some_and(|(hwnd, rect)| {
        point_in_rect((cursor.x, cursor.y), &rect, HOVER_MARGIN_PX)
            && crate::desktop::zorder::point_on_widget(hwnd, cursor.x, cursor.y)
    })
}

pub fn shutdown() {
    STOPPED.store(true, Ordering::Release);
    WAKE.notify_one();
}

/// Et hover-mål. HWND gemmes som isize så taskens fremtid forbliver Send;
/// selve rektanglet læses friskt hvert tick (widgets kan flytte sig).
struct Target {
    id: Uuid,
    label: String,
    hwnd: isize,
}

/// Bygger mållisten fra config — kaldes kun ved rebuild (config- eller
/// edit-mode-ændring, eller hvis et vindue er forsvundet).
fn rebuild_targets(app: &AppHandle, edit_mode: bool) -> Vec<Target> {
    if edit_mode {
        return Vec::new();
    }
    let state = app.state::<AppState>();
    state.config.read_with(|cfg| {
        cfg.widgets
            .iter()
            .filter(|w| {
                w.reveal_on_hover
                    || w.cluster.as_ref().is_some_and(|c| {
                        c.modules
                            .iter()
                            .any(|m| m.auto_rule == crate::config::schema::AutoRule::ShowOnHover)
                    })
                    || app
                        .get_webview_window(&w.window_label())
                        .and_then(|win| win.hwnd().ok())
                        .is_some_and(|h| {
                            crate::desktop::zorder::is_widget_game_overlay(HWND(h.0 as _))
                        })
            })
            .filter_map(|w| {
                let label = w.window_label();
                let hwnd = app.get_webview_window(&label)?.hwnd().ok()?.0 as isize;
                if super::zorder::is_minimized(HWND(hwnd as _)) {
                    return None;
                }
                Some(Target {
                    id: w.id,
                    label,
                    hwnd,
                })
            })
            .collect()
    })
}

pub fn start(app: AppHandle) {
    STOPPED.store(false, Ordering::Release);
    tauri::async_runtime::spawn(async move {
        // Sidste kendte inside-tilstand pr. widget-id; glemmes når widgetten
        // fjernes, funktionen slås fra, eller edit-mode tændes.
        let mut inside: HashMap<Uuid, bool> = HashMap::new();
        let mut targets: Vec<Target> = Vec::new();
        let mut edit_mode_seen = false;
        let mut needs_rebuild = true;
        loop {
            if STOPPED.load(Ordering::Acquire) {
                break;
            }
            let state = app.state::<AppState>();
            let edit_mode = state.edit_mode.load(Ordering::Acquire);
            if edit_mode != edit_mode_seen {
                edit_mode_seen = edit_mode;
                needs_rebuild = true;
            }
            if needs_rebuild {
                targets = rebuild_targets(&app, edit_mode);
                let ids: HashSet<Uuid> = targets.iter().map(|t| t.id).collect();
                inside.retain(|id, _| ids.contains(id));
                needs_rebuild = false;
            }

            if targets.is_empty() {
                needs_rebuild = true;
                WAKE.notified().await;
                continue;
            }

            let mut cursor = POINT::default();
            let cursor_ok = unsafe { GetCursorPos(&mut cursor) }.is_ok();
            let cursor_xy = (cursor.x, cursor.y);
            let mut min_distance = i32::MAX;
            let mut window_gone = false;
            for target in &targets {
                let mut rect = RECT::default();
                let rect = match unsafe { GetWindowRect(HWND(target.hwnd as _), &mut rect) } {
                    Ok(()) => rect,
                    Err(_) => {
                        // Vinduet er væk — genopbyg mållisten på næste tick.
                        window_gone = true;
                        continue;
                    }
                };
                min_distance =
                    min_distance.min(distance_to_rect(cursor_xy, &expand(&rect, HOVER_MARGIN_PX)));
                // A scene window spans the monitor; only its islands count.
                let now_inside = cursor_ok
                    && point_in_rect(cursor_xy, &rect, HOVER_MARGIN_PX)
                    && crate::desktop::zorder::point_on_widget(
                        HWND(target.hwnd as _),
                        cursor.x,
                        cursor.y,
                    );
                if inside.insert(target.id, now_inside) != Some(now_inside) {
                    if let Err(err) =
                        crate::events::WidgetHoverEvent(WidgetHover { inside: now_inside })
                            .emit_to(&app, &*target.label)
                    {
                        log::warn!(
                            "Kunne ikke sende widget://hover til {}: {err}",
                            target.label
                        );
                    }
                }
            }
            if window_gone {
                needs_rebuild = true;
            }

            let sleep_ms = if min_distance > FAR_PX {
                IDLE_MS
            } else {
                POLL_MS
            };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(sleep_ms)) => {}
                _ = WAKE.notified() => {
                    needs_rebuild = true;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn point_inside_rect() {
        let r = rect(10, 10, 100, 50);
        assert!(point_in_rect((10, 10), &r, 0));
        assert!(point_in_rect((100, 50), &r, 0));
        assert!(point_in_rect((55, 30), &r, 0));
    }

    #[test]
    fn point_outside_rect_without_margin() {
        let r = rect(10, 10, 100, 50);
        assert!(!point_in_rect((9, 30), &r, 0));
        assert!(!point_in_rect((101, 30), &r, 0));
        assert!(!point_in_rect((55, 9), &r, 0));
        assert!(!point_in_rect((55, 51), &r, 0));
    }

    #[test]
    fn margin_expands_hit_area() {
        let r = rect(10, 10, 100, 50);
        assert!(point_in_rect((2, 30), &r, 8));
        assert!(point_in_rect((108, 30), &r, 8));
        assert!(point_in_rect((55, 58), &r, 8));
        assert!(!point_in_rect((1, 30), &r, 8));
        assert!(!point_in_rect((55, 59), &r, 8));
    }

    #[test]
    fn distance_zero_inside() {
        let r = rect(10, 10, 100, 50);
        assert_eq!(distance_to_rect((55, 30), &r), 0);
        assert_eq!(distance_to_rect((10, 10), &r), 0);
    }

    #[test]
    fn distance_outside() {
        let r = rect(10, 10, 100, 50);
        assert_eq!(distance_to_rect((110, 30), &r), 10);
        assert_eq!(distance_to_rect((55, 70), &r), 20);
        // Diagonalt: den største akseafstand gælder (chebyshev).
        assert_eq!(distance_to_rect((110, 70), &r), 20);
        assert_eq!(distance_to_rect((0, 30), &r), 10);
    }
}
