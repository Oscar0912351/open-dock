//! Den frie skrivebordsvisning: hvor uret og modulerne står i tapetet.
//!
//! Uret søger et sted, hvor motivets kant kan dække lidt af cifrene.
//! Modulerne står i rolige søjler ved siden af. Intet lægges oven på
//! skrivebordsikoner eller andre widgets.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::config::schema::RectF;

use super::{monitors::MonitorInfo, plate::LumaGrid};

/// Logiske pixels fra skærmens øverste venstre hjørne.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SceneSlot {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub dark_ink: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ScenePlan {
    /// Tidslinjens boks; højden er skriftstørrelsen. Datoen står lige over.
    pub clock: Option<SceneSlot>,
    /// Søjler fra venstre mod højre. `height` er den største højde.
    pub stacks: Vec<SceneSlot>,
}

pub struct SceneRequest<'a> {
    pub monitor: &'a MonitorInfo,
    /// `None` for video og skærme uden analyseret tapet.
    pub luma: Option<&'a LumaGrid>,
    pub obstacles: &'a [RectF],
    /// Widgettens egen skalering.
    pub unit: f64,
    /// Tidslinjens bredde i em, hvis klyngen har et ur.
    pub clock_em: Option<f64>,
    pub stacks: usize,
    pub stack_width: f64,
}

// Inter: cifrene fylder fra 0,137 til 0,864 af en linje med højde 1 em.
const INK_TOP: f64 = 0.137;
const INK_BOTTOM: f64 = 0.864;
const DATE_EM: f64 = 0.2;
// Motivet må dække en del af et ciffer, aldrig sluge det.
const MAX_COVER: f64 = 0.42;
const MEAN_COVER: f64 = 0.2;
const DARK_INK_LUMA: f32 = 0.28;

struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

pub fn plan(req: &SceneRequest<'_>) -> ScenePlan {
    let mon = req.monitor;
    let scale = mon.scale.max(0.5);
    let area = Area {
        x: f64::from(mon.work_area.x - mon.rect.x) / scale,
        y: f64::from(mon.work_area.y - mon.rect.y) / scale,
        w: f64::from(mon.work_area.width) / scale,
        h: f64::from(mon.work_area.height) / scale,
    };
    let unit = req.unit.clamp(0.5, 2.0);
    let clock = req
        .clock_em
        .and_then(|em| place_clock(req, &area, em, unit));
    let stacks = place_stacks(req, &area, clock.as_ref(), unit);
    ScenePlan { clock, stacks }
}

fn overlap(a: &RectF, b: &RectF) -> f64 {
    ((a.x + a.width).min(b.x + b.width) - a.x.max(b.x)).max(0.)
        * ((a.y + a.height).min(b.y + b.height) - a.y.max(b.y)).max(0.)
}

fn blocked(rect: &RectF, obstacles: &[RectF]) -> f64 {
    obstacles.iter().map(|o| overlap(rect, o)).sum()
}

fn sample(req: &SceneRequest<'_>, rect: RectF) -> (f32, f32) {
    req.luma.map_or((0.15, 0.), |grid| {
        grid.sample(
            req.monitor.logical_size.width,
            req.monitor.logical_size.height,
            rect,
        )
    })
}

/// Motivets kant i logiske pixels ved `x`, eller `None` uden pålidelig kant.
fn ridge(mon: &MonitorInfo, x: f64) -> Option<f64> {
    let contour = &mon.sky_contour;
    if contour.len() < 2 || mon.moving_wallpaper {
        return None;
    }
    let at = (x / mon.logical_size.width * (contour.len() - 1) as f64).round();
    if at < 0. || at >= contour.len() as f64 {
        return None;
    }
    match contour[at as usize] {
        0 => None,
        v => Some(f64::from(v) / 65_535. * mon.logical_size.height),
    }
}

struct Depth {
    /// Tidslinjens top.
    y: f64,
    score: f64,
}

/// Find den grundlinje, hvor kanten dækker lidt af cifrene i dette udsnit.
fn depth_at(req: &SceneRequest<'_>, area: &Area, x: f64, width: f64, size: f64) -> Option<Depth> {
    const STEP: f64 = 4.;
    let ink = (INK_BOTTOM - INK_TOP) * size;
    let count = (width / STEP).floor() as usize + 1;
    let edge: Vec<f64> = (0..count)
        .filter_map(|i| ridge(req.monitor, x + i as f64 * STEP))
        .collect();
    if edge.len() * 20 < count * 17 {
        return None;
    }
    let highest = edge.iter().copied().fold(f64::INFINITY, f64::min);
    let cover = |base: f64, row: f64| ((base - row) / ink).clamp(0., 1.);
    let mean = |base: f64| edge.iter().map(|r| cover(base, *r)).sum::<f64>() / count as f64;
    let (mut low, mut base) = (highest, highest + MAX_COVER * ink);
    if mean(base) > MEAN_COVER {
        for _ in 0..12 {
            let mid = (low + base) / 2.;
            if mean(mid) > MEAN_COVER {
                base = mid;
            } else {
                low = mid;
            }
        }
        base = low;
    }
    let y = base - INK_BOTTOM * size;
    // Ingen plads til cifrene på himlen over kanten.
    if y - DATE_EM * size < area.y + 16. {
        return None;
    }
    let touched = edge.iter().filter(|r| cover(base, **r) > 0.05).count() as f64 / count as f64;
    // Et spring i kanten ville skære cifrene lodret over.
    let torn = edge
        .windows(2)
        .any(|p| p[0].min(p[1]) < base && (p[0] - p[1]).abs() > 0.25 * ink);
    let score = 0.6 * (mean(base) / MEAN_COVER).min(1.) + 0.4 * (touched / 0.6).min(1.)
        - if torn { 0.3 } else { 0. };
    (score >= 0.12).then_some(Depth { y, score })
}

