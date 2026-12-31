use std::fs::OpenOptions;
use std::io::Cursor;
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

pub const DEFAULT_WIDTH: usize = 1860;
pub const DEFAULT_HEIGHT: usize = 2480;

pub const WHITE: u8 = 0xFF;
pub const LIGHT_BG: u8 = 0xF4;
/// Bead-blasted aluminium: the chrome of the Instrument look.
pub const PANEL: u8 = 0xE1;
pub const KEY_EDGE: u8 = 0x2E;
pub const RULE_GRAY: u8 = 0xD8;
pub const MID_GRAY: u8 = 0x99;
pub const DARK_GRAY: u8 = 0x55;
pub const BLACK: u8 = 0x00;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    pub fn clamp(&self, max_w: i32, max_h: i32) -> Self {
        let x1 = self.x.clamp(0, max_w);
        let y1 = self.y.clamp(0, max_h);
        let x2 = (self.x + self.w).clamp(x1, max_w);
        let y2 = (self.y + self.h).clamp(y1, max_h);
        Self {
            x: x1,
            y: y1,
            w: x2 - x1,
            h: y2 - y1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform {
    /// Ultra-fast ~30ms monochrome waveform for live Wacom pen strokes.
    A2,
    /// Fast crisp monochrome/UI update.
    Du,
    /// High-fidelity 16-level grayscale non-flashing update.
    Gl16,
    /// High-fidelity 16-level grayscale full-flash refresh (clears ghosting).
    Gc16Full,
}

const SPOT: i32 = 40;
const MOST_SPOTS: usize = 6;

/// The areas in which two pages of the same size differ, as a few boxes that do not overlap.
fn changed_spots(before: &Canvas, after: &Canvas) -> Vec<Rect> {
    let (w, h) = (after.width as i32, after.height as i32);
    let (cols, rows) = ((w + SPOT - 1) / SPOT, (h + SPOT - 1) / SPOT);
    let mut boxes: Vec<Rect> = Vec::new();
    for row in 0..rows {
        let mut differs = vec![false; cols as usize];
        for y in row * SPOT..((row + 1) * SPOT).min(h) {
            let line = y as usize * after.width;
            let (a, b) = (&before.pixels[line..line + after.width], &after.pixels[line..line + after.width]);
            if a == b {
                continue;
            }
            for (col, (a, b)) in a.chunks(SPOT as usize).zip(b.chunks(SPOT as usize)).enumerate() {
                differs[col] |= a != b;
            }
        }
        for col in (0..cols).filter(|&c| differs[c as usize]) {
            boxes.push(Rect::new(col * SPOT, row * SPOT, SPOT, SPOT));
        }
    }
    let around = |a: Rect, b: Rect| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect::new(x, y, (a.x + a.w).max(b.x + b.w) - x, (a.y + a.h).max(b.y + b.h) - y)
    };
    let touch = |a: Rect, b: Rect| a.x <= b.x + b.w && b.x <= a.x + a.w && a.y <= b.y + b.h && b.y <= a.y + a.h;
    // Neighbours become one box; a grown box can reach the next one.
    let mut spots: Vec<Rect> = Vec::new();
    for mut new in boxes {
        while let Some(i) = spots.iter().position(|&s| touch(s, new)) {
            new = around(spots.swap_remove(i), new);
        }
        spots.push(new);
    }
    // The panel takes only so many updates at a time: join those that waste the least.
    while spots.len() > MOST_SPOTS {
        let area = |r: Rect| r.w as i64 * r.h as i64;
        let (mut best, mut least) = ((0, 1), i64::MAX);
        for i in 0..spots.len() {
            for j in i + 1..spots.len() {
                let waste = area(around(spots[i], spots[j])) - area(spots[i]) - area(spots[j]);
                if waste < least {
                    (best, least) = ((i, j), waste);
                }
            }
        }
        let b = spots.swap_remove(best.1);
        let mut new = around(spots.swap_remove(best.0), b);
        while let Some(i) = spots.iter().position(|&s| touch(s, new)) {
            new = around(spots.swap_remove(i), new);
        }
        spots.push(new);
    }
    spots
}

/// For every pixel of a line scaled from `from` to `to`: the first source pixel and how much each
/// counts, in parts of 16384 (Catmull-Rom, widened when the picture gets smaller).
fn scale_weights(from: usize, to: usize) -> Vec<(usize, Vec<i32>)> {
    let ratio = from as f32 / to as f32;
    let wide = ratio.max(1.0);
    let curve = |t: f32| {
        let t = t.abs();
        if t < 1.0 {
            (1.5 * t - 2.5) * t * t + 1.0
        } else if t < 2.0 {
            ((-0.5 * t + 2.5) * t - 4.0) * t + 2.0
        } else {
            0.0
        }
    };
    (0..to)
        .map(|i| {
            let center = (i as f32 + 0.5) * ratio - 0.5;
            let first = ((center - 2.0 * wide).ceil().max(0.0) as usize).min(from - 1);
            let last = ((center + 2.0 * wide).floor().max(0.0) as usize).clamp(first, from - 1);
            let raw: Vec<f32> = (first..=last).map(|p| curve((p as f32 - center) / wide)).collect();
            let sum: f32 = raw.iter().sum();
            let mut weights: Vec<i32> = raw.iter().map(|v| (v / sum * 16_384.0).round() as i32).collect();
            let off = 16_384 - weights.iter().sum::<i32>();
            let biggest = (0..weights.len()).max_by_key(|&k| weights[k]).unwrap_or(0);
            weights[biggest] += off;
            (first, weights)
        })
        .collect()
}

/// 8-bit grayscale software canvas (0 = black, 255 = white).
#[derive(Clone)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![WHITE; width * height],
        }
    }

    pub fn clear(&mut self, color: u8) {
        self.pixels.fill(color);
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: u8) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            self.pixels[y as usize * self.width + x as usize] = color;
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, color: u8, alpha: u8) {
        if alpha == 0 {
            return;
        }
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let idx = y as usize * self.width + x as usize;
            if alpha == 255 {
                self.pixels[idx] = color;
            } else {
                let dst = self.pixels[idx] as u32;
                let src = color as u32;
                let a = alpha as u32;
                self.pixels[idx] = ((src * a + dst * (255 - a)) / 255) as u8;
            }
        }
    }

    pub fn fill_rect(&mut self, rect: Rect, color: u8) {
        let r = rect.clamp(self.width as i32, self.height as i32);
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        for y in r.y..(r.y + r.h) {
            let row = y as usize * self.width;
            self.pixels[row + r.x as usize..row + (r.x + r.w) as usize].fill(color);
        }
    }

    #[allow(dead_code)]
    pub fn stroke_rect(&mut self, rect: Rect, thickness: i32, color: u8) {
        let t = thickness.max(1);
        self.fill_rect(Rect::new(rect.x, rect.y, rect.w, t), color);
        self.fill_rect(Rect::new(rect.x, rect.y + rect.h - t, rect.w, t), color);
        self.fill_rect(Rect::new(rect.x, rect.y, t, rect.h), color);
        self.fill_rect(Rect::new(rect.x + rect.w - t, rect.y, t, rect.h), color);
    }

    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: i32, fill: u8, border: Option<(i32, u8)>) {
        let r = radius.min(rect.w / 2).min(rect.h / 2).max(0);
        let r_clamp = rect.clamp(self.width as i32, self.height as i32);
        if r_clamp.w <= 0 || r_clamp.h <= 0 {
            return;
        }
        let bw = border.map(|(t, _)| t).unwrap_or(0);
        let bc = border.map(|(_, c)| c).unwrap_or(fill);
        let r2 = r * r;
        let inner_r = (r - bw).max(0);
        let inner_r2 = inner_r * inner_r;

        for py in r_clamp.y..(r_clamp.y + r_clamp.h) {
            let ly = py - rect.y;
            let row_off = py as usize * self.width;
            // Fast path for the flat middle band (no corner math, uses memcpy/memset slice fill!)
            if ly >= r && ly < rect.h - r {
                let x_start = r_clamp.x as usize;
                let x_end = (r_clamp.x + r_clamp.w) as usize;
                self.pixels[row_off + x_start..row_off + x_end].fill(fill);
                if bw > 0 {
                    let lb_end = (rect.x + bw).clamp(r_clamp.x, r_clamp.x + r_clamp.w) as usize;
                    if lb_end > x_start {
                        self.pixels[row_off + x_start..row_off + lb_end].fill(bc);
                    }
                    let rb_start = (rect.x + rect.w - bw).clamp(r_clamp.x, r_clamp.x + r_clamp.w) as usize;
                    if x_end > rb_start {
                        self.pixels[row_off + rb_start..row_off + x_end].fill(bc);
                    }
                }
                continue;
            }

            let dy = if ly < r { r - ly } else { ly - (rect.h - r - 1) };
            let dy2 = dy * dy;
            for px in r_clamp.x..(r_clamp.x + r_clamp.w) {
                let lx = px - rect.x;
                let dx = if lx < r {
                    r - lx
                } else if lx >= rect.w - r {
                    lx - (rect.w - r - 1)
                } else {
                    0
                };
                let dist2 = dx * dx + dy2;
                if r > 0 && dist2 > r2 {
                    continue;
                }
                let is_border = if bw > 0 {
                    if dx > 0 || dy > 0 {
                        dist2 > inner_r2
                    } else {
                        lx < bw || lx >= rect.w - bw || ly < bw || ly >= rect.h - bw
                    }
                } else {
                    false
                };
                self.pixels[row_off + px as usize] = if is_border { bc } else { fill };
            }
        }
    }

    pub fn fill_circle(&mut self, cx: i32, cy: i32, radius: i32, color: u8) {
        let clip = Rect::new(0, 0, self.width as i32, self.height as i32);
        self.fill_circle_clipped(cx, cy, radius, color, clip);
    }

    pub fn fill_circle_clipped(&mut self, cx: i32, cy: i32, radius: i32, color: u8, clip: Rect) {
        let r = radius.max(1);
        let c = clip.clamp(self.width as i32, self.height as i32);
        if c.w <= 0 || c.h <= 0 {
            return;
        }
        let min_x = c.x;
        let max_x = c.x + c.w;
        let min_y = c.y;
        let max_y = c.y + c.h;
        if cx + r < min_x || cx - r >= max_x || cy + r < min_y || cy - r >= max_y {
            return;
        }
        let r2 = r * r;
        let y0 = (cy - r).max(min_y);
        let y1 = (cy + r).min(max_y - 1);
        for y in y0..=y1 {
            let dy = y - cy;
            let hw = ((r2 - dy * dy) as f32).sqrt() as i32;
            let x0 = (cx - hw).clamp(min_x, max_x) as usize;
            let x1 = (cx + hw + 1).clamp(min_x, max_x) as usize;
            if x1 > x0 {
                let row = y as usize * self.width;
                self.pixels[row + x0..row + x1].fill(color);
            }
        }
    }

    pub fn draw_thick_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thickness: i32, color: u8) {
        let clip = Rect::new(0, 0, self.width as i32, self.height as i32);
        self.draw_thick_line_clipped(x0, y0, x1, y1, thickness, color, clip);
    }

    pub fn draw_thick_line_clipped(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        thickness: i32,
        color: u8,
        clip: Rect,
    ) {
        let rad = (thickness / 2).max(1);
        let min_x = clip.x - rad;
        let max_x = clip.x + clip.w + rad;
        let min_y = clip.y - rad;
        let max_y = clip.y + clip.h + rad;
        if (x0 < min_x && x1 < min_x)
            || (x0 > max_x && x1 > max_x)
            || (y0 < min_y && y1 < min_y)
            || (y0 > max_y && y1 > max_y)
        {
            return;
        }
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        let dist = dx.max(dy);
        if dist == 0 {
            self.fill_circle_clipped(x0, y0, rad, color, clip);
            return;
        }
        let step_px = (rad / 2).max(1);
        let steps = (dist + step_px - 1) / step_px;
        let fdx = (x1 - x0) as f32 / steps as f32;
        let fdy = (y1 - y0) as f32 / steps as f32;
        for i in 0..=steps {
            let px = (x0 as f32 + fdx * i as f32).round() as i32;
            let py = (y0 as f32 + fdy * i as f32).round() as i32;
            self.fill_circle_clipped(px, py, rad, color, clip);
        }
    }

    /// Blits a grayscale image into `dest` using a zoom/pan viewport in world coordinates
    /// (where 1.0x zoom fits the image cleanly inside `dest`).
    pub fn blit_viewport_gray(&mut self, src: &Canvas, dest: Rect, zoom: f32, pan_x: f32, pan_y: f32) {
        self.fill_rect(dest, WHITE);
        if src.width == 0 || src.height == 0 || dest.w <= 0 || dest.h <= 0 {
            return;
        }
        let fit_scale = (dest.w as f32 / src.width as f32).min(dest.h as f32 / src.height as f32);
        let base_w = src.width as f32 * fit_scale;
        let base_h = src.height as f32 * fit_scale;
        let base_ox = (dest.w as f32 - base_w) * 0.5;
        let base_oy = (dest.h as f32 - base_h) * 0.5;
        let inv_zoom = 1.0 / zoom.max(0.25);
        let inv_fit = 1.0 / fit_scale;
        let sw = src.width as i32;
        let sh = src.height as i32;
        let r = dest.clamp(self.width as i32, self.height as i32);

        for py in r.y..(r.y + r.h) {
            let wy = pan_y + (py - dest.y) as f32 * inv_zoom;
            let sy = ((wy - base_oy) * inv_fit).floor() as i32;
            if sy < 0 || sy >= sh {
                continue;
            }
            let srow = sy as usize * src.width;
            let drow = py as usize * self.width;
            for px in r.x..(r.x + r.w) {
                let wx = pan_x + (px - dest.x) as f32 * inv_zoom;
                let sx = ((wx - base_ox) * inv_fit).floor() as i32;
                if sx >= 0 && sx < sw {
                    self.pixels[drow + px as usize] = src.pixels[srow + sx as usize];
                }
            }
        }
    }

    /// Aspect-fit blit of a grayscale image into `dest`, centered on white,
    /// with optional Floyd-Steinberg 16-level e-ink dithering.
    pub fn blit_fit_gray(&mut self, src: &Canvas, dest: Rect, dither: bool) {
        self.fill_rect(dest, WHITE);
        if src.width == 0 || src.height == 0 || dest.w <= 0 || dest.h <= 0 {
            return;
        }
        let scale = (dest.w as f32 / src.width as f32).min(dest.h as f32 / src.height as f32);
        let out_w = ((src.width as f32 * scale).round() as i32).clamp(1, dest.w) as usize;
        let out_h = ((src.height as f32 * scale).round() as i32).clamp(1, dest.h) as usize;
        let ox = dest.x + (dest.w - out_w as i32) / 2;
        let oy = dest.y + (dest.h - out_h as i32) / 2;

        let mut scaled = vec![0f32; out_w * out_h];
        for y in 0..out_h {
            let sy = ((y as f32 + 0.5) / scale).floor().clamp(0.0, (src.height - 1) as f32) as usize;
            let srow = sy * src.width;
            for x in 0..out_w {
                let sx = ((x as f32 + 0.5) / scale).floor().clamp(0.0, (src.width - 1) as f32) as usize;
                scaled[y * out_w + x] = src.pixels[srow + sx] as f32;
            }
        }

        if dither {
            for y in 0..out_h {
                for x in 0..out_w {
                    let i = y * out_w + x;
                    let old = scaled[i].clamp(0.0, 255.0);
                    let q = (old / 17.0).round().clamp(0.0, 15.0) * 17.0;
                    let err = old - q;
                    self.set_pixel(ox + x as i32, oy + y as i32, q as u8);
                    if x + 1 < out_w {
                        scaled[i + 1] += err * (7.0 / 16.0);
                    }
                    if y + 1 < out_h {
                        if x > 0 {
                            scaled[i + out_w - 1] += err * (3.0 / 16.0);
                        }
                        scaled[i + out_w] += err * (5.0 / 16.0);
                        if x + 1 < out_w {
                            scaled[i + out_w + 1] += err * (1.0 / 16.0);
                        }
                    }
                }
            }
        } else {
            for y in 0..out_h {
                for x in 0..out_w {
                    self.set_pixel(ox + x as i32, oy + y as i32, scaled[y * out_w + x] as u8);
                }
            }
        }
    }

    /// Blits a grayscale image scaled cleanly into `dest`, clipped to `clip`.
    /// Used for inline Paper attachments (images, PDFs, DOCX, XLSX) in world coordinates.
    /// The picture at another size: averaged when it gets smaller, smooth when it gets larger.
    pub fn resized(&self, w: usize, h: usize) -> Canvas {
        if (w, h) == (self.width, self.height) || self.width == 0 || self.height == 0 || w == 0 || h == 0 {
            return self.clone();
        }
        // Across first, into wider numbers so that nothing is rounded twice.
        let across = scale_weights(self.width, w);
        let mut middle = vec![0i16; w * self.height];
        for (row, out) in self.pixels.chunks_exact(self.width).zip(middle.chunks_exact_mut(w)) {
            for (v, (from, weights)) in out.iter_mut().zip(&across) {
                let sum: i32 = row[*from..].iter().zip(weights).map(|(&p, &k)| p as i32 * k).sum();
                *v = ((sum + (1 << 9)) >> 10) as i16;
            }
        }
        let mut out = Canvas::new(w, h);
        let mut sums = vec![0i32; w];
        for (line, (from, weights)) in out.pixels.chunks_exact_mut(w).zip(&scale_weights(self.height, h)) {
            sums.fill(1 << 17);
            for (i, &k) in weights.iter().enumerate() {
                for (sum, &v) in sums.iter_mut().zip(&middle[(from + i) * w..][..w]) {
                    *sum += v as i32 * k;
                }
            }
            for (v, sum) in line.iter_mut().zip(&sums) {
                *v = (sum >> 18).clamp(0, 255) as u8;
            }
        }
        out
    }

    /// The whole picture as large as it fits into `w` by `h`, on white.
    pub fn fitted(&self, w: usize, h: usize) -> Canvas {
        if self.width == 0 || self.height == 0 {
            return Canvas::new(w, h);
        }
        let scale = (w as f32 / self.width as f32).min(h as f32 / self.height as f32);
        let size = |v: usize, max: usize| ((v as f32 * scale).round() as usize).clamp(1, max);
        let small = self.resized(size(self.width, w), size(self.height, h));
        if (small.width, small.height) == (w, h) {
            return small;
        }
        let mut out = Canvas::new(w, h);
        out.put(&small, ((w - small.width) / 2) as i32, ((h - small.height) / 2) as i32);
        out
    }

    /// The picture in the sixteen grays the screen can show, with the difference spread around.
    pub fn sixteen_grays(&self) -> Canvas {
        let mut out = self.clone();
        let (mut here, mut below) = (vec![0i32; self.width + 2], vec![0i32; self.width + 2]);
        for row in out.pixels.chunks_exact_mut(self.width.max(1)) {
            for (x, v) in row.iter_mut().enumerate() {
                let want = *v as i32 * 16 + here[x + 1];
                let shown = ((want + 136) / 272).clamp(0, 15) * 17;
                let miss = want - shown * 16;
                *v = shown as u8;
                here[x + 2] += miss * 7 / 16;
                below[x] += miss * 3 / 16;
                below[x + 1] += miss * 5 / 16;
                below[x + 2] += miss / 16;
            }
            std::mem::swap(&mut here, &mut below);
            below.fill(0);
        }
        out
    }

    /// Copies a picture onto this one, cut at the edges.
    pub fn put(&mut self, src: &Canvas, x: i32, y: i32) {
        let area = Rect::new(x, y, src.width as i32, src.height as i32).clamp(self.width as i32, self.height as i32);
        for row in area.y..area.y + area.h {
            let from = (row - y) as usize * src.width + (area.x - x) as usize;
            let to = row as usize * self.width + area.x as usize;
            self.pixels[to..to + area.w as usize].copy_from_slice(&src.pixels[from..from + area.w as usize]);
        }
    }

    /// Fills a closed shape. An area the line runs around twice is inside too: people circle a spot
    /// more than once.
    pub fn fill_poly(&mut self, points: &[(i32, i32)], color: u8) {
        let (Some(top), Some(bottom)) = (points.iter().map(|p| p.1).min(), points.iter().map(|p| p.1).max()) else { return };
        let mut cuts: Vec<(i32, i32)> = Vec::new();
        for y in top.max(0)..=bottom.min(self.height as i32 - 1) {
            cuts.clear();
            for (i, &(x0, y0)) in points.iter().enumerate() {
                let (x1, y1) = points[(i + 1) % points.len()];
                if (y0 <= y) != (y1 <= y) {
                    let x = x0 + ((y - y0) as i64 * (x1 - x0) as i64 / (y1 - y0) as i64) as i32;
                    cuts.push((x, if y1 > y0 { 1 } else { -1 }));
                }
            }
            cuts.sort_unstable();
            let mut around = 0;
            for pair in cuts.windows(2) {
                around += pair[0].1;
                if around != 0 {
                    self.fill_rect(Rect::new(pair[0].0, y, pair[1].0 - pair[0].0 + 1, 1), color);
                }
            }
        }
    }

    pub fn blit_scaled_clipped_gray(&mut self, src: &Canvas, dest: Rect, clip: Rect) {
        if src.width == 0 || src.height == 0 || dest.w <= 0 || dest.h <= 0 {
            return;
        }
        let max_x = (dest.x + dest.w).min(clip.x + clip.w).min(self.width as i32);
        let max_y = (dest.y + dest.h).min(clip.y + clip.h).min(self.height as i32);
        let min_x = dest.x.max(clip.x).max(0);
        let min_y = dest.y.max(clip.y).max(0);
        if min_x >= max_x || min_y >= max_y {
            return;
        }
        let scale_x = src.width as f32 / dest.w as f32;
        let scale_y = src.height as f32 / dest.h as f32;
        let sw = src.width;
        let sh = src.height;
        let downsample = scale_x > 1.35 || scale_y > 1.35;
        for py in min_y..max_y {
            let fy = ((py - dest.y) as f32 + 0.5) * scale_y;
            let sy = (fy.floor() as usize).min(sh - 1);
            let sy1 = (sy + 1).min(sh - 1);
            let srow0 = sy * sw;
            let srow1 = sy1 * sw;
            let drow = py as usize * self.width;
            if downsample {
                for px in min_x..max_x {
                    let fx = ((px - dest.x) as f32 + 0.5) * scale_x;
                    let sx = (fx.floor() as usize).min(sw - 1);
                    let sx1 = (sx + 1).min(sw - 1);
                    // Crisp 2x2 min-biased average keeps thin PDF/chart lines dark and legible on e-ink
                    let p00 = src.pixels[srow0 + sx] as u32;
                    let p10 = src.pixels[srow0 + sx1] as u32;
                    let p01 = src.pixels[srow1 + sx] as u32;
                    let p11 = src.pixels[srow1 + sx1] as u32;
                    let avg = (p00 + p10 + p01 + p11) / 4;
                    let dark = p00.min(p10).min(p01).min(p11);
                    self.pixels[drow + px as usize] = ((avg * 2 + dark) / 3) as u8;
                }
            } else {
                for px in min_x..max_x {
                    let fx = ((px - dest.x) as f32 + 0.5) * scale_x;
                    let sx = (fx.floor() as usize).min(sw - 1);
                    self.pixels[drow + px as usize] = src.pixels[srow0 + sx];
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn crop(&self, rect: Rect) -> Canvas {
        let r = rect.clamp(self.width as i32, self.height as i32);
        let mut out = Canvas::new(r.w.max(1) as usize, r.h.max(1) as usize);
        if r.w <= 0 || r.h <= 0 {
            return out;
        }
        for y in 0..(r.h as usize) {
            let src_row = (r.y as usize + y) * self.width + r.x as usize;
            let dst_row = y * out.width;
            out.pixels[dst_row..dst_row + out.width]
                .copy_from_slice(&self.pixels[src_row..src_row + out.width]);
        }
        out
    }

    pub fn rotate_90_cw(&self) -> Canvas {
        let new_w = self.height;
        let new_h = self.width;
        let mut out = Canvas::new(new_w, new_h);
        for y in 0..self.height {
            let src_row = y * self.width;
            let dst_x = self.height - 1 - y;
            for x in 0..self.width {
                out.pixels[x * new_w + dst_x] = self.pixels[src_row + x];
            }
        }
        out
    }

    pub fn rotate_90_ccw(&self) -> Canvas {
        let new_w = self.height;
        let new_h = self.width;
        let mut out = Canvas::new(new_w, new_h);
        for y in 0..self.height {
            let src_row = y * self.width;
            for x in 0..self.width {
                let dst_y = self.width - 1 - x;
                out.pixels[dst_y * new_w + y] = self.pixels[src_row + x];
            }
        }
        out
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, String> {
        self.encode(png::ColorType::Grayscale, &self.pixels)
    }

    /// A mask for the picture service: see-through where this picture is white.
    pub fn encode_mask(&self) -> Result<Vec<u8>, String> {
        let pixels: Vec<u8> = self.pixels.iter().flat_map(|&v| [0, 255 - v]).collect();
        self.encode(png::ColorType::GrayscaleAlpha, &pixels)
    }

    fn encode(&self, color: png::ColorType, pixels: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
            enc.set_color(color);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            // The fast encoder only folds runs of zeros, which is what this filter turns blank paper
            // into. Unfiltered, a page came out at 2 MB and more, too large for an agent to take.
            enc.set_filter(png::FilterType::Paeth);
            let mut writer = enc.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(pixels).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        let bytes = self.encode_png()?;
        std::fs::write(path, bytes).map_err(|e| e.to_string())
    }

    pub fn decode_image(bytes: &[u8]) -> Result<Canvas, String> {
        if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
            let mut dec = png::Decoder::new(Cursor::new(bytes));
            dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
            let mut reader = dec.read_info().map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; reader.output_buffer_size()];
            let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
            let w = info.width as usize;
            let h = info.height as usize;
            let raw = &buf[..info.buffer_size()];
            let mut gray = vec![WHITE; w * h];
            match info.color_type {
                png::ColorType::Grayscale => gray.copy_from_slice(&raw[..w * h]),
                png::ColorType::GrayscaleAlpha => {
                    for i in 0..(w * h) {
                        let g = raw[i * 2] as u32;
                        let a = raw[i * 2 + 1] as u32;
                        gray[i] = ((g * a + 255 * (255 - a)) / 255) as u8;
                    }
                }
                png::ColorType::Rgb => {
                    for i in 0..(w * h) {
                        let r = raw[i * 3] as u32;
                        let g = raw[i * 3 + 1] as u32;
                        let b = raw[i * 3 + 2] as u32;
                        gray[i] = ((r * 77 + g * 150 + b * 29) >> 8) as u8;
                    }
                }
                png::ColorType::Rgba => {
                    for i in 0..(w * h) {
                        let r = raw[i * 4] as u32;
                        let g = raw[i * 4 + 1] as u32;
                        let b = raw[i * 4 + 2] as u32;
                        let a = raw[i * 4 + 3] as u32;
                        let luma = (r * 77 + g * 150 + b * 29) >> 8;
                        gray[i] = ((luma * a + 255 * (255 - a)) / 255) as u8;
                    }
                }
                _ => return Err("Unsupported PNG color format".to_string()),
            }
            return Ok(Canvas { width: w, height: h, pixels: gray });
        }

        if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
            let mut dec = jpeg_decoder::Decoder::new(Cursor::new(bytes));
            let raw = dec.decode().map_err(|e| e.to_string())?;
            let info = dec.info().ok_or_else(|| "missing JPEG metadata".to_string())?;
            let w = info.width as usize;
            let h = info.height as usize;
            let mut gray = vec![WHITE; w * h];
            match info.pixel_format {
                jpeg_decoder::PixelFormat::L8 => gray.copy_from_slice(&raw[..w * h]),
                jpeg_decoder::PixelFormat::RGB24 => {
                    for i in 0..(w * h) {
                        let r = raw[i * 3] as u32;
                        let g = raw[i * 3 + 1] as u32;
                        let b = raw[i * 3 + 2] as u32;
                        gray[i] = ((r * 77 + g * 150 + b * 29) >> 8) as u8;
                    }
                }
                _ => return Err("Unsupported JPEG pixel format".to_string()),
            }
            return Ok(Canvas { width: w, height: h, pixels: gray });
        }

        Err("Unsupported image format (expected PNG or JPEG)".to_string())
    }
}

// ---- Linux /dev/fb0 + Kindle Scribe MediaTek HWTCON EPDC backend ----------

#[repr(C)]
#[derive(Default)]
struct FbBitfield {
    offset: u32,
    length: u32,
    msb_right: u32,
}

#[repr(C)]
#[derive(Default)]
struct FbVarScreeninfo {
    xres: u32,
    yres: u32,
    xres_virtual: u32,
    yres_virtual: u32,
    xoffset: u32,
    yoffset: u32,
    bits_per_pixel: u32,
    grayscale: u32,
    red: FbBitfield,
    green: FbBitfield,
    blue: FbBitfield,
    transp: FbBitfield,
    nonstd: u32,
    activate: u32,
    height: u32,
    width: u32,
    accel_flags: u32,
    pixclock: u32,
    left_margin: u32,
    right_margin: u32,
    upper_margin: u32,
    lower_margin: u32,
    hsync_len: u32,
    vsync_len: u32,
    sync: u32,
    vmode: u32,
    rotate: u32,
    colorspace: u32,
    reserved: [u32; 4],
}

#[repr(C)]
struct FbFixScreeninfo {
    id: [u8; 16],
    smem_start: libc::c_ulong,
    smem_len: u32,
    type_: u32,
    type_aux: u32,
    visual: u32,
    xpanstep: u16,
    ypanstep: u16,
    ywrapstep: u16,
    line_length: u32,
    mmio_start: libc::c_ulong,
    mmio_len: u32,
    accel: u32,
    capabilities: u16,
    reserved: [u16; 2],
}

impl Default for FbFixScreeninfo {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Default)]
struct MxcfbRect {
    top: u32,
    left: u32,
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Default)]
struct MxcfbAltBufferData {
    phys_addr: u32,
    width: u32,
    height: u32,
    alt_update_region: MxcfbRect,
}

