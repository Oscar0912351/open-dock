use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

use image::{
    codecs::jpeg::JpegEncoder,
    imageops::{crop_imm, overlay, resize, FilterType},
    Rgb, RgbImage,
};

use crate::{
    config::schema::{RectF, ThemeId},
    error::AppError,
};

pub const LUMA_COLS: usize = 64;
pub const LUMA_ROWS: usize = 36;
const PLATE_JPEG_QUALITY: u8 = 82;
const GLASS_PLATE_JPEG_QUALITY: u8 = 84;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperPosition {
    Fill,
    Fit,
    Stretch,
    Center,
    Tile,
    Span,
}

impl WallpaperPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Fit => "fit",
            Self::Stretch => "stretch",
            Self::Center => "center",
            Self::Tile => "tile",
            Self::Span => "span",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlateSource {
    File(PathBuf),
    Solid([u8; 3]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectPx {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropF {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlateOp {
    /// Crop `(src)` from the source image and resize to `(dst)` on the output canvas.
    Blit { src: IntRect, dst: IntRect },
    /// Repeat source image tiles in monitor-pixel space onto the output canvas.
    Tile {
        tile_w: u32,
        tile_h: u32,
        monitor_w: u32,
        monitor_h: u32,
    },
}

#[derive(Debug, Clone)]
pub struct ComposeSpec {
    pub monitor: RectPx,
    pub virtual_bounds: RectPx,
    pub position: WallpaperPosition,
    pub bg: [u8; 3],
    pub output_width: u32,
    pub output_height: u32,
}

#[derive(Debug, Clone)]
pub struct LumaGrid {
    // Summed-area tables of E[L] and E[L²]. Widget moves and candidate slots
    // each need four reads, even for a large widget on a high-DPI screen.
    sums: Arc<[[f64; 2]]>,
}

impl Default for LumaGrid {
    fn default() -> Self {
        Self::uniform(0.15)
    }
}

impl LumaGrid {
    pub fn uniform(value: f32) -> Self {
        let l = f64::from(value.clamp(0.0, 1.0));
        Self::build(|_, _| [l, l * l])
    }

    fn build(mut cell: impl FnMut(usize, usize) -> [f64; 2]) -> Self {
        let stride = LUMA_COLS + 1;
        let mut sums = vec![[0.0; 2]; stride * (LUMA_ROWS + 1)];
        for y in 0..LUMA_ROWS {
            let mut row = [0.0; 2];
            for x in 0..LUMA_COLS {
                let moments = cell(x, y);
                let i = (y + 1) * stride + x + 1;
                for k in 0..2 {
                    row[k] += moments[k];
                    sums[i][k] = sums[i - stride][k] + row[k];
                }
            }
        }
        Self { sums: sums.into() }
    }

    pub fn from_rgb_image(img: &RgbImage) -> Self {
        let width = img.width().max(1);
        let height = img.height().max(1);
        Self::build(|col, row| {
            let y0 = (row as u64 * height as u64 / LUMA_ROWS as u64) as u32;
            let y1 = (((row + 1) as u64 * height as u64) / LUMA_ROWS as u64)
                .max(y0 as u64 + 1)
                .min(height as u64) as u32;

            let x0 = (col as u64 * width as u64 / LUMA_COLS as u64) as u32;
            let x1 = (((col + 1) as u64 * width as u64) / LUMA_COLS as u64)
                .max(x0 as u64 + 1)
                .min(width as u64) as u32;

            let mut sum = 0.0_f64;
            let mut squares = 0.0;
            for py in y0..y1 {
                for px in x0..x1 {
                    let p = img.get_pixel(px, py);
                    let l = f64::from(srgb_to_luma(p[0], p[1], p[2]));
                    sum += l;
                    squares += l * l;
                }
            }
            let count = f64::from(x1 - x0) * f64::from(y1 - y0);
            [sum / count, squares / count]
        })
    }

    /// Mean linear luminance and its standard deviation, including fine texture within cells.
    pub fn sample(
        &self,
        monitor_logical_w: f64,
        monitor_logical_h: f64,
        rect: RectF,
    ) -> (f32, f32) {
        if monitor_logical_w <= 0.0 || monitor_logical_h <= 0.0 {
            return (0.15, 0.5);
        }
        let sx = LUMA_COLS as f64 / monitor_logical_w;
        let sy = LUMA_ROWS as f64 / monitor_logical_h;
        let x0 = ((rect.x * sx) as usize).min(LUMA_COLS - 1);
        let y0 = ((rect.y * sy) as usize).min(LUMA_ROWS - 1);
        let x1 = (((rect.x + rect.width) * sx).ceil() as usize).clamp(x0 + 1, LUMA_COLS);
        let y1 = (((rect.y + rect.height) * sy).ceil() as usize).clamp(y0 + 1, LUMA_ROWS);
        let at = |x, y| self.sums[y * (LUMA_COLS + 1) + x];
        let [a, b, c, d] = [at(x1, y1), at(x0, y1), at(x1, y0), at(x0, y0)];
        let n = ((x1 - x0) * (y1 - y0)) as f64;
        let mean = (a[0] - b[0] - c[0] + d[0]) / n;
        let variance = (a[1] - b[1] - c[1] + d[1]) / n - mean * mean;
        (mean.clamp(0.0, 1.0) as f32, variance.max(0.0).sqrt() as f32)
    }

    pub fn average(&self) -> f32 {
        (self.sums[(LUMA_ROWS + 1) * (LUMA_COLS + 1) - 1][0] / (LUMA_ROWS * LUMA_COLS) as f64)
            as f32
    }
}

pub fn srgb_to_luma(r: u8, g: u8, b: u8) -> f32 {
    static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|channel| {
            let c = channel as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    let lut = &*LINEAR;
    0.2126 * lut[r as usize] + 0.7152 * lut[g as usize] + 0.0722 * lut[b as usize]
}

/// Trace one continuous sky/land edge in the already composed monitor image.
/// A broad contrast step distinguishes a ridge from fine texture; the sharp
/// step locates the edge. Work is bounded and independent of monitor DPI.
///
/// One value per image column (at most 1024): the first land row as a fraction
/// of the image height in u16, or 0 where the column has no reliable edge.
pub fn sky_contour(img: &RgbImage) -> Vec<u16> {
    const COLS: usize = 256;
    const MIN: usize = 12;
    const MAX: usize = 218;
    let (w, h) = img.dimensions();
    if w < COLS as u32 || h < 128 {
        return Vec::new();
    }
    let mut back = vec![[0u8; 256]; COLS];
    let mut evidence = vec![[0i16; 256]; COLS];
    let mut prev = [0i32; 256];
    let mut sky_columns = 0;
    for col in 0..COLS {
        let x = col as u32 * (w - 1) / 255;
        let mut sum = [0i32; 257];
        let mut sky = 0;
        for y in 0..256 {
            let [r, g, b] = img.get_pixel(x, y as u32 * (h - 1) / 255).0.map(i32::from);
            sum[y + 1] = sum[y] + (r + 2 * g + b) / 4;
            if y < 40 && b >= r - 6 && b >= g - 6 && b > 92 {
                sky += 1;
            }
        }
        if sky >= 24 {
            sky_columns += 1;
        }
        let mut next = [0i32; 256];
        for y in MIN..=MAX {
            let step =
                |radius: usize| (2 * sum[y] - sum[y - radius] - sum[y + radius]) / radius as i32;
            let edge = (2 * step(1) + step(4) + step(12)).clamp(-180, 320);
            evidence[col][y] = edge as i16;
            let (mut best, mut from) = (prev[y], y);
            let near = y.saturating_sub(4).max(MIN)..=(y + 4).min(MAX);
            for (p, score) in prev.iter().enumerate().skip(*near.start()) {
                if p > *near.end() {
                    break;
                }
                let score = score - 8 * p.abs_diff(y) as i32;
                if score > best {
                    (best, from) = (score, p);
                }
            }
            next[y] = best + edge;
            back[col][y] = from as u8;
        }
        prev = next;
    }
    let mut y = (MIN..=MAX).max_by_key(|&row| prev[row]).unwrap_or(MIN);
    if sky_columns < COLS / 2 || prev[y] < 75 * COLS as i32 {
        return Vec::new();
    }
    let mut contour = [0; COLS];
    for x in (0..COLS).rev() {
        if evidence[x][y] >= 24 {
            contour[x] = y as u8;
        }
        y = back[x][y] as usize;
    }
    // Bridge isolated weak samples only, never extrapolate across an object.
    for x in 1..COLS - 1 {
        if contour[x] == 0 && contour[x - 1] != 0 && contour[x + 1] != 0 {
            contour[x] = ((u16::from(contour[x - 1]) + u16::from(contour[x + 1])) / 2) as u8;
        }
    }
    if contour.iter().filter(|v| **v != 0).count() < COLS * 2 / 3 {
        return Vec::new();
    }
    refine_contour(img, &contour)
}

/// The coarse trace is 256 x 256. A silhouette only reads as depth when the
/// cut follows the ridge pixel for pixel, so relocate the edge in every image
/// column, within the few rows the coarse trace leaves open.
fn refine_contour(img: &RgbImage, coarse: &[u8; 256]) -> Vec<u16> {
    let (w, h) = img.dimensions();
    let cols = (w as usize).min(1024);
    let radius = (3 * h).div_ceil(255) as i32;
    const SPAN: i32 = 2;
    let luma = |x: u32, y: i32| {
        let [r, g, b] = img.get_pixel(x, y as u32).0.map(i32::from);
        (r + 2 * g + b) / 4
    };
    let mut rows = vec![-1i32; cols];
    for (i, row) in rows.iter_mut().enumerate() {
        let x = (i as u64 * u64::from(w - 1) / (cols as u64 - 1)) as u32;
        let at = x as f32 * 255.0 / (w - 1) as f32;
        let left = at.floor() as usize;
        let (a, b) = (coarse[left], coarse[(left + 1).min(255)]);
        let centre = match (a, b) {
            (0, 0) => continue,
            (0, y) | (y, 0) => f32::from(y),
            (a, b) => f32::from(a) + (f32::from(b) - f32::from(a)) * (at - left as f32),
        };
        let centre = (centre * (h - 1) as f32 / 255.0).round() as i32;
        let mut best = (i32::MIN, centre);
        for y in (centre - radius).max(SPAN)..=(centre + radius).min(h as i32 - SPAN) {
            let step: i32 = (0..SPAN).map(|d| luma(x, y - 1 - d) - luma(x, y + d)).sum();
            // Prefer the coarse row on a tie, so flat haze cannot wander.
            let score = step * 8 - (y - centre).abs();
            if score > best.0 {
                best = (score, y);
            }
        }
        *row = best.1;
    }
    // A single column that jumps away from both neighbours is noise.
    let raw = rows.clone();
    for i in 1..cols - 1 {
        let (a, b, c) = (raw[i - 1], raw[i], raw[i + 1]);
        if a >= 0 && b >= 0 && c >= 0 {
            rows[i] = a.max(b).min(a.min(b).max(c));
        }
    }
    rows.into_iter()
        .map(|y| {
            if y < 0 {
                0
            } else {
                ((y as f32 / h as f32) * 65_535.0)
                    .round()
                    .clamp(1.0, 65_535.0) as u16
            }
        })
        .collect()
}

pub fn output_dimensions(monitor_w: u32, monitor_h: u32) -> (u32, u32) {
    let mw = monitor_w.max(1);
    let mh = monitor_h.max(1);
    let target_w = ((mw as f64 * 0.5).round() as u32).max(960).min(mw);
    let target_h = ((target_w as f64 * mh as f64 / mw as f64).round() as u32).max(1);
    (target_w, target_h)
}

pub fn compute_fill_crop(img_w: u32, img_h: u32, target_w: u32, target_h: u32) -> CropF {
    let iw = img_w.max(1) as f64;
    let ih = img_h.max(1) as f64;
    let tw = target_w.max(1) as f64;
    let th = target_h.max(1) as f64;
    let scale = (tw / iw).max(th / ih);
    let src_w = (tw / scale).min(iw);
    let src_h = (th / scale).min(ih);
    let src_x = ((iw - src_w) * 0.5).max(0.0);
    let src_y = ((ih - src_h) * 0.5).max(0.0);
    CropF {
        x: src_x,
        y: src_y,
        width: src_w,
        height: src_h,
    }
}

pub fn compute_span_crop(img_w: u32, img_h: u32, virtual_bounds: RectPx, monitor: RectPx) -> CropF {
    let iw = img_w.max(1) as f64;
    let ih = img_h.max(1) as f64;
    let vw = virtual_bounds.width.max(1) as f64;
    let vh = virtual_bounds.height.max(1) as f64;
    let scale = (vw / iw).max(vh / ih);

    let virt_src_w = vw / scale;
    let virt_src_h = vh / scale;
    let virt_src_x = (iw - virt_src_w) * 0.5;
    let virt_src_y = (ih - virt_src_h) * 0.5;

    let ox = (monitor.x - virtual_bounds.x) as f64;
    let oy = (monitor.y - virtual_bounds.y) as f64;
    let src_x = (virt_src_x + ox / scale).clamp(0.0, iw - 1.0);
    let src_y = (virt_src_y + oy / scale).clamp(0.0, ih - 1.0);
    let src_w = (monitor.width.max(1) as f64 / scale)
        .min(iw - src_x)
        .max(1.0);
    let src_h = (monitor.height.max(1) as f64 / scale)
        .min(ih - src_y)
        .max(1.0);

    CropF {
        x: src_x,
        y: src_y,
        width: src_w,
        height: src_h,
    }
}

pub fn plan_plate_op(img_w: u32, img_h: u32, spec: &ComposeSpec) -> Option<PlateOp> {
    let iw = img_w.max(1);
    let ih = img_h.max(1);
    let mw = spec.monitor.width.max(1);
    let mh = spec.monitor.height.max(1);
    let ow = spec.output_width.max(1);
    let oh = spec.output_height.max(1);
    let out_sx = ow as f64 / mw as f64;
    let out_sy = oh as f64 / mh as f64;

    match spec.position {
        WallpaperPosition::Fill => {
            let crop = compute_fill_crop(iw, ih, mw, mh);
            Some(PlateOp::Blit {
                src: crop_to_int_rect(crop, iw, ih),
                dst: IntRect {
                    x: 0,
                    y: 0,
                    width: ow,
                    height: oh,
                },
            })
        }
        WallpaperPosition::Span => {
            let crop = compute_span_crop(iw, ih, spec.virtual_bounds, spec.monitor);
            Some(PlateOp::Blit {
                src: crop_to_int_rect(crop, iw, ih),
                dst: IntRect {
                    x: 0,
                    y: 0,
                    width: ow,
                    height: oh,
                },
            })
        }
        WallpaperPosition::Stretch => Some(PlateOp::Blit {
            src: IntRect {
                x: 0,
                y: 0,
                width: iw,
                height: ih,
            },
            dst: IntRect {
                x: 0,
                y: 0,
                width: ow,
                height: oh,
            },
        }),
        WallpaperPosition::Fit => {
            let scale = (mw as f64 / iw as f64).min(mh as f64 / ih as f64);
            let fit_w = iw as f64 * scale;
            let fit_h = ih as f64 * scale;
            let mon_x = (mw as f64 - fit_w) * 0.5;
            let mon_y = (mh as f64 - fit_h) * 0.5;
            let dst_x = (mon_x * out_sx).round() as i32;
            let dst_y = (mon_y * out_sy).round() as i32;
            let dst_w = (fit_w * out_sx).round().max(1.0) as u32;
            let dst_h = (fit_h * out_sy).round().max(1.0) as u32;
            Some(PlateOp::Blit {
                src: IntRect {
                    x: 0,
                    y: 0,
                    width: iw,
                    height: ih,
                },
                dst: IntRect {
                    x: dst_x.clamp(0, ow as i32 - 1),
                    y: dst_y.clamp(0, oh as i32 - 1),
                    width: dst_w.min(ow),
                    height: dst_h.min(oh),
                },
            })
        }
        WallpaperPosition::Center => {
            let mon_x = (mw as i32 - iw as i32) / 2;
            let mon_y = (mh as i32 - ih as i32) / 2;
            let vis_x0 = mon_x.max(0);
            let vis_y0 = mon_y.max(0);
            let vis_x1 = (mon_x + iw as i32).min(mw as i32);
            let vis_y1 = (mon_y + ih as i32).min(mh as i32);
            if vis_x1 <= vis_x0 || vis_y1 <= vis_y0 {
                return None;
            }
            let src_x = (vis_x0 - mon_x) as u32;
            let src_y = (vis_y0 - mon_y) as u32;
            let src_w = (vis_x1 - vis_x0) as u32;
            let src_h = (vis_y1 - vis_y0) as u32;

            let dst_x = (vis_x0 as f64 * out_sx).round() as i32;
            let dst_y = (vis_y0 as f64 * out_sy).round() as i32;
            let dst_w = (src_w as f64 * out_sx).round().max(1.0) as u32;
            let dst_h = (src_h as f64 * out_sy).round().max(1.0) as u32;
            Some(PlateOp::Blit {
                src: IntRect {
                    x: src_x as i32,
                    y: src_y as i32,
                    width: src_w,
                    height: src_h,
                },
                dst: IntRect {
                    x: dst_x.clamp(0, ow as i32 - 1),
                    y: dst_y.clamp(0, oh as i32 - 1),
                    width: dst_w.min(ow),
                    height: dst_h.min(oh),
                },
            })
        }
        WallpaperPosition::Tile => Some(PlateOp::Tile {
            tile_w: iw,
            tile_h: ih,
            monitor_w: mw,
            monitor_h: mh,
        }),
    }
}

fn crop_to_int_rect(crop: CropF, max_w: u32, max_h: u32) -> IntRect {
    let x = (crop.x.round() as i32).clamp(0, max_w.saturating_sub(1) as i32);
    let y = (crop.y.round() as i32).clamp(0, max_h.saturating_sub(1) as i32);
    let width = (crop.width.round() as u32).clamp(1, max_w - x as u32);
    let height = (crop.height.round() as u32).clamp(1, max_h - y as u32);
    IntRect {
        x,
        y,
        width,
        height,
    }
}

pub fn compose_plate_image(source_img: Option<&RgbImage>, spec: &ComposeSpec) -> RgbImage {
    let ow = spec.output_width.max(1);
    let oh = spec.output_height.max(1);
    let mut canvas = RgbImage::from_pixel(ow, oh, Rgb(spec.bg));

    let Some(rgb) = source_img else {
        return canvas;
    };
    let (iw, ih) = rgb.dimensions();
    if iw == 0 || ih == 0 {
        return canvas;
    }

    let Some(op) = plan_plate_op(iw, ih, spec) else {
        return canvas;
    };

    match op {
        PlateOp::Blit { src, dst } => {
            let cropped = crop_imm(
                rgb,
                src.x.max(0) as u32,
                src.y.max(0) as u32,
                src.width,
                src.height,
            );
            let scaled = resize(
                &*cropped,
                dst.width.max(1),
                dst.height.max(1),
                FilterType::Triangle,
            );
            overlay(&mut canvas, &scaled, dst.x as i64, dst.y as i64);
        }
        PlateOp::Tile {
            tile_w,
            tile_h,
            monitor_w,
            monitor_h,
        } => {
            let out_sx = ow as f64 / monitor_w.max(1) as f64;
            let out_sy = oh as f64 / monitor_h.max(1) as f64;
            let scaled_tile_w = ((tile_w as f64 * out_sx).round() as u32).max(1);
            let scaled_tile_h = ((tile_h as f64 * out_sy).round() as u32).max(1);
            let scaled_tile = resize(rgb, scaled_tile_w, scaled_tile_h, FilterType::Triangle);

            let mut ty = 0_u32;
            while ty < monitor_h {
                let dst_y0 = (ty as f64 * out_sy).round() as u32;
                let next_ty = (ty + tile_h).min(monitor_h);
                let dst_y1 = ((next_ty as f64 * out_sy).round() as u32).min(oh);
                let copy_h = dst_y1.saturating_sub(dst_y0).min(scaled_tile_h);

                let mut tx = 0_u32;
                while tx < monitor_w {
                    let dst_x0 = (tx as f64 * out_sx).round() as u32;
                    let next_tx = (tx + tile_w).min(monitor_w);
                    let dst_x1 = ((next_tx as f64 * out_sx).round() as u32).min(ow);
                    let copy_w = dst_x1.saturating_sub(dst_x0).min(scaled_tile_w);

                    if copy_w > 0 && copy_h > 0 {
                        let patch = crop_imm(&scaled_tile, 0, 0, copy_w, copy_h);
                        overlay(&mut canvas, &*patch, dst_x0 as i64, dst_y0 as i64);
                    }
                    tx += tile_w;
                }
                ty += tile_h;
            }
        }
    }

    canvas
}

pub fn plate_hash(
    source_tag: &str,
    mtime_nanos: u128,
    monitor: RectPx,
    virtual_bounds: RectPx,
    position: WallpaperPosition,
    bg: [u8; 3],
) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };

    feed(source_tag.as_bytes());
    feed(&mtime_nanos.to_le_bytes());
    feed(&monitor.x.to_le_bytes());
    feed(&monitor.y.to_le_bytes());
    feed(&monitor.width.to_le_bytes());
    feed(&monitor.height.to_le_bytes());
    feed(&virtual_bounds.x.to_le_bytes());
    feed(&virtual_bounds.y.to_le_bytes());
    feed(&virtual_bounds.width.to_le_bytes());
    feed(&virtual_bounds.height.to_le_bytes());
    feed(position.as_str().as_bytes());
    feed(&bg);

    format!("{h:016x}")
}

pub fn save_jpeg_82(img: &RgbImage, path: &Path) -> Result<(), AppError> {
    save_jpeg_with_quality(img, path, PLATE_JPEG_QUALITY)
}

pub fn save_glass_jpeg(img: &RgbImage, path: &Path) -> Result<(), AppError> {
    save_jpeg_with_quality(img, path, GLASS_PLATE_JPEG_QUALITY)
}

fn save_jpeg_with_quality(img: &RgbImage, path: &Path, quality: u8) -> Result<(), AppError> {
    let mut bytes = Vec::new();
    {
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, quality);
        encoder
            .encode_image(img)
            .map_err(|e| AppError::Other(format!("Kunne ikke kode plade-JPEG: {e}")))?;
    }
    crate::util::write_atomic(path, &bytes)?;
    Ok(())
}

/// Beregn effektiv logisk blur-radius (px) og mætningsfaktor for et tema + glasstyrke.
/// Matcher formlen i `WidgetShell.css` og `aurora.css`/`laerk.css`/`grafit.css`.
pub fn theme_glass_params(theme: ThemeId, glass_strength: f32) -> (f32, f32) {
    let (base_blur, sat) = match theme {
        ThemeId::Aurora => (26.0_f32, 1.18_f32),
        ThemeId::Laerk => (14.0_f32, 1.00_f32),
        ThemeId::Grafit => (24.0_f32, 1.50_f32),
    };
    let gs = if glass_strength.is_finite() {
        glass_strength.clamp(0.6, 1.4)
    } else {
        1.0
    };
    let mult = ((gs - 0.44) * 1.785).max(0.25);
    (base_blur * mult, sat)
}

pub fn glass_plate_dimensions(source_w: u32, source_h: u32, blur_logical: f32) -> (u32, u32) {
    let sw = source_w.max(1);
    let sh = source_h.max(1);
    let max_w = if blur_logical >= 12.0 { 640 } else { 960 };
    let target_w = sw.min(max_w).max(1);
    let target_h = ((target_w as f64 * sh as f64 / sw as f64).round() as u32).max(1);
    (target_w, target_h)
}

/// Producerer en forud-sløret og mætningsjusteret glasplade i CPU (O(W*H) 3-pass box blur),
/// så skrivebordswidgets slipper for live GPU `filter: blur()` + overscan-render-targets.
pub fn compose_glass_plate(
    sharp_plate: &RgbImage,
    monitor_logical_w: f64,
    blur_logical: f32,
    sat: f32,
) -> RgbImage {
    let (sw, sh) = sharp_plate.dimensions();
    if sw == 0 || sh == 0 {
        return sharp_plate.clone();
    }
    let (gw, gh) = glass_plate_dimensions(sw, sh, blur_logical);
    let mut img = if gw < sw || gh < sh {
        resize(sharp_plate, gw, gh, FilterType::Triangle)
    } else {
        sharp_plate.clone()
    };

    let scale_ratio = gw as f32 / monitor_logical_w.max(1.0) as f32;
    let sigma = (blur_logical * scale_ratio).clamp(0.0, 128.0);
    if sigma >= 0.4 {
        box_blur_3pass(&mut img, sigma);
    }
    if (sat - 1.0).abs() > 0.005 {
        apply_saturation(&mut img, sat);
    }
    img
}

fn boxes_for_gauss(sigma: f32) -> [usize; 3] {
    let n = 3.0_f32;
    let w_ideal = ((12.0 * sigma * sigma / n) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma - n * (wl * wl) as f32 - 4.0 * n * wl as f32 - 3.0 * n)
        / (-4.0 * wl as f32 - 4.0);
    let m = m_ideal.round().clamp(0.0, n) as usize;
    let mut out = [1usize; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        let size = if i < m { wl } else { wu } as usize;
        *slot = size / 2;
    }
    out
}

fn box_blur_3pass(img: &mut RgbImage, sigma: f32) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w <= 1 || h <= 1 {
        return;
    }
    let radii = boxes_for_gauss(sigma);
    let mut scratch = vec![0u8; w * h * 3];
    let buf = img.as_mut();

    for r in radii {
        if r == 0 {
            continue;
        }
        box_blur_h(buf, &mut scratch, w, h, r);
        box_blur_v(&scratch, buf, w, h, r);
    }
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let inv = 1.0_f32 / (2 * r + 1) as f32;
    let wm = w - 1;
    for y in 0..h {
        let row = y * w * 3;
        let first = [src[row] as u32, src[row + 1] as u32, src[row + 2] as u32];
        let last_off = row + wm * 3;
        let last = [
            src[last_off] as u32,
            src[last_off + 1] as u32,
            src[last_off + 2] as u32,
        ];
        let mut acc = [
            first[0] * (r as u32 + 1),
            first[1] * (r as u32 + 1),
            first[2] * (r as u32 + 1),
        ];
        for x in 0..r {
            let idx = row + x.min(wm) * 3;
            acc[0] += src[idx] as u32;
            acc[1] += src[idx + 1] as u32;
            acc[2] += src[idx + 2] as u32;
        }
        for x in 0..w {
            let add_x = x + r;
            let add_px = if add_x <= wm {
                let idx = row + add_x * 3;
                [src[idx] as u32, src[idx + 1] as u32, src[idx + 2] as u32]
            } else {
                last
            };
            let sub_px = if x > r {
                let idx = row + (x - r - 1) * 3;
                [src[idx] as u32, src[idx + 1] as u32, src[idx + 2] as u32]
            } else {
                first
            };
            if x > 0 {
                acc[0] = acc[0] + add_px[0] - sub_px[0];
                acc[1] = acc[1] + add_px[1] - sub_px[1];
                acc[2] = acc[2] + add_px[2] - sub_px[2];
            } else {
                let idx = row + r.min(wm) * 3;
                acc[0] = acc[0] + src[idx] as u32 - first[0];
                acc[1] = acc[1] + src[idx + 1] as u32 - first[1];
                acc[2] = acc[2] + src[idx + 2] as u32 - first[2];
            }
            let out = row + x * 3;
            dst[out] = (acc[0] as f32 * inv + 0.5).clamp(0.0, 255.0) as u8;
            dst[out + 1] = (acc[1] as f32 * inv + 0.5).clamp(0.0, 255.0) as u8;
            dst[out + 2] = (acc[2] as f32 * inv + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let inv = 1.0_f32 / (2 * r + 1) as f32;
    let hm = h - 1;
    let stride = w * 3;
    for x in 0..w {
        let col = x * 3;
        let first = [src[col] as u32, src[col + 1] as u32, src[col + 2] as u32];
        let last_off = hm * stride + col;
        let last = [
            src[last_off] as u32,
            src[last_off + 1] as u32,
            src[last_off + 2] as u32,
        ];
        let mut acc = [
            first[0] * (r as u32 + 1),
            first[1] * (r as u32 + 1),
            first[2] * (r as u32 + 1),
        ];
        for y in 0..r {
            let idx = y.min(hm) * stride + col;
            acc[0] += src[idx] as u32;
            acc[1] += src[idx + 1] as u32;
            acc[2] += src[idx + 2] as u32;
        }
        for y in 0..h {
            let add_y = y + r;
            let add_px = if add_y <= hm {
                let idx = add_y * stride + col;
                [src[idx] as u32, src[idx + 1] as u32, src[idx + 2] as u32]
            } else {
                last
            };
            let sub_px = if y > r {
                let idx = (y - r - 1) * stride + col;
                [src[idx] as u32, src[idx + 1] as u32, src[idx + 2] as u32]
            } else {
                first
            };
            if y > 0 {
                acc[0] = acc[0] + add_px[0] - sub_px[0];
                acc[1] = acc[1] + add_px[1] - sub_px[1];
                acc[2] = acc[2] + add_px[2] - sub_px[2];
            } else {
                let idx = r.min(hm) * stride + col;
                acc[0] = acc[0] + src[idx] as u32 - first[0];
                acc[1] = acc[1] + src[idx + 1] as u32 - first[1];
                acc[2] = acc[2] + src[idx + 2] as u32 - first[2];
            }
            let out = y * stride + col;
            dst[out] = (acc[0] as f32 * inv + 0.5).clamp(0.0, 255.0) as u8;
            dst[out + 1] = (acc[1] as f32 * inv + 0.5).clamp(0.0, 255.0) as u8;
            dst[out + 2] = (acc[2] as f32 * inv + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
}

fn apply_saturation(img: &mut RgbImage, s: f32) {
    let inv = 1.0 - s;
    let r_w = 0.2126 * inv;
    let g_w = 0.7152 * inv;
    let b_w = 0.0722 * inv;
    let m00 = r_w + s;
    let m11 = g_w + s;
    let m22 = b_w + s;

    for px in img.as_mut().as_chunks_mut::<3>().0 {
        let r = px[0] as f32;
        let g = px[1] as f32;
        let b = px[2] as f32;
        px[0] = (m00 * r + g_w * g + b_w * b + 0.5).clamp(0.0, 255.0) as u8;
        px[1] = (r_w * r + m11 * g + b_w * b + 0.5).clamp(0.0, 255.0) as u8;
        px[2] = (r_w * r + g_w * g + m22 * b + 0.5).clamp(0.0, 255.0) as u8;
    }
}

pub fn prune_old_plates(dir: &Path, keep_names: &HashSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with("plate-") && name.ends_with(".jpg") && !keep_names.contains(name) {
            if let Err(error) = fs::remove_file(&path) {
                log::warn!("Kunne ikke slette gammel plade {name}: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(pos: WallpaperPosition, mon: RectPx, virt: RectPx) -> ComposeSpec {
        let (ow, oh) = output_dimensions(mon.width, mon.height);
        ComposeSpec {
            monitor: mon,
            virtual_bounds: virt,
            position: pos,
            bg: [10, 20, 30],
            output_width: ow,
            output_height: oh,
        }
    }

    #[test]
    fn output_dimensions_follow_half_size_with_960_floor() {
        assert_eq!(output_dimensions(1920, 1080), (960, 540));
        assert_eq!(output_dimensions(2560, 1440), (1280, 720));
        assert_eq!(output_dimensions(3840, 2160), (1920, 1080));
        assert_eq!(output_dimensions(1280, 720), (960, 540));
        assert_eq!(output_dimensions(800, 600), (800, 600));
    }

    #[test]
    fn fill_crops_horizontally_or_vertically_centered() {
        let mon = RectPx {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        // Square 1000x1000 image on 16:9 monitor -> crop vertical middle (1000 x 562.5)
        let op = plan_plate_op(1000, 1000, &spec(WallpaperPosition::Fill, mon, mon)).unwrap();
        match op {
            PlateOp::Blit { src, dst } => {
                assert_eq!(src.x, 0);
                assert_eq!(src.width, 1000);
                assert!((src.y - 219).abs() <= 1);
                assert!((src.height as i32 - 563).abs() <= 1);
                assert_eq!(
                    dst,
                    IntRect {
                        x: 0,
                        y: 0,
                        width: 960,
                        height: 540
                    }
                );
            }
            _ => panic!("Expected Blit for Fill"),
        }
    }

    #[test]
    fn fit_letterboxes_with_centered_destination() {
        let mon = RectPx {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        // 1000x1000 image on 1920x1080 -> fits height (540 in 960x540 output), x centered at (960-540)/2 = 210
        let op = plan_plate_op(1000, 1000, &spec(WallpaperPosition::Fit, mon, mon)).unwrap();
        match op {
            PlateOp::Blit { src, dst } => {
                assert_eq!(
                    src,
                    IntRect {
                        x: 0,
                        y: 0,
                        width: 1000,
                        height: 1000
                    }
                );
                assert_eq!(
                    dst,
                    IntRect {
                        x: 210,
                        y: 0,
                        width: 540,
                        height: 540
                    }
                );
            }
            _ => panic!("Expected Blit for Fit"),
        }
    }

    #[test]
    fn stretch_uses_full_source_and_full_output() {
        let mon = RectPx {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let op = plan_plate_op(800, 600, &spec(WallpaperPosition::Stretch, mon, mon)).unwrap();
        assert_eq!(
            op,
            PlateOp::Blit {
                src: IntRect {
                    x: 0,
                    y: 0,
                    width: 800,
                    height: 600
                },
                dst: IntRect {
                    x: 0,
                    y: 0,
                    width: 960,
                    height: 540
                },
            }
        );
    }

    #[test]
    fn center_keeps_native_size_and_crops_if_larger() {
        let mon = RectPx {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        // Smaller 400x200 image -> centered at (760, 440) monitor coords -> (380, 220, 200, 100) output
        let small = plan_plate_op(400, 200, &spec(WallpaperPosition::Center, mon, mon)).unwrap();
        assert_eq!(
            small,
            PlateOp::Blit {
                src: IntRect {
                    x: 0,
                    y: 0,
                    width: 400,
                    height: 200
                },
                dst: IntRect {
                    x: 380,
                    y: 220,
                    width: 200,
                    height: 100
                },
            }
        );

        // Larger 2400x1400 image -> centered crop (240, 160, 1920, 1080) -> full output (0, 0, 960, 540)
        let large = plan_plate_op(2400, 1400, &spec(WallpaperPosition::Center, mon, mon)).unwrap();
        assert_eq!(
            large,
            PlateOp::Blit {
                src: IntRect {
                    x: 240,
                    y: 160,
                    width: 1920,
                    height: 1080
                },
                dst: IntRect {
                    x: 0,
                    y: 0,
                    width: 960,
                    height: 540
                },
            }
        );
    }

    #[test]
    fn span_splits_virtual_desktop_across_two_monitors() {
        let virt = RectPx {
            x: 0,
            y: 0,
            width: 3840,
            height: 1080,
        };
        let left = RectPx {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let right = RectPx {
            x: 1920,
            y: 0,
            width: 1920,
            height: 1080,
        };

        let op_left =
            plan_plate_op(3840, 2160, &spec(WallpaperPosition::Span, left, virt)).unwrap();
        let op_right =
            plan_plate_op(3840, 2160, &spec(WallpaperPosition::Span, right, virt)).unwrap();

        assert_eq!(
            op_left,
            PlateOp::Blit {
                src: IntRect {
                    x: 0,
                    y: 540,
                    width: 1920,
                    height: 1080
                },
                dst: IntRect {
                    x: 0,
                    y: 0,
                    width: 960,
                    height: 540
                },
            }
        );
        assert_eq!(
            op_right,
            PlateOp::Blit {
                src: IntRect {
                    x: 1920,
                    y: 540,
                    width: 1920,
                    height: 1080
                },
                dst: IntRect {
                    x: 0,
                    y: 0,
                    width: 960,
                    height: 540
                },
            }
        );
    }

    #[test]
    fn skyline_uses_image_coordinates_and_rejects_unbroken_sky() {
        let img = RgbImage::from_fn(512, 256, |x, y| {
            if y < 64 + x / 8 {
                Rgb([85, 160, 220])
            } else {
                Rgb([40, 64, 45])
            }
        });
        let contour = sky_contour(&img);
        assert_eq!(contour.len(), 512);
        // Column 256: the land starts at row 64 + 256 / 8 = 96 of 256.
        assert!(contour[256].abs_diff(96 * 256) <= 128);
        let solid = RgbImage::from_pixel(512, 256, Rgb([85, 160, 220]));
        assert!(sky_contour(&solid).is_empty());
    }

    #[test]
    fn compose_tile_and_solid_and_luma_grid_work() {
        let mon = RectPx {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let s = spec(WallpaperPosition::Tile, mon, mon);

        // Two-tone 64x64 tile: top half black, bottom half white
        let mut tile = RgbImage::new(64, 64);
        for y in 0..64 {
            let color = if y < 32 {
                Rgb([0, 0, 0])
            } else {
                Rgb([255, 255, 255])
            };
            for x in 0..64 {
                tile.put_pixel(x, y, color);
            }
        }
        let composed = compose_plate_image(Some(&tile), &s);
        assert_eq!(composed.dimensions(), (960, 540));
        // Top-left pixel should be dark, 16px down (= 32px in monitor -> scaled 0.5 = 16px) should be bright
        assert!(composed.get_pixel(4, 4)[0] < 30);
        assert!(composed.get_pixel(4, 24)[0] > 220);

        // Solid fallback
        let solid = compose_plate_image(None, &s);
        assert_eq!(solid.get_pixel(100, 100), &Rgb([10, 20, 30]));

        // Luma grid on split image (left half black, right half white)
        let mut split = RgbImage::new(960, 540);
        for y in 0..540 {
            for x in 0..960 {
                split.put_pixel(
                    x,
                    y,
                    if x < 480 {
                        Rgb([0, 0, 0])
                    } else {
                        Rgb([255, 255, 255])
                    },
                );
            }
        }
        let grid = LumaGrid::from_rgb_image(&split);
        let (dark_luma, dark_detail) = grid.sample(
            1920.0,
            1080.0,
            RectF {
                x: 40.0,
                y: 40.0,
                width: 200.0,
                height: 200.0,
            },
        );
        let (bright_luma, _) = grid.sample(
            1920.0,
            1080.0,
            RectF {
                x: 1400.0,
                y: 40.0,
                width: 200.0,
                height: 200.0,
            },
        );
        assert!(dark_luma < 0.05);
        assert!(bright_luma > 0.95);
        assert!(dark_detail < 0.001);
        let (_, detail) = grid.sample(
            960.0,
            540.0,
            RectF {
                x: 0.,
                y: 0.,
                width: 960.,
                height: 540.,
            },
        );
        assert!((detail - 0.5).abs() < 0.001);
    }

    #[test]
    fn compose_glass_plate_blurs_and_scales_cleanly() {
        let mut split = RgbImage::new(960, 540);
        for y in 0..540 {
            for x in 0..960 {
                split.put_pixel(
                    x,
                    y,
                    if x < 480 {
                        Rgb([20, 40, 80])
                    } else {
                        Rgb([240, 200, 160])
                    },
                );
            }
        }
        let (blur_px, sat) = theme_glass_params(ThemeId::Aurora, 1.0);
        assert!((blur_px - 26.0).abs() < 0.1);
        assert!((sat - 1.18).abs() < 0.01);

        let glass = compose_glass_plate(&split, 1920.0, blur_px, sat);
        assert_eq!(glass.dimensions(), (640, 360));
        // Midtgrænsen skal være blødt overblændet mellem venstre og højre side
        let mid = glass.get_pixel(320, 180)[0];
        assert!(
            mid > 70 && mid < 190,
            "Forventede blød midt-overgang, fik {mid}"
        );
        // Langt til venstre skal stadig være mørk, langt til højre lys
        assert!(glass.get_pixel(20, 180)[0] < 40);
        assert!(glass.get_pixel(620, 180)[0] > 210);
    }
}