fn clock_frame(x: f64, y: f64, width: f64, size: f64) -> RectF {
    RectF {
        x: x - 12.,
        y: y - DATE_EM * size,
        width: width + 24.,
        height: (1. + DATE_EM) * size,
    }
}

fn place_clock(req: &SceneRequest<'_>, area: &Area, em: f64, unit: f64) -> Option<SceneSlot> {
    const STEP: f64 = 8.;
    let margin = 32.0_f64.min(area.w / 8.);
    let full = (0.2 * req.monitor.logical_size.height).clamp(96., 260.) * unit.clamp(0.75, 1.5);
    let mut crowded: Option<(f64, SceneSlot)> = None;
    for shrink in [1., 0.8, 0.64, 0.5] {
        let size = (full * shrink).round();
        let width = (em * size).min(area.w);
        let flat_y = area.y + margin.max(0.1 * area.h) + DATE_EM * size;
        let span = (area.w - 2. * margin - width).max(0.);
        let first = area.x + (area.w - width - span) / 2.;
        let mut best: Option<(f64, SceneSlot)> = None;
        for i in 0..=(span / STEP) as usize {
            let x = first + i as f64 * STEP;
            let depth = depth_at(req, area, x, width, size);
            let y = depth.as_ref().map_or(flat_y, |d| d.y);
            let ink = RectF {
                x,
                y: y + INK_TOP * size,
                width,
                height: (INK_BOTTOM - INK_TOP) * size,
            };
            let (luma, detail) = sample(req, ink);
            let slot = SceneSlot {
                x,
                y,
                width,
                height: size,
                dark_ink: luma > DARK_INK_LUMA,
            };
            let hit = blocked(&clock_frame(x, y, width, size), req.obstacles);
            if hit > 0. {
                // Kun til nød: mindst muligt oven på det, der allerede står der.
                if shrink == 0.5 && crowded.as_ref().is_none_or(|(least, _)| hit < *least) {
                    crowded = Some((hit, slot));
                }
                continue;
            }
            let off_centre = (x + width / 2. - (area.x + area.w / 2.)).abs() / area.w;
            let score = depth.map_or(0., |d| d.score) - f64::from(detail) - 0.25 * off_centre;
            if best.as_ref().is_none_or(|(top, _)| score > *top) {
                best = Some((score, slot));
            }
        }
        if let Some((_, slot)) = best {
            return Some(slot);
        }
    }
    crowded.map(|(_, slot)| slot)
}