#[repr(C)]
#[derive(Default)]
struct MxcfbSwipeData {
    direction: u32,
    steps: u32,
}

/// Bit-exact `struct mxcfb_update_data_mtk` from NiLuJe/FBInk `eink/mtk-kindle.h` (96 bytes).
#[repr(C)]
#[derive(Default)]
struct MxcfbUpdateDataMtk {
    update_region: MxcfbRect,
    waveform_mode: u32,
    update_mode: u32,
    update_marker: u32,
    temp: i32,
    flags: u32,
    dither_mode: i32,
    quant_bit: i32,
    alt_buffer_data: MxcfbAltBufferData,
    swipe_data: MxcfbSwipeData,
    hist_bw_waveform_mode: u32,
    hist_gray_waveform_mode: u32,
    ts_pxp: u32,
    ts_epdc: u32,
}

const FBIOGET_VSCREENINFO: libc::c_ulong = 0x4600;
const FBIOGET_FSCREENINFO: libc::c_ulong = 0x4602;
// _IOW('F', 0x2E, struct mxcfb_update_data_mtk [96 bytes]) = 1080051246 = 0x4060462E
const MXCFB_SEND_UPDATE_MTK: libc::c_ulong = 0x4060_462E;
// _IOWR('F', 0x2F, struct mxcfb_update_marker_data [8 bytes]) = 3221767727 = 0xC008462F
const MXCFB_WAIT_FOR_UPDATE_COMPLETE: libc::c_ulong = 0xC008_462F;
const EPDC_FLAG_FORCE_MONOCHROME: u32 = 2;
const TEMP_USE_AMBIENT: i32 = 0x1000;

