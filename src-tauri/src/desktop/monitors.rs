use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock,
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, WebviewWindow};
use tokio::time::{interval, MissedTickBehavior};

use crate::{
    config::schema::{MonitorKey, Placement, RectF, RectI, SizeF, VerticalAnchor, WidgetInstance},
    state::AppState,
};

use super::{plate::LumaGrid, wallpaper, zorder};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub name: String,
    pub rect: RectI,
    pub work_area: RectI,
    pub scale: f64,
    pub logical_size: SizeF,
    pub plate_path: String,
    pub glass_plate_path: String,
    pub avg_luma: f32,
    pub moving_wallpaper: bool,
    pub sky_contour: Vec<u8>,
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn from_snapshot(m: &TauriMonitorSnapshot) -> Self {
        let scale = m.scale.max(0.5);
        Self {
            name: m.name.clone(),
            rect: m.rect,
            work_area: m.work_area,
            scale: m.scale,
            logical_size: SizeF {
                width: m.rect.width as f64 / scale,
                height: m.rect.height as f64 / scale,
            },
            plate_path: String::new(),
            glass_plate_path: String::new(),
            avg_luma: 0.15,
            moving_wallpaper: false,
            sky_contour: Vec::new(),
            is_primary: m.is_primary,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MonitorEntry {
    pub info: MonitorInfo,
    pub luma: LumaGrid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TauriMonitorSnapshot {
    pub name: String,
    pub rect: RectI,
    pub work_area: RectI,
    pub scale: f64,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WidgetPlacement {
    pub id: String,
    pub monitor: String,
    pub rect: RectF,
    pub luma: f32,
    pub detail: f32,
}

pub fn list_tauri_monitors(app: &AppHandle) -> Vec<TauriMonitorSnapshot> {
    let primary = app.primary_monitor().ok().flatten();
    let primary_name = primary
        .as_ref()
        .and_then(|m| m.name().map(|n| n.to_string()));
    let primary_pos = primary.as_ref().map(|m| (m.position().x, m.position().y));

    let Ok(monitors) = app.available_monitors() else {
        return Vec::new();
    };

    monitors
        .into_iter()
        .enumerate()
        .map(|(index, m)| {
            let pos = m.position();
            let size = m.size();
            let work = m.work_area();
            let name = m
                .name()
                .map(|n| n.to_string())
                .unwrap_or_else(|| format!("DISPLAY-{}", index + 1));
            let is_primary = primary_name
                .as_deref()
                .map(|p| p == name)
                .unwrap_or_else(|| primary_pos == Some((pos.x, pos.y)));
            TauriMonitorSnapshot {
                name,
                rect: RectI {
                    x: pos.x,
                    y: pos.y,
                    width: size.width as i32,
                    height: size.height as i32,
                },
                work_area: RectI {
                    x: work.position.x,
                    y: work.position.y,
                    width: work.size.width as i32,
                    height: work.size.height as i32,
                },
                scale: m.scale_factor(),
                is_primary,
            }
        })
        .collect()
}

pub fn compute_widget_placement(
    id: &str,
    window: &WebviewWindow,
    monitors: &[MonitorEntry],
) -> Option<WidgetPlacement> {
    if monitors.is_empty() {
        return None;
    }
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let wx = pos.x;
    let wy = pos.y;
    let ww = size.width as i32;
    let wh = size.height as i32;
    let center_x = wx + ww / 2;
    let center_y = wy + wh / 2;

    let entry = monitors
        .iter()
        .find(|entry| rect_contains(entry.info.rect, center_x, center_y))
        .or_else(|| {
            monitors
                .iter()
                .max_by_key(|entry| overlap_area(entry.info.rect, wx, wy, ww, wh))
        })
        .or_else(|| monitors.iter().find(|entry| entry.info.is_primary))
        .unwrap_or(&monitors[0]);

    let scale = entry.info.scale.max(0.5);
    let rect = RectF {
        x: (wx - entry.info.rect.x) as f64 / scale,
        y: (wy - entry.info.rect.y) as f64 / scale,
        width: ww as f64 / scale,
        height: wh as f64 / scale,
    };
    let (luma, detail) = entry.luma.sample(
        entry.info.logical_size.width,
        entry.info.logical_size.height,
        rect,
    );

    Some(WidgetPlacement {
        id: id.to_string(),
        monitor: entry.info.name.clone(),
        rect,
        luma,
        detail,
    })
}

pub fn emit_all_placements(app: &AppHandle, monitors: &[MonitorEntry]) {
    for (widget_id, label) in zorder::widget_labels() {
        let Some(window) = app.get_webview_window(&label) else {
            continue;
        };
        if let Some(placement) = compute_widget_placement(&widget_id, &window, monitors) {
            crate::windows::widget::emit_placement(app, &label, &placement);
        }
    }
}

static STOPPED: AtomicBool = AtomicBool::new(false);
static STOP_NOTIFY: LazyLock<tokio::sync::Notify> = LazyLock::new(tokio::sync::Notify::new);

pub fn shutdown() {
    STOPPED.store(true, Ordering::Release);
    STOP_NOTIFY.notify_one();
}

pub fn start_poll(app: AppHandle) {
    STOPPED.store(false, Ordering::Release);
    tauri::async_runtime::spawn(async move {
        let mut last_snapshot = list_tauri_monitors(&app);
        let mut poll = interval(Duration::from_secs(30));
        poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
        poll.tick().await;
        loop {
            tokio::select! {
                _ = poll.tick() => {}
                _ = STOP_NOTIFY.notified() => {
                    break;
                }
            }
            if STOPPED.load(Ordering::Acquire) {
                break;
            }
            let current = list_tauri_monitors(&app);
            if current != last_snapshot {
                last_snapshot = current;
                log::info!("Skærmopsætning ændret; genkomponerer tapetplader");
                wallpaper::trigger_refresh_now();
                let monitors = app.state::<AppState>().monitors.read().clone();
                emit_all_placements(&app, &monitors);
                crate::wallpaper::notify_monitors_changed(&app);
            }
        }
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWindowGeometry {
    pub monitor_name: String,
    pub phys_x: i32,
    pub phys_y: i32,
    pub phys_w: u32,
    pub phys_h: u32,
}

pub fn find_target_monitor<'a>(
    key: &MonitorKey,
    monitors: &'a [MonitorInfo],
) -> Option<&'a MonitorInfo> {
    monitors
        .iter()
        .find(|m| {
            m.name == key.name && m.rect.width == key.rect.width && m.rect.height == key.rect.height
        })
        .or_else(|| monitors.iter().find(|m| m.name == key.name))
        .or_else(|| monitors.iter().find(|m| m.rect == key.rect))
        .or_else(|| monitors.iter().find(|m| m.is_primary))
        .or_else(|| monitors.first())
}

pub fn resolve_placement(
    instance: &WidgetInstance,
    monitors: &[MonitorInfo],
) -> Option<ResolvedWindowGeometry> {
    resolve_placement_with_size(instance, monitors, instance.base_size())
}

pub fn resolve_placement_with_size(
    instance: &WidgetInstance,
    monitors: &[MonitorInfo],
    base_size: (f64, f64),
) -> Option<ResolvedWindowGeometry> {
    let mon = find_target_monitor(&instance.placement.monitor, monitors)?;
    let scale = mon.scale.max(0.5);
    let (base_w, base_h) = base_size;

    let phys_w = (base_w * instance.scale as f64 * scale)
        .round()
        .clamp(1.0, mon.work_area.width.max(1) as f64) as i32;
    let phys_h = (base_h * instance.scale as f64 * scale)
        .round()
        .clamp(1.0, mon.work_area.height.max(1) as f64) as i32;

    let phys_x = mon.work_area.x + (instance.placement.x * scale).round() as i32;
    // For anchor-bottom klynger er placement.y "top ved idle-højde"; den
    // nuværende kasses top forskydes så bundkanten holdes konstant.
    let anchor_offset = instance
        .cluster
        .as_ref()
        .filter(|c| c.anchor == VerticalAnchor::Bottom)
        .map(|c| (c.initial_height() * instance.scale as f64 * scale).round() as i32 - phys_h)
        .unwrap_or(0);
    let phys_y = mon.work_area.y + (instance.placement.y * scale).round() as i32 + anchor_offset;

    let max_x = mon.work_area.x + (mon.work_area.width - phys_w).max(0);
    let max_y = mon.work_area.y + (mon.work_area.height - phys_h).max(0);

    Some(ResolvedWindowGeometry {
        monitor_name: mon.name.clone(),
        phys_x: phys_x.clamp(mon.work_area.x, max_x),
        phys_y: phys_y.clamp(mon.work_area.y, max_y),
        phys_w: phys_w as u32,
        phys_h: phys_h as u32,
    })
}

pub struct SceneLayout<'a> {
    pub entries: &'a [MonitorEntry],
    pub cluster_sizes: &'a std::collections::HashMap<uuid::Uuid, (f64, f64)>,
    pub preferred: Option<(f64, f64)>,
}

/// Temporary frame for a single dock. Centre the large type on a shallow
/// stretch of the measured silhouette, not on an arbitrary screen coordinate.
pub fn compose_scene_box(
    g: &mut ResolvedWindowGeometry,
    mon: &MonitorInfo,
    scale: f64,
    count: usize,
) {
    let unit = scale * mon.scale;
    let work = mon.work_area;
    let w = (488. * unit).min(work.width as f64).max(1.) as i32;
    let h = ((180. + count.div_ceil(2) as f64 * 52.) * unit)
        .min(work.height as f64 * 0.75)
        .max(1.) as i32;
    let mut cx = work.x + work.width / 2;
    let mut y = work.y + work.height / 6;
    let contour = &mon.sky_contour;
    if !mon.moving_wallpaper && contour.len() >= 3 {
        let n = contour.len() - 1;
        let half = ((100. * unit / mon.rect.width.max(1) as f64 * n as f64).ceil() as usize)
            .clamp(1, n / 2);
        let mut best = f64::INFINITY;
        for i in half..=n - half {
            let x = mon.rect.x + (i as f64 / n as f64 * mon.rect.width as f64) as i32;
            if x - w / 2 < work.x || x + w / 2 > work.x + work.width {
                continue;
            }
            let band = &contour[i - half..=i + half];
            let low = band.iter().copied().min().unwrap_or(0);
            if low == 0 {
                continue;
            }
            let high = band.iter().copied().max().unwrap_or(low);
            let score = f64::from(high - low)
                + 18. * (i as f64 / n as f64 - 0.5).abs()
                + f64::from(low.saturating_sub(112)) * 0.5;
            if score < best {
                best = score;
                cx = x;
                y = mon.rect.y
                    + (low as f64 / 255. * mon.rect.height as f64 - 84. * unit).round() as i32;
            }
        }
    }
    g.phys_x = (cx - w / 2).clamp(work.x, work.x + (work.width - w).max(0));
    g.phys_y = y.clamp(work.y, work.y + (work.height - h).max(0));
    g.phys_w = w as u32;
    g.phys_h = h as u32;
}

pub fn first_free_slot(
    monitors: &[MonitorInfo],
    target_monitor: Option<&str>,
    existing: &[WidgetInstance],
    base_size: (f64, f64),
    scene: Option<&SceneLayout<'_>>,
) -> Placement {
    let Some(mon) = target_monitor
        .and_then(|name| monitors.iter().find(|m| m.name == name))
        .or_else(|| monitors.iter().find(|m| m.is_primary))
        .or_else(|| monitors.first())
    else {
        return Placement {
            monitor: MonitorKey {
                name: r"\\.\DISPLAY1".into(),
                rect: RectI {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
            },
            x: 20.0,
            y: 20.0,
        };
    };

    let scale = mon.scale.max(0.5);
    let work_w = mon.work_area.width as f64 / scale;
    let work_h = mon.work_area.height as f64 / scale;
    let (bw, bh) = base_size;

    let occupied: Vec<RectF> = existing
        .iter()
        .filter_map(|w| {
            let size = scene.and_then(|s| s.cluster_sizes.get(&w.id).copied());
            let geom =
                resolve_placement_with_size(w, monitors, size.unwrap_or_else(|| w.base_size()))?;
            if geom.monitor_name != mon.name {
                return None;
            }
            Some(RectF {
                x: (geom.phys_x - mon.work_area.x) as f64 / scale,
                y: (geom.phys_y - mon.work_area.y) as f64 / scale,
                width: geom.phys_w as f64 / scale,
                height: geom.phys_h as f64 / scale,
            })
        })
        .collect();

    const MARGIN: f64 = 20.0;
    const GAP: f64 = 12.0;
    const COL_STEP: f64 = 144.0;
    const ROW_STEP: f64 = 12.0;

    if let Some(scene) = scene {
        let grid = scene
            .entries
            .iter()
            .find(|e| {
                e.info.name == mon.name && !e.info.plate_path.is_empty() && !e.info.moving_wallpaper
            })
            .map(|e| &e.luma);
        let (x, y) = scene_slot(mon, base_size, &occupied, grid, scene.preferred);
        return Placement {
            monitor: MonitorKey {
                name: mon.name.clone(),
                rect: mon.rect,
            },
            x,
            y,
        };
    }

    let start_x = (work_w - MARGIN - bw).max(0.0);
    let max_y = (work_h - MARGIN - bh).max(MARGIN);

    let mut col = 0;
    loop {
        let x = start_x - (col as f64) * COL_STEP;
        if col > 0 && x < MARGIN {
            break;
        }
        let mut row = 0;
        loop {
            let y = MARGIN + (row as f64) * ROW_STEP;
            if y > max_y && row > 0 {
                break;
            }
            if y + bh <= work_h && x + bw <= work_w {
                let collides = occupied.iter().any(|other| {
                    !(x + bw + GAP <= other.x
                        || other.x + other.width + GAP <= x
                        || y + bh + GAP <= other.y
                        || other.y + other.height + GAP <= y)
                });
                if !collides {
                    return Placement {
                        monitor: MonitorKey {
                            name: mon.name.clone(),
                            rect: mon.rect,
                        },
                        x,
                        y,
                    };
                }
            }
            if y >= max_y {
                break;
            }
            row += 1;
        }
        if x <= MARGIN {
            break;
        }
        col += 1;
    }

    Placement {
        monitor: MonitorKey {
            name: mon.name.clone(),
            rect: mon.rect,
        },
        x: ((work_w - bw) / 2.0).clamp(0.0, (work_w - bw).max(0.0)),
        y: ((work_h - bh) / 2.0).clamp(0.0, (work_h - bh).max(0.0)),
    }
}

/// Score quiet regions only when creating a widget. Never reflow a saved layout.
fn scene_slot(
    mon: &MonitorInfo,
    size: (f64, f64),
    occupied: &[RectF],
    grid: Option<&LumaGrid>,
    preferred: Option<(f64, f64)>,
) -> (f64, f64) {
    let scale = mon.scale.max(0.5);
    let w = f64::from(mon.work_area.width) / scale;
    let h = f64::from(mon.work_area.height) / scale;
    let (bw, bh) = (size.0.min(w), size.1.min(h));
    let offset_x = f64::from(mon.work_area.x - mon.rect.x) / scale;
    let offset_y = f64::from(mon.work_area.y - mon.rect.y) / scale;
    const GAP: f64 = 12.;
    let overlap_at = |x: f64, y: f64| -> f64 {
        occupied
            .iter()
            .map(|r| {
                ((x + bw + GAP).min(r.x + r.width + GAP) - x.max(r.x)).max(0.)
                    * ((y + bh + GAP).min(r.y + r.height + GAP) - y.max(r.y)).max(0.)
            })
            .sum()
    };
    if let Some((x, y)) = preferred.filter(|&(x, y)| {
        x >= 0. && x + bw <= w && y >= 0. && y + bh <= h && overlap_at(x, y) == 0.
    }) {
        return (x, y);
    }
    let mut best = (f64::INFINITY, f64::INFINITY, 0.0, 0.0);
    let mut candidate = |x: f64, y: f64| {
        let overlap = overlap_at(x, y);
        if overlap > best.0 {
            return false;
        }
        let detail = grid.map_or(0., |g| {
            g.sample(
                mon.logical_size.width,
                mon.logical_size.height,
                RectF {
                    x: x + offset_x,
                    y: y + offset_y,
                    width: bw,
                    height: bh,
                },
            )
            .1
        });
        if (overlap, f64::from(detail)) < (best.0, best.1) {
            best = (overlap, f64::from(detail), x, y);
        }
        overlap == 0. && detail < 0.0001
    };
    // Fixed sampling budget independent of resolution. Try the usual top-right first.
    let axis = |extent: f64, cells: usize| {
        let margin = 20.0_f64.min(extent / 2.);
        (0..=cells)
            .map(|i| margin + (extent - 2. * margin) * i as f64 / cells as f64)
            .collect::<Vec<_>>()
    };
    let mut xs = axis(w - bw, 16);
    xs.reverse();
    let mut ys = axis(h - bh, 10);
    xs.extend([0., w - bw]);
    ys.extend([0., h - bh]);
    for x in xs {
        for &y in &ys {
            if candidate(x, y) {
                return (x, y);
            }
        }
    }
    // A narrow free space can fall between samples. Sweep obstacle boundaries
    // only on a crowded desktop, instead of scoring O(n²) extra candidates.
    if best.0 > 0. {
        for x in std::iter::once(0.)
            .chain(occupied.iter().map(|r| r.x + r.width + GAP))
            .filter(|x| *x + bw <= w)
        {
            let mut blockers: Vec<_> = occupied
                .iter()
                .filter(|r| r.x < x + bw + GAP && r.x + r.width + GAP > x)
                .collect();
            blockers.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
            let mut y = 0.0_f64;
            for r in blockers {
                if y + bh + GAP <= r.y {
                    break;
                }
                y = y.max(r.y + r.height + GAP);
            }
            if y + bh <= h {
                return (x, y);
            }
        }
    }
    (best.2, best.3)
}

fn rect_contains(rect: RectI, x: i32, y: i32) -> bool {
    x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
}

fn overlap_area(rect: RectI, x: i32, y: i32, w: i32, h: i32) -> i64 {
    let ix0 = rect.x.max(x);
    let iy0 = rect.y.max(y);
    let ix1 = (rect.x + rect.width).min(x + w);
    let iy1 = (rect.y + rect.height).min(y + h);
    let iw = (ix1 - ix0).max(0) as i64;
    let ih = (iy1 - iy0).max(0) as i64;
    iw * ih
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults;
    use crate::config::schema::WidgetKind;

    fn mon(name: &str, x: i32, w: i32, h: i32, scale: f64, is_primary: bool) -> MonitorInfo {
        MonitorInfo {
            name: name.into(),
            rect: RectI {
                x,
                y: 0,
                width: w,
                height: h,
            },
            work_area: RectI {
                x,
                y: 0,
                width: w,
                height: h - 48,
            },
            scale,
            logical_size: SizeF {
                width: w as f64 / scale,
                height: h as f64 / scale,
            },
            plate_path: String::new(),
            glass_plate_path: String::new(),
            avg_luma: 0.15,
            moving_wallpaper: false,
            sky_contour: Vec::new(),
            is_primary,
        }
    }

    #[test]
    fn resolve_placement_clamps_on_disconnect_and_restores_with_dpi() {
        let m1 = mon(r"\\.\DISPLAY1", 0, 1920, 1080, 1.0, true);
        let m2 = mon(r"\\.\DISPLAY2", 1920, 2880, 1800, 1.5, false);

        let mut widget = defaults::default_widget(WidgetKind::Clock, Some(&m2));
        widget.placement.x = 1200.0;
        widget.placement.y = 100.0;

        // Connected with 150% DPI on Monitor 2
        let on_m2 = resolve_placement(&widget, &[m1.clone(), m2.clone()]).unwrap();
        assert_eq!(on_m2.monitor_name, m2.name);
        assert_eq!(on_m2.phys_x, 1920 + 1800);
        assert_eq!(on_m2.phys_y, 150);
        assert_eq!(on_m2.phys_w, (276.0 * 1.5_f64).round() as u32);
        assert_eq!(on_m2.phys_h, (132.0 * 1.5_f64).round() as u32);

        // Disconnected Monitor 2 -> clamped onto Monitor 1, saved placement untouched
        let disconnected = resolve_placement(&widget, std::slice::from_ref(&m1)).unwrap();
        assert_eq!(disconnected.monitor_name, m1.name);
        assert!(disconnected.phys_x + disconnected.phys_w as i32 <= m1.work_area.width);
        assert_eq!(widget.placement.monitor.name, m2.name);
        assert_eq!(widget.placement.x, 1200.0);

        // Reconnected Monitor 2 -> jumps straight back
        let restored = resolve_placement(&widget, &[m1, m2]).unwrap();
        assert_eq!(restored, on_m2);
    }

    #[test]
    fn scene_slot_prefers_quiet_texture_but_never_at_the_cost_of_free_space() {
        let mut m = mon("side", -1280, 1280, 720, 1.25, false);
        // Taskbar on the left; texture is sampled in monitor space, not work space.
        m.work_area.x += 100;
        m.work_area.width -= 100;
        let image = image::RgbImage::from_fn(640, 360, |x, y| {
            let v = if x < 320 {
                128
            } else if (x + y) % 2 == 0 {
                255
            } else {
                0
            };
            image::Rgb([v, v, v])
        });
        let grid = LumaGrid::from_rgb_image(&image);
        let size = (220., 126.);
        let (x, _) = scene_slot(&m, size, &[], Some(&grid), None);
        assert!(x + size.0 <= 640. / 1.25 - 80.);
        let blocked = RectF {
            x: 0.,
            y: 0.,
            width: 640. / 1.25 - 80.,
            height: m.logical_size.height,
        };
        let (x, y) = scene_slot(&m, size, &[blocked], Some(&grid), Some((20., 20.)));
        assert!(x >= blocked.width + 12.);
        assert!(x + size.0 <= f64::from(m.work_area.width) / m.scale && y >= 0.);
    }

    #[test]
    fn first_free_slot_avoids_overlaps() {
        let m1 = mon(r"\\.\DISPLAY1", 0, 1920, 1080, 1.0, true);
        let monitors = vec![m1.clone()];
        let mut placed: Vec<WidgetInstance> = Vec::new();

        for _ in 0..4 {
            let slot = first_free_slot(&monitors, None, &placed, (276.0, 132.0), None);
            for prev in &placed {
                let dx = (slot.x - prev.placement.x).abs();
                let dy = (slot.y - prev.placement.y).abs();
                assert!(dx >= 288.0 || dy >= 144.0);
            }
            let mut inst = defaults::default_widget(WidgetKind::Clock, Some(&m1));
            inst.placement = slot;
            placed.push(inst);
        }
    }
}