fn place_stacks(
    req: &SceneRequest<'_>,
    area: &Area,
    clock: Option<&SceneSlot>,
    unit: f64,
) -> Vec<SceneSlot> {
    if req.stacks == 0 {
        return Vec::new();
    }
    let margin = 32.0_f64.min(area.w / 8.);
    let edge = margin.min(16.);
    let width = req.stack_width.min(area.w);
    let probe = (0.42 * area.h).min(360. * unit);
    let gap = 56. * unit;
    let between = 32. * unit;
    // Søjlerne flugter med datoen, men bliver i den øverste del af billedet.
    let top = clock
        .map_or(area.y + margin, |c| c.y - DATE_EM * c.height)
        .clamp(area.y + margin, area.y + margin.max(0.3 * area.h));
    let centre = area.x + area.w / 2.;
    let (clock_left, clock_right) = clock.map_or((centre + gap / 2., centre - gap / 2.), |c| {
        (c.x, c.x + c.width)
    });
    let mut taken: Vec<RectF> = req.obstacles.to_vec();
    if let Some(c) = clock {
        taken.push(clock_frame(c.x, c.y, c.width, c.height));
    }
    let rect_at = |x: f64| RectF {
        x,
        y: top,
        width,
        height: probe,
    };
    let fits = |x: f64| x >= area.x + edge && x + width <= area.x + area.w - edge;
    let mut found: Vec<f64> = Vec::new();
    // Én på hver side af uret, hvis der er plads; ellers videre udad.
    for step in 0.. {
        if found.len() >= req.stacks {
            break;
        }
        let offset = f64::from(step) * (width + between);
        let sides = [
            clock_left - gap - width - offset,
            clock_right + gap + offset,
        ];
        if sides.iter().all(|x| !fits(*x)) {
            break;
        }
        for x in sides {
            if found.len() < req.stacks && fits(x) && blocked(&rect_at(x), &taken) == 0. {
                taken.push(rect_at(x));
                found.push(x);
            }
        }
    }
    // Et overfyldt skrivebord: vælg det sted, der dækker mindst. Intet modul
    // må forsvinde, fordi der mangler plads.
    while found.len() < req.stacks {
        let span = (area.w - width).max(0.);
        let x = (0..=(span / 8.) as usize)
            .map(|i| area.x + i as f64 * 8.)
            .min_by(|a, b| blocked(&rect_at(*a), &taken).total_cmp(&blocked(&rect_at(*b), &taken)))
            .unwrap_or(area.x);
        taken.push(rect_at(x));
        found.push(x);
    }
    found.sort_unstable_by(f64::total_cmp);
    found
        .into_iter()
        .map(|x| SceneSlot {
            x,
            y: top,
            width,
            height: (area.y + area.h - edge - top).max(1.),
            dark_ink: sample(req, rect_at(x)).0 > DARK_INK_LUMA,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::schema::{RectI, SizeF};

    fn monitor(contour: Vec<u16>) -> MonitorInfo {
        MonitorInfo {
            name: "A".into(),
            rect: RectI {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            work_area: RectI {
                x: 0,
                y: 0,
                width: 1920,
                height: 1032,
            },
            scale: 1.,
            logical_size: SizeF {
                width: 1920.,
                height: 1080.,
            },
            plate_path: "plate".into(),
            glass_plate_path: String::new(),
            avg_luma: 0.3,
            moving_wallpaper: false,
            sky_contour: contour,
            is_primary: true,
        }
    }

    /// Flat land at 60 % with one peak reaching 30 % around x = 1500.
    fn peak() -> Vec<u16> {
        (0..960)
            .map(|i| {
                let x = f64::from(i) * 2.;
                let rise = (1. - (x - 1500.).abs() / 300.).max(0.);
                ((0.6 - 0.3 * rise) * 65_535.) as u16
            })
            .collect()
    }

    fn request<'a>(mon: &'a MonitorInfo, obstacles: &'a [RectF]) -> SceneRequest<'a> {
        SceneRequest {
            monitor: mon,
            luma: None,
            obstacles,
            unit: 1.,
            clock_em: Some(2.7),
            stacks: 2,
            stack_width: 232.,
        }
    }

    #[test]
    fn clock_tucks_behind_the_peak_and_everything_stays_off_the_icons() {
        let mon = monitor(peak());
        let icons = [RectF {
            x: 0.,
            y: 0.,
            width: 600.,
            height: 1002.,
        }];
        let plan = plan(&request(&mon, &icons));
        let clock = plan.clock.unwrap();
        assert!(clock.x > 600. && clock.x + clock.width <= 1920.);
        // Somewhere under the clock the land reaches into the digits, and
        // nowhere does it swallow them.
        let ink_top = clock.y + INK_TOP * clock.height;
        let ink_bottom = clock.y + INK_BOTTOM * clock.height;
        let deepest = (0..=(clock.width / 4.) as usize)
            .filter_map(|i| ridge(&mon, clock.x + i as f64 * 4.))
            .map(|row| (ink_bottom - row) / (ink_bottom - ink_top))
            .fold(0., f64::max);
        assert!(deepest > 0.05 && deepest <= MAX_COVER + 0.01, "{deepest}");
        assert_eq!(plan.stacks.len(), 2);
        for (i, stack) in plan.stacks.iter().enumerate() {
            let rect = RectF {
                x: stack.x,
                y: stack.y,
                width: stack.width,
                height: 300.,
            };
            assert_eq!(blocked(&rect, &icons), 0.);
            assert!(stack.x + stack.width <= clock.x || stack.x >= clock.x + clock.width);
            assert!(i == 0 || plan.stacks[i - 1].x + plan.stacks[i - 1].width <= stack.x);
        }
    }

    #[test]
    fn without_a_contour_the_clock_sits_in_the_upper_part_between_two_stacks() {
        let mon = monitor(Vec::new());
        let plan = plan(&request(&mon, &[]));
        let clock = plan.clock.unwrap();
        assert!(clock.y < 0.3 * 1080.);
        assert!((clock.x + clock.width / 2. - 960.).abs() < 8.);
        assert!(plan.stacks[0].x + plan.stacks[0].width < clock.x);
        assert!(plan.stacks[1].x > clock.x + clock.width);
    }

    #[test]
    fn a_crowded_desktop_still_gets_every_stack() {
        let mon = monitor(Vec::new());
        let wall = [RectF {
            x: 0.,
            y: 0.,
            width: 1920.,
            height: 1032.,
        }];
        let plan = plan(&request(&mon, &wall));
        assert!(plan.clock.is_some());
        assert_eq!(plan.stacks.len(), 2);
    }
}