#[repr(C)]
struct MxcfbUpdateMarkerData {
    update_marker: u32,
    collision_test: u32,
}

static UPDATE_MARKER: AtomicU32 = AtomicU32::new(1);

pub struct Display {
    pub canvas: Canvas,
    fb_file: Option<std::fs::File>,
    fb_ptr: *mut u8,
    fb_len: usize,
    fb_stride: usize,
    fb_bpp: u32,
    fb_inverted: bool,
    ioctl_failed: bool,
    last_marker: u32,
    /// What the screen shows by now, from the parts that were flushed and how.
    pub panel: Canvas,
}

unsafe impl Send for Display {}

impl Display {
    pub fn open_hardware() -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/fb0")
            .map_err(|e| format!("open /dev/fb0: {e}"))?;
        let fd = file.as_raw_fd();
        let mut var = FbVarScreeninfo::default();
        let mut fix = FbFixScreeninfo::default();
        unsafe {
            if libc::ioctl(fd, FBIOGET_VSCREENINFO as _, &mut var) < 0 {
                return Err("FBIOGET_VSCREENINFO failed".to_string());
            }
            if libc::ioctl(fd, FBIOGET_FSCREENINFO as _, &mut fix) < 0 {
                return Err("FBIOGET_FSCREENINFO failed".to_string());
            }
        }
        let width = (var.xres as usize).max(1);
        let height = (var.yres as usize).max(1);
        let stride = (fix.line_length as usize).max(width * (var.bits_per_pixel as usize / 8).max(1));
        let fb_len = (fix.smem_len as usize).max(stride * height);
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                fb_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err("mmap /dev/fb0 failed".to_string());
        }
        // Kindle Y8 framebuffers sometimes use GRAYSCALE_8BIT_INVERTED (2)
        let fb_inverted = var.grayscale == 2 || var.grayscale == 4;
        eprintln!(
            "hermes-shell: /dev/fb0 {}x{} bpp={} stride={} gray={} inverted={}",
            width, height, var.bits_per_pixel, stride, var.grayscale, fb_inverted
        );
        Ok(Self {
            canvas: Canvas::new(width, height),
            fb_file: Some(file),
            fb_ptr: ptr as *mut u8,
            fb_len,
            fb_stride: stride,
            fb_bpp: var.bits_per_pixel,
            fb_inverted,
            ioctl_failed: false,
            last_marker: 0,
            panel: Canvas::new(width, height),
        })
    }

    pub fn open_headless(width: usize, height: usize) -> Self {
        Self {
            canvas: Canvas::new(width, height),
            fb_file: None,
            fb_ptr: std::ptr::null_mut(),
            fb_len: 0,
            fb_stride: 0,
            fb_bpp: 8,
            fb_inverted: false,
            ioctl_failed: true,
            last_marker: 0,
            panel: Canvas::new(width, height),
        }
    }

    /// Waits for the previous EPDC update marker to finish before issuing a different waveform
    /// (prevents lab126 MTK `hwtcon_v2` from dropping/under-driving mixed DU -> GL16 transitions).
    pub fn wait_for_last_update(&self) {
        if self.ioctl_failed || self.last_marker == 0 {
            return;
        }
        let Some(ref file) = self.fb_file else {
            return;
        };
        let mut md = MxcfbUpdateMarkerData {
            update_marker: self.last_marker,
            collision_test: 0,
        };
        unsafe {
            let _ = libc::ioctl(file.as_raw_fd(), MXCFB_WAIT_FOR_UPDATE_COMPLETE as _, &mut md);
        }
    }

    pub fn width(&self) -> i32 {
        self.canvas.width as i32
    }

    pub fn height(&self) -> i32 {
        self.canvas.height as i32
    }

    pub fn flush(&mut self, region: Rect, waveform: Waveform) {
        let r = region.clamp(self.width(), self.height());
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        for y in r.y..r.y + r.h {
            let row = y as usize * self.canvas.width + r.x as usize;
            let to = &mut self.panel.pixels[row..row + r.w as usize];
            to.copy_from_slice(&self.canvas.pixels[row..row + r.w as usize]);
            if matches!(waveform, Waveform::A2 | Waveform::Du) {
                to.iter_mut().for_each(|v| *v = if *v < 128 { BLACK } else { WHITE });
            }
        }
        let Some(ref file) = self.fb_file else {
            return;
        };
        if self.fb_ptr.is_null() {
            return;
        }

        // Copy dirty rectangle from our 8-bit grayscale canvas into /dev/fb0 mmap.
        let dst_slice = unsafe { std::slice::from_raw_parts_mut(self.fb_ptr, self.fb_len) };
        let bpp_bytes = (self.fb_bpp as usize / 8).max(1);
        for y in (r.y as usize)..((r.y + r.h) as usize) {
            let src_row = y * self.canvas.width;
            let dst_row = y * self.fb_stride;
            match bpp_bytes {
                1 => {
                    if !self.fb_inverted {
                        dst_slice[dst_row + r.x as usize..dst_row + (r.x + r.w) as usize]
                            .copy_from_slice(&self.canvas.pixels[src_row + r.x as usize..src_row + (r.x + r.w) as usize]);
                    } else {
                        for x in (r.x as usize)..((r.x + r.w) as usize) {
                            dst_slice[dst_row + x] = 255 - self.canvas.pixels[src_row + x];
                        }
                    }
                }
                2 => {
                    for x in (r.x as usize)..((r.x + r.w) as usize) {
                        let g = self.canvas.pixels[src_row + x] as u16;
                        let rgb565 = ((g & 0xF8) << 8) | ((g & 0xFC) << 3) | (g >> 3);
                        let off = dst_row + x * 2;
                        dst_slice[off] = (rgb565 & 0xFF) as u8;
                        dst_slice[off + 1] = (rgb565 >> 8) as u8;
                    }
                }
                4 => {
                    for x in (r.x as usize)..((r.x + r.w) as usize) {
                        let g = self.canvas.pixels[src_row + x];
                        let off = dst_row + x * 4;
                        dst_slice[off] = g;
                        dst_slice[off + 1] = g;
                        dst_slice[off + 2] = g;
                        dst_slice[off + 3] = 0xFF;
                    }
                }
                _ => {}
            }
        }

        if !self.ioctl_failed {
            let (wf_mode, upd_mode, flags) = match waveform {
                Waveform::A2 => (6u32, 0u32, 0u32),
                Waveform::Du => (1u32, 0u32, EPDC_FLAG_FORCE_MONOCHROME),
                Waveform::Gl16 => (3u32, 0u32, 0u32),
                Waveform::Gc16Full => (2u32, 1u32, 0u32),
            };
            let marker = UPDATE_MARKER.fetch_add(1, Ordering::Relaxed);
            let mut upd = MxcfbUpdateDataMtk {
                update_region: MxcfbRect {
                    top: r.y as u32,
                    left: r.x as u32,
                    width: r.w as u32,
                    height: r.h as u32,
                },
                waveform_mode: wf_mode,
                update_mode: upd_mode,
                update_marker: marker,
                temp: TEMP_USE_AMBIENT,
                flags,
                hist_bw_waveform_mode: 1,   // MTK_WAVEFORM_MODE_DU
                hist_gray_waveform_mode: 2, // MTK_WAVEFORM_MODE_GC16
                ..Default::default()
            };
            let mut rc = -1;
            for _ in 0..3 {
                rc = unsafe { libc::ioctl(file.as_raw_fd(), MXCFB_SEND_UPDATE_MTK as _, &mut upd) };
                if rc == 0 {
                    self.last_marker = marker;
                    return;
                }
                let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                if errno == libc::EINTR || errno == libc::EAGAIN || errno == libc::EBUSY {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                    continue;
                }
                if errno == libc::ENOTTY || errno == libc::EINVAL {
                    self.ioctl_failed = true;
                }
                break;
            }
            eprintln!("hermes-shell: MXCFB_SEND_UPDATE_MTK failed ({rc}), falling back to fbink");
        }

        // Safe fallback: invoke KOReader's bundled fbink binary for refresh.
        let fbink = if Path::new("/var/tmp/fbink").exists() {
            "/var/tmp/fbink"
        } else {
            "/mnt/us/koreader/fbink"
        };
        let wf_arg = match waveform {
            Waveform::A2 => "A2",
            Waveform::Du => "DU",
            Waveform::Gl16 => "GL16",
            Waveform::Gc16Full => "GC16",
        };
        let mut cmd = Command::new(fbink);
        cmd.args([
            "-q",
            "-s",
            &format!("top={},left={},width={},height={}", r.y, r.x, r.w, r.h),
            "-W",
            wf_arg,
        ]);
        if matches!(waveform, Waveform::Gc16Full) {
            cmd.arg("-f");
        }
        let _ = cmd.status();
    }

    pub fn flush_full(&mut self, waveform: Waveform) {
        let r = Rect::new(0, 0, self.width(), self.height());
        self.flush(r, waveform);
    }

    /// Sends only the spots that look different from what the panel shows, with all their grays.
    pub fn flush_changes(&mut self) {
        for r in changed_spots(&self.panel, &self.canvas) {
            self.flush(r, Waveform::Gl16);
        }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        if !self.fb_ptr.is_null() && self.fb_len > 0 {
            unsafe {
                libc::munmap(self.fb_ptr as *mut libc::c_void, self.fb_len);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_spots_are_sent_and_grays_stay_gray() {
        let mut d = Display::open_headless(400, 600);
        d.canvas.clear(RULE_GRAY);
        d.flush_full(Waveform::Gl16);
        assert!(changed_spots(&d.panel, &d.canvas).is_empty());
        for (x, y) in [(10, 10), (300, 20), (15, 500)] {
            d.canvas.fill_rect(Rect::new(x, y, 50, 50), MID_GRAY);
        }
        let spots = changed_spots(&d.panel, &d.canvas);
        assert_eq!(spots.len(), 3, "{spots:?}");
        d.flush_changes();
        assert!(d.panel.pixels == d.canvas.pixels);
        // A black and white update takes the grays away; the next one has to bring them back.
        d.flush_full(Waveform::Du);
        assert!(d.panel.pixels != d.canvas.pixels);
        d.flush_changes();
        assert!(d.panel.pixels == d.canvas.pixels);
        // Many small changes still become few boxes, and none is left out.
        for i in 0..12 {
            d.canvas.fill_rect(Rect::new((i % 3) * 130 + 5, (i / 3) * 140 + 5, 20, 20), BLACK);
        }
        let spots = changed_spots(&d.panel, &d.canvas);
        assert!(spots.len() <= MOST_SPOTS, "{spots:?}");
        d.flush_changes();
        assert!(d.panel.pixels == d.canvas.pixels);
    }

    #[test]
    fn scaling_keeps_flat_areas_brightness_and_place() {
        let mut c = Canvas::new(300, 200);
        c.fill_rect(Rect::new(100, 50, 100, 100), 40);
        for (w, h) in [(90, 60), (900, 600), (300, 60), (123, 457)] {
            let r = c.resized(w, h);
            assert_eq!((r.width, r.height), (w, h));
            assert_eq!(r.pixels[w * (h / 2) + w / 2], 40, "middle at {w}x{h}");
            assert_eq!(r.pixels[0], WHITE);
            let mean = |c: &Canvas| c.pixels.iter().map(|&v| v as f64).sum::<f64>() / c.pixels.len() as f64;
            assert!((mean(&r) - mean(&c)).abs() < 1.0, "{} against {}", mean(&r), mean(&c));
        }
        let tall = c.fitted(300, 600);
        assert_eq!(tall.pixels[300 * 10 + 150], WHITE);
        assert_eq!(tall.pixels[300 * 300 + 150], 40);
    }

    #[test]
    fn sixteen_grays_look_as_bright_as_before() {
        for v in [0u8, 3, 70, 128, 200, 251, 255] {
            let mut c = Canvas::new(160, 120);
            c.clear(v);
            let g = c.sixteen_grays();
            assert!(g.pixels.iter().all(|p| p % 17 == 0));
            let mean = g.pixels.iter().map(|&p| p as f64).sum::<f64>() / g.pixels.len() as f64;
            assert!((mean - v as f64).abs() < 1.0, "{v} became {mean}");
        }
    }

    #[test]
    fn a_shape_is_filled_inside_only_and_a_mask_is_see_through_there() {
        let mut c = Canvas::new(100, 80);
        c.clear(BLACK);
        c.fill_poly(&[(50, 10), (90, 40), (50, 70), (10, 40)], WHITE);
        assert_eq!((c.pixels[40 * 100 + 50], c.pixels[40 * 100 + 11], c.pixels[12 * 100 + 20]), (WHITE, WHITE, BLACK));
        c.fill_poly(&[(-500, -500), (700, -500), (700, -400)], 9);
        assert!(!c.pixels.contains(&9));
        let png = c.encode_mask().unwrap();
        let mut dec = png::Decoder::new(Cursor::new(&png[..])).read_info().unwrap();
        let mut buf = vec![0; dec.output_buffer_size()];
        let info = dec.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::GrayscaleAlpha);
        assert_eq!((buf[(40 * 100 + 50) * 2 + 1], buf[1]), (0, 255));
    }
}
