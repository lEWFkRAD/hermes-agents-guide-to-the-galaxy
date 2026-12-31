//! The drawing tools of the Art screen: pencil, ink pen, brush, marker, soft shade, eraser.
//!
//! A `Sheet` holds the ink of one drawing, 0 (paper) to 255 (black) per pixel, and the marks it was
//! drawn with. A `Pen` lays the stroke being drawn over it, so a marker does not get darker where
//! one stroke crosses itself. While the pen moves the screen can only show black and white, so a
//! live stroke is drawn as a fine dot pattern and turns into true grays once the pen rests.
use crate::fb::{Canvas, Rect, BLACK, WHITE};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Pencil,
    Ink,
    Brush,
    Marker,
    Shade,
    Eraser,
    /// Not a tool to pick: takes everything off the sheet, so that a new page can be undone.
    Wipe,
}

pub const TOOLS: [Tool; 6] = [Tool::Pencil, Tool::Ink, Tool::Brush, Tool::Marker, Tool::Shade, Tool::Eraser];

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Pencil => "Pencil",
            Tool::Ink => "Ink",
            Tool::Brush => "Brush",
            Tool::Marker => "Marker",
            Tool::Shade => "Shade",
            Tool::Eraser => "Eraser",
            Tool::Wipe => "",
        }
    }

    /// Width in pixels at the three sizes. 300 pixels are an inch.
    fn width(self, size: u8) -> f32 {
        let widths: [f32; 3] = match self {
            Tool::Pencil => [8.0, 14.0, 26.0],
            Tool::Ink => [5.0, 9.0, 16.0],
            Tool::Brush => [20.0, 38.0, 70.0],
            Tool::Marker => [24.0, 44.0, 80.0],
            Tool::Shade => [64.0, 120.0, 210.0],
            Tool::Eraser => [30.0, 64.0, 130.0],
            Tool::Wipe => [0.0; 3],
        };
        widths[(size as usize).min(2)]
    }

    fn radius(self, size: u8, press: f32) -> f32 {
        let half = self.width(size) * 0.5;
        let r = match self {
            Tool::Pencil => half * (0.75 + 0.5 * press),
            Tool::Ink => half * (0.45 + 0.75 * press),
            Tool::Brush => half * (0.12 + 1.1 * press.powf(1.3)),
            Tool::Marker => half,
            Tool::Shade => half * (0.8 + 0.3 * press),
            Tool::Eraser => half * (0.7 + 0.6 * press),
            Tool::Wipe => 0.0,
        };
        r.max(1.0)
    }

    /// How dark the finished stroke may get.
    fn strength(self) -> f32 {
        if self == Tool::Marker {
            0.42
        } else {
            1.0
        }
    }

    /// Distance between two dabs along the stroke.
    fn step(self, size: u8) -> f32 {
        match self {
            Tool::Shade => (self.width(size) / 16.0).max(1.5),
            Tool::Eraser => (self.width(size) / 12.0).max(1.5),
            Tool::Marker => 2.5,
            _ => 1.5,
        }
    }
}

/// One stroke: tool, size and the points as x, y, pressure (0 to 1000), one after another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    #[serde(rename = "t")]
    pub tool: Tool,
    #[serde(rename = "s")]
    pub size: u8,
    #[serde(rename = "p")]
    pub points: Vec<i32>,
}

impl Mark {
    pub fn from_points(tool: Tool, size: u8, points: &[(i32, i32, i32)]) -> Self {
        Self { tool, size, points: points.iter().flat_map(|&(x, y, p)| [x, y, p]).collect() }
    }
}

struct Patch {
    rect: Rect,
    ink: Vec<u8>,
}

/// Patches of earlier ink kept for undo. Older marks are undone by drawing the rest again.
const PATCH_BYTES: usize = 24 << 20;

#[derive(Default)]
pub struct Sheet {
    w: i32,
    h: i32,
    /// Empty until something is drawn.
    ink: Vec<u8>,
    pub marks: Vec<Mark>,
    before: Vec<Option<Patch>>,
    undone: Vec<Mark>,
}

pub fn join(a: Option<Rect>, b: Rect) -> Rect {
    let Some(a) = a else { return b };
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(x, y, (a.x + a.w).max(b.x + b.w) - x, (a.y + a.h).max(b.y + b.h) - y)
}

pub fn overlap(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect::new(x, y, ((a.x + a.w).min(b.x + b.w) - x).max(0), ((a.y + a.h).min(b.y + b.h) - y).max(0))
}

impl Sheet {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h, ..Default::default() }
    }

    pub fn whole(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    pub fn ink(&self, x: i32, y: i32) -> u8 {
        if self.ink.is_empty() || !self.whole().contains(x, y) {
            return 0;
        }
        self.ink[(y * self.w + x) as usize]
    }

    /// The area with visible ink, or nothing on an empty sheet.
    pub fn bounds(&self) -> Option<Rect> {
        self.inked(12)
    }

    /// The area with ink darker than `over`.
    fn inked(&self, over: u8) -> Option<Rect> {
        if self.ink.is_empty() {
            return None;
        }
        let mut found: Option<Rect> = None;
        for (y, row) in self.ink.chunks_exact(self.w as usize).enumerate() {
            let Some(first) = row.iter().position(|&v| v > over) else { continue };
            let last = row.iter().rposition(|&v| v > over).unwrap_or(first);
            found = Some(join(found, Rect::new(first as i32, y as i32, (last - first) as i32 + 1, 1)));
        }
        found
    }

    pub fn is_blank(&self) -> bool {
        !self.ink.iter().any(|&v| v > 12)
    }

    fn keep_patch(&mut self, rect: Rect) {
        let mut ink = Vec::with_capacity((rect.w * rect.h) as usize);
        for y in rect.y..rect.y + rect.h {
            let row = (y * self.w + rect.x) as usize;
            ink.extend_from_slice(&self.ink[row..row + rect.w as usize]);
        }
        self.before.push(Some(Patch { rect, ink }));
        let mut held = 0;
        for patch in self.before.iter_mut().rev() {
            held += patch.as_ref().map_or(0, |p| p.ink.len());
            if held > PATCH_BYTES {
                *patch = None;
            }
        }
    }

    /// Takes the last mark back. Returns the area that changed.
    pub fn undo(&mut self) -> Option<Rect> {
        let mark = self.marks.pop()?;
        self.undone.push(mark);
        match self.before.pop().flatten() {
            Some(Patch { rect, ink }) => {
                for (i, row) in ink.chunks_exact(rect.w.max(1) as usize).enumerate() {
                    let at = ((rect.y + i as i32) * self.w + rect.x) as usize;
                    self.ink[at..at + row.len()].copy_from_slice(row);
                }
                Some(rect)
            }
            None => {
                let marks = std::mem::take(&mut self.marks);
                let undone = std::mem::take(&mut self.undone);
                self.redraw(marks);
                self.undone = undone;
                Some(self.whole())
            }
        }
    }

    #[cfg(test)]
    fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn redo(&mut self, pen: &mut Pen) -> Option<Rect> {
        let mark = self.undone.pop()?;
        let undone = std::mem::take(&mut self.undone);
        let rect = pen.draw(self, &mark);
        self.undone = undone;
        rect
    }

    /// Draws the marks on an empty sheet.
    pub fn redraw(&mut self, marks: Vec<Mark>) {
        *self = Sheet::new(self.w, self.h);
        let mut pen = Pen::new(self.w, self.h);
        for mark in &marks {
            pen.draw(self, mark);
        }
    }

    /// A finished sheet from its picture, without drawing every mark again.
    pub fn restore(&mut self, picture: &Canvas, marks: Vec<Mark>) -> bool {
        if picture.width as i32 != self.w || picture.height as i32 != self.h {
            return false;
        }
        *self = Sheet::new(self.w, self.h);
        self.ink = picture.pixels.iter().map(|v| 255 - v).collect();
        self.before = marks.iter().map(|_| None).collect();
        self.marks = marks;
        true
    }

    /// The drawing on white paper, or on `base`.
    pub fn picture(&self, base: Option<&Canvas>) -> Canvas {
        let mut out = match base {
            Some(b) => b.clone(),
            None => Canvas::new(self.w as usize, self.h as usize),
        };
        for (v, &ink) in out.pixels.iter_mut().zip(&self.ink) {
            *v = under(*v, ink);
        }
        out
    }

    /// Paints `area` of the sheet with its top left corner at `left`, `top` of the canvas.
    pub fn paint(&self, canvas: &mut Canvas, left: i32, top: i32, area: Rect, base: Option<&Canvas>) {
        let area = overlap(overlap(area, self.whole()), Rect::new(-left, -top, canvas.width as i32, canvas.height as i32));
        for y in area.y..area.y + area.h {
            let from = (y * self.w + area.x) as usize;
            let to = (y + top) as usize * canvas.width + (area.x + left) as usize;
            let n = area.w as usize;
            let row = &mut canvas.pixels[to..to + n];
            match base {
                Some(b) => row.copy_from_slice(&b.pixels[from..from + n]),
                None => row.fill(WHITE),
            }
            if !self.ink.is_empty() {
                for (v, &ink) in row.iter_mut().zip(&self.ink[from..from + n]) {
                    if ink > 0 {
                        *v = under(*v, ink);
                    }
                }
            }
        }
    }
}

/// Paper of brightness `v` with ink on it.
#[inline]
fn under(v: u8, ink: u8) -> u8 {
    ((v as u32 * (255 - ink as u32) + 127) / 255) as u8
}

const GRAIN: usize = 512;

/// The tooth of the paper: soft noise that repeats without a seam.
fn grain() -> &'static [f32] {
    static TILE: OnceLock<Vec<f32>> = OnceLock::new();
    TILE.get_or_init(|| {
        let mut state = 0x2545_F491u32;
        let mut noise = || -> Vec<f32> {
            (0..GRAIN * GRAIN)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    (state >> 8) as f32 / 16_777_216.0
                })
                .collect()
        };
        let fine = soften(&noise(), 0.75);
        let coarse = soften(&noise(), 1.7);
        fine.iter().zip(&coarse).map(|(a, b)| (0.5 + (a + 0.55 * b) * 0.2).clamp(0.0, 1.0)).collect()
    })
}

/// Blurs the tile across its edges and brings it to mean 0, spread 1.
fn soften(src: &[f32], sigma: f32) -> Vec<f32> {
    let reach = (sigma * 2.5).ceil() as i32;
    let kernel: Vec<f32> = (-reach..=reach).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let wrap = |v: i32| v.rem_euclid(GRAIN as i32) as usize;
    let mut across = vec![0f32; src.len()];
    let mut out = vec![0f32; src.len()];
    for y in 0..GRAIN {
        for x in 0..GRAIN {
            across[y * GRAIN + x] = kernel.iter().zip(-reach..).map(|(k, i)| k * src[y * GRAIN + wrap(x as i32 + i)]).sum();
        }
    }
    for y in 0..GRAIN {
        for x in 0..GRAIN {
            out[y * GRAIN + x] = kernel.iter().zip(-reach..).map(|(k, i)| k * across[wrap(y as i32 + i) * GRAIN + x]).sum();
        }
    }
    let n = out.len() as f32;
    let mean = out.iter().sum::<f32>() / n;
    let spread = (out.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n).sqrt().max(1e-6);
    out.iter_mut().for_each(|v| *v = (*v - mean) / spread);
    out
}

/// exp(-t / 0.62^2) for t = (distance / radius)^2 from 0 to 1.6.
fn falloff(t: f32) -> f32 {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    let table = TABLE.get_or_init(|| (0..=320).map(|i| (-(i as f32 / 200.0) / (0.62 * 0.62)).exp()).collect());
    table[((t * 200.0) as usize).min(320)]
}

struct Live {
    mark: Mark,
    /// End of the curve drawn so far, with its pressure.
    at: (f32, f32, f32),
    last: (f32, f32, f32),
    /// Way since the last dab.
    since: f32,
    bristles: [f32; 24],
    touched: Option<Rect>,
}

/// The stroke being drawn. One pen serves every sheet of its size.
pub struct Pen {
    w: i32,
    h: i32,
    /// How much of each pixel the stroke covers, 0 to 65535.
    cover: Vec<u16>,
    live: Option<Live>,
}

impl Pen {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h, cover: Vec::new(), live: None }
    }

    /// Puts the pen down. Returns the area to repaint.
    pub fn down(&mut self, tool: Tool, size: u8, x: i32, y: i32, press: i32) -> Option<Rect> {
        if self.cover.is_empty() {
            self.cover = vec![0; (self.w * self.h) as usize];
        }
        let at = (x as f32, y as f32, press as f32 / 1000.0);
        let mut state = (x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663) ^ 0x9E37_79B9;
        let mut bristles = [0f32; 24];
        for b in &mut bristles {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *b = (state >> 8) as f32 / 16_777_216.0;
        }
        self.live = Some(Live { mark: Mark { tool, size, points: vec![x, y, press] }, at, last: at, since: 0.0, bristles, touched: None });
        self.dab(at, (1.0, 0.0))
    }

    /// Goes on to the next point. The curve runs through the middle between two points, which
    /// takes the corners out of a fast stroke.
    pub fn go(&mut self, x: i32, y: i32, press: i32) -> Option<Rect> {
        let live = self.live.as_mut()?;
        let (lx, ly, lp) = live.last;
        if (x as f32 - lx).abs() < 1.5 && (y as f32 - ly).abs() < 1.5 {
            return None;
        }
        live.mark.points.extend([x, y, press]);
        // A sudden jump in pressure would show as a step in the line.
        let p = lp + (press as f32 / 1000.0 - lp) * 0.6;
        let next = (x as f32, y as f32, p);
        let mid = ((lx + next.0) * 0.5, (ly + next.1) * 0.5, (lp + p) * 0.5);
        let bend = live.last;
        live.last = next;
        self.curve(bend, mid)
    }

    /// Draws the last bit, up to where the pen left the paper. Returns the area to repaint.
    pub fn tail(&mut self) -> Option<Rect> {
        let last = self.live.as_ref()?.last;
        self.curve(last, last)
    }

    /// Lifts the pen and puts the stroke on the sheet. Returns the area to repaint.
    pub fn up(&mut self, sheet: &mut Sheet) -> Option<Rect> {
        self.tail();
        let live = self.live.take()?;
        let touched = overlap(live.touched?, sheet.whole());
        if touched.w == 0 || touched.h == 0 {
            return None;
        }
        self.commit(sheet, live.mark, touched);
        Some(touched)
    }

    fn commit(&mut self, sheet: &mut Sheet, mark: Mark, area: Rect) {
        if sheet.ink.is_empty() {
            sheet.ink = vec![0; (sheet.w * sheet.h) as usize];
        }
        sheet.keep_patch(area);
        for y in area.y..area.y + area.h {
            let row = (y * self.w + area.x) as usize;
            let cover = &mut self.cover[row..row + area.w as usize];
            for (ink, c) in sheet.ink[row..row + area.w as usize].iter_mut().zip(cover) {
                if *c > 0 {
                    *ink = laid(*ink, *c, mark.tool);
                    *c = 0;
                }
            }
        }
        sheet.marks.push(mark);
        sheet.undone.clear();
    }

    /// Draws a finished mark.
    pub fn draw(&mut self, sheet: &mut Sheet, mark: &Mark) -> Option<Rect> {
        if mark.tool == Tool::Wipe {
            return self.wipe(sheet);
        }
        let mut points = mark.points.chunks_exact(3);
        let first = points.next()?;
        self.down(mark.tool, mark.size, first[0], first[1], first[2]);
        for p in points {
            self.go(p[0], p[1], p[2]);
        }
        self.up(sheet)
    }

    /// Takes everything off the sheet, as one step that can be undone.
    pub fn wipe(&mut self, sheet: &mut Sheet) -> Option<Rect> {
        // Shading fades out far past what the eye sees. A rim of it would stay on the new page.
        let area = sheet.inked(0)?;
        sheet.keep_patch(area);
        for y in area.y..area.y + area.h {
            let row = (y * sheet.w + area.x) as usize;
            sheet.ink[row..row + area.w as usize].fill(0);
        }
        sheet.marks.push(Mark { tool: Tool::Wipe, size: 0, points: Vec::new() });
        sheet.undone.clear();
        Some(area)
    }

    /// Draws the curve from where the stroke ended to `to`, bent towards `bend`.
    fn curve(&mut self, bend: (f32, f32, f32), to: (f32, f32, f32)) -> Option<Rect> {
        let live = self.live.as_mut()?;
        let (from, step) = (live.at, live.mark.tool.step(live.mark.size));
        let mut since = live.since;
        live.at = to;
        let long = (bend.0 - from.0).hypot(bend.1 - from.1) + (to.0 - bend.0).hypot(to.1 - bend.1);
        let n = (long.ceil() as i32).max(1);
        let mut touched = None;
        let (mut px, mut py) = (from.0, from.1);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            let x = a * from.0 + b * bend.0 + c * to.0;
            let y = a * from.1 + b * bend.1 + c * to.1;
            let (dx, dy) = (x - px, y - py);
            let way = dx.hypot(dy);
            since += way;
            (px, py) = (x, y);
            if since >= step {
                since = 0.0;
                let dir = if way > 0.0 { (dx / way, dy / way) } else { (1.0, 0.0) };
                if let Some(r) = self.dab((x, y, a * from.2 + b * bend.2 + c * to.2), dir) {
                    touched = Some(join(touched, r));
                }
            }
        }
        if let Some(live) = self.live.as_mut() {
            live.since = since;
        }
        touched
    }

    /// One touch of the tool. Returns the area it covers.
    fn dab(&mut self, (x, y, press): (f32, f32, f32), dir: (f32, f32)) -> Option<Rect> {
        let live = self.live.as_mut()?;
        let tool = live.mark.tool;
        let r = tool.radius(live.mark.size, press);
        let reach = if tool == Tool::Shade { r * 1.25 } else { r + 1.0 };
        let (x0, y0) = (((x - reach).floor() as i32).max(0), ((y - reach).floor() as i32).max(0));
        let (x1, y1) = (((x + reach).ceil() as i32 + 1).min(self.w), ((y + reach).ceil() as i32 + 1).min(self.h));
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let area = Rect::new(x0, y0, x1 - x0, y1 - y0);
        live.touched = Some(join(live.touched, area));
        let tooth = grain();
        let (inner, outer) = ((r - 0.5).max(0.0).powi(2), (r + 0.5).powi(2));
        let edge = |d2: f32| -> f32 {
            if d2 >= outer {
                0.0
            } else if d2 <= inner {
                1.0
            } else {
                (r - d2.sqrt() + 0.5).clamp(0.0, 1.0)
            }
        };
        let last = (live.bristles.len() - 1) as f32;
        for py in y0..y1 {
            let dy = py as f32 - y;
            let row = (py * self.w) as usize;
            let grains = &tooth[(py as usize % GRAIN) * GRAIN..][..GRAIN];
            for px in x0..x1 {
                let dx = px as f32 - x;
                let d2 = dx * dx + dy * dy;
                let c = match tool {
                    Tool::Ink | Tool::Eraser => edge(d2),
                    Tool::Pencil => {
                        let e = edge(d2);
                        if e == 0.0 {
                            continue;
                        }
                        e * ((press + 0.22 - grains[px as usize % GRAIN]) * 1.9).clamp(0.0, 1.0) * (0.4 + 0.42 * press)
                    }
                    Tool::Brush => {
                        let e = edge(d2);
                        if e == 0.0 {
                            continue;
                        }
                        let across = ((dy * dir.0 - dx * dir.1) / r).clamp(-1.0, 1.0);
                        let at = (across * 0.5 + 0.5) * last;
                        let i = (at as usize).min(live.bristles.len() - 2);
                        let dry = live.bristles[i] + (live.bristles[i + 1] - live.bristles[i]) * (at - i as f32);
                        e * ((press * 2.1 - dry * 0.95) * 3.0 + 0.2 * (1.0 - grains[px as usize % GRAIN])).clamp(0.0, 1.0)
                    }
                    Tool::Marker => {
                        let e = ((dx * 0.8 + dy * 0.6).abs() / r).max((dy * 0.8 - dx * 0.6).abs() / (r * 0.42));
                        ((1.0 - e) * r * 0.5 + 0.5).clamp(0.0, 1.0)
                    }
                    Tool::Shade => {
                        let t = d2 / (r * r);
                        if t > 1.55 {
                            continue;
                        }
                        falloff(t) * ((press * 0.55 + 0.5 - grains[px as usize % GRAIN] * 0.75) * 1.25).clamp(0.0, 1.0) * 0.0476
                    }
                    Tool::Wipe => 0.0,
                };
                let old = &mut self.cover[row + px as usize];
                if tool == Tool::Shade {
                    *old += ((65_535 - *old) as f32 * c) as u16;
                } else {
                    *old = (*old).max((c * 65_535.0) as u16);
                }
            }
        }
        Some(area)
    }

    /// Paints the stroke being drawn as black and white dots, over what the canvas already shows.
    pub fn paint_live(&self, canvas: &mut Canvas, left: i32, top: i32, area: Rect, sheet: &Sheet, base: Option<&Canvas>) {
        let Some(live) = self.live.as_ref() else { return };
        let area = overlap(area, sheet.whole());
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                let at = (y * self.w + x) as usize;
                let c = self.cover[at];
                if c == 0 {
                    continue;
                }
                let paper = base.map_or(WHITE, |b| b.pixels[at]);
                let ink = laid(sheet.ink.get(at).copied().unwrap_or(0), c, live.mark.tool);
                canvas.set_pixel(x + left, y + top, dots(x, y, under(paper, ink)));
            }
        }
    }
}

/// Ink on a pixel after a stroke covered it.
#[inline]
fn laid(ink: u8, cover: u16, tool: Tool) -> u8 {
    let c = cover as f32 / 65_535.0 * tool.strength();
    if tool == Tool::Eraser {
        (ink as f32 * (1.0 - c) + 0.5) as u8
    } else {
        (255.0 - (255 - ink) as f32 * (1.0 - c) + 0.5) as u8
    }
}

/// Black or white, so that a patch of dots looks as bright as `v`.
fn dots(x: i32, y: i32, v: u8) -> u8 {
    const ORDER: [u8; 64] = [
        0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11,
        43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
    ];
    let limit = ORDER[((y & 7) * 8 + (x & 7)) as usize] as u16 * 4 + 2;
    if v as u16 > limit {
        WHITE
    } else {
        BLACK
    }
}

/// How the tool answers a press. Everyday writing sits low on the digitizer's scale.
pub fn feel(raw: f32) -> i32 {
    (raw.clamp(0.0, 1.0).powf(0.7) * 1000.0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: i32 = 400;
    const H: i32 = 300;

    fn line(tool: Tool, size: u8, y: i32, press: i32) -> Mark {
        let points: Vec<_> = (0..12).map(|i| (60 + i * 25, y + (i % 3) * 4, press)).collect();
        Mark::from_points(tool, size, &points)
    }

    fn total(s: &Sheet) -> u64 {
        s.ink.iter().map(|&v| v as u64).sum()
    }

    #[test]
    fn every_tool_leaves_ink_and_undo_and_redo_are_exact() {
        for tool in [Tool::Pencil, Tool::Ink, Tool::Brush, Tool::Marker, Tool::Shade] {
            for size in 0..3 {
                let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
                pen.draw(&mut sheet, &line(Tool::Ink, 1, 90, 600));
                let first = sheet.ink.clone();
                pen.draw(&mut sheet, &line(tool, size, 100, 600));
                let both = sheet.ink.clone();
                assert!(total(&sheet) > first.iter().map(|&v| v as u64).sum::<u64>() + 5_000, "{tool:?} {size} left nothing");
                assert!(sheet.undo().is_some());
                assert!(sheet.ink == first, "{tool:?} {size}: undo left something behind");
                assert!(sheet.redo(&mut pen).is_some());
                assert!(sheet.ink == both, "{tool:?} {size}: redo drew something else");
                assert!(pen.cover.iter().all(|&c| c == 0), "{tool:?} {size}: the stroke stayed on the pen");
            }
        }
    }

    #[test]
    fn a_saved_drawing_comes_back_the_same() {
        let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
        for (i, tool) in TOOLS.into_iter().enumerate() {
            pen.draw(&mut sheet, &line(tool, 1, 40 + i as i32 * 30, 500));
        }
        let text = serde_json::to_string(&sheet.marks).unwrap();
        let mut again = Sheet::new(W, H);
        again.redraw(serde_json::from_str(&text).unwrap());
        assert!(again.ink == sheet.ink);
        // The same from the stored picture, and undo still works without a kept patch.
        let mut stored = Sheet::new(W, H);
        assert!(stored.restore(&sheet.picture(None), sheet.marks.clone()));
        assert!(stored.ink == sheet.ink);
        sheet.undo();
        stored.undo();
        assert!(stored.ink == sheet.ink);
        assert_eq!(stored.marks.len(), 5);
        assert!(stored.can_redo());
    }

    #[test]
    fn a_marker_does_not_get_darker_where_a_stroke_crosses_itself() {
        let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
        let there: Vec<_> = (0..10).map(|i| (80 + i * 20, 150, 500)).collect();
        let mut both = there.clone();
        both.extend(there.iter().rev());
        pen.draw(&mut sheet, &Mark::from_points(Tool::Marker, 1, &both));
        let once = sheet.ink(180, 150);
        assert!((95..125).contains(&once), "marker gray is {once}");
        pen.draw(&mut sheet, &Mark::from_points(Tool::Marker, 1, &there));
        assert!(sheet.ink(180, 150) > once + 30, "a second stroke should build up");
    }

    #[test]
    fn pressing_harder_makes_more_ink() {
        for tool in [Tool::Pencil, Tool::Ink, Tool::Brush, Tool::Shade] {
            let mut last = 0;
            for press in [200, 500, 900] {
                let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
                pen.draw(&mut sheet, &line(tool, 1, 100, press));
                let now = total(&sheet);
                assert!(now > last * 11 / 10, "{tool:?} at {press}: {now} after {last}");
                last = now;
            }
        }
    }

    #[test]
    fn eraser_and_new_page_take_ink_away_and_can_be_undone() {
        let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
        pen.draw(&mut sheet, &line(Tool::Ink, 2, 100, 800));
        let drawn = sheet.ink.clone();
        pen.draw(&mut sheet, &line(Tool::Eraser, 1, 100, 800));
        assert!(sheet.is_blank() && sheet.bounds().is_none());
        sheet.undo();
        assert!(sheet.ink == drawn);
        assert!(pen.wipe(&mut sheet).is_some());
        assert!(sheet.is_blank());
        assert!(pen.wipe(&mut sheet).is_none(), "an empty page needs no second step");
        sheet.undo();
        assert!(sheet.ink == drawn);
    }

    #[test]
    fn a_new_page_keeps_no_rim_of_soft_shading() {
        let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
        pen.draw(&mut sheet, &line(Tool::Shade, 2, 150, 500));
        let drawn = sheet.ink.clone();
        let (seen, all) = (sheet.bounds().unwrap(), sheet.inked(0).unwrap());
        assert!(all.w > seen.w && all.h > seen.h, "the test needs shading that fades out");
        assert!(pen.wipe(&mut sheet).is_some());
        assert_eq!(total(&sheet), 0);
        sheet.undo();
        assert!(sheet.ink == drawn);
    }

    /// How long the pen is busy with one second of quick drawing. Run by hand:
    /// `cargo test --release -- --ignored --nocapture pen_speed`
    #[test]
    #[ignore]
    fn pen_speed() {
        for tool in TOOLS {
            for size in 0..3 {
                let (w, h) = (1860, 1600);
                let (mut sheet, mut pen) = (Sheet::new(w, h), Pen::new(w, h));
                let mut canvas = Canvas::new(w as usize, h as usize);
                pen.draw(&mut sheet, &line(Tool::Ink, 1, 90, 600));
                // 2,000 pixels in 200 points, painted in lots of three as on the device.
                let start = std::time::Instant::now();
                pen.down(tool, size, 200, 400, 500);
                let mut lot = None;
                for i in 1..200i32 {
                    let (x, y) = (200 + i * 7, 400 + ((i * 7) % 700 - 350).abs());
                    if let Some(r) = pen.go(x, y, 500) {
                        lot = Some(join(lot, r));
                    }
                    if i % 3 == 0 {
                        if let Some(r) = lot.take() {
                            pen.paint_live(&mut canvas, 0, 0, r, &sheet, None);
                        }
                    }
                }
                let live = start.elapsed();
                pen.up(&mut sheet);
                println!("{tool:?} {size}: {:.1} ms drawing, {:.1} ms to lay down", live.as_secs_f32() * 1e3, (start.elapsed() - live).as_secs_f32() * 1e3);
            }
        }
    }

    #[test]
    fn strokes_past_the_edge_and_a_single_tap_are_safe() {
        let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
        for tool in TOOLS {
            for size in 0..3 {
                pen.draw(&mut sheet, &Mark::from_points(tool, size, &[(-80, -80, 900), (5, 4, 900), (W + 90, H + 90, 900)]));
                pen.draw(&mut sheet, &Mark::from_points(tool, size, &[(W - 1, H - 1, 150)]));
                pen.draw(&mut sheet, &Mark::from_points(tool, size, &[(-900, -900, 150)]));
            }
        }
        while sheet.undo().is_some() {}
        assert!(sheet.is_blank());
        pen.draw(&mut sheet, &Mark::from_points(Tool::Ink, 1, &[(100, 100, 500)]));
        assert!(sheet.ink(100, 100) > 200, "a dot should be visible");
    }

    #[test]
    fn the_live_stroke_is_black_and_white_and_as_bright_as_the_finished_one() {
        for tool in [Tool::Pencil, Tool::Ink, Tool::Marker, Tool::Shade] {
            let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
            let mark = line(tool, 1, 150, 700);
            let mut live = Canvas::new(W as usize, H as usize);
            let p = &mark.points;
            pen.down(tool, 1, p[0], p[1], p[2]);
            for q in p[3..].chunks_exact(3) {
                if let Some(r) = pen.go(q[0], q[1], q[2]) {
                    pen.paint_live(&mut live, 0, 0, r, &sheet, None);
                }
            }
            assert!(live.pixels.iter().all(|&v| v == BLACK || v == WHITE));
            pen.up(&mut sheet);
            let mut done = Canvas::new(W as usize, H as usize);
            sheet.paint(&mut done, 0, 0, sheet.whole(), None);
            let sum = |c: &Canvas| c.pixels.iter().map(|&v| 255 - v as i64).sum::<i64>();
            let (a, b) = (sum(&live), sum(&done));
            assert!((a - b).abs() * 100 < b * 12, "{tool:?}: live {a}, finished {b}");
        }
    }

    #[test]
    fn a_drawing_on_a_picture_leaves_the_picture_alone() {
        let (mut sheet, mut pen) = (Sheet::new(W, H), Pen::new(W, H));
        let mut photo = Canvas::new(W as usize, H as usize);
        photo.pixels.iter_mut().enumerate().for_each(|(i, v)| *v = (i % 251) as u8);
        assert!(sheet.picture(Some(&photo)).pixels == photo.pixels);
        pen.draw(&mut sheet, &line(Tool::Ink, 1, 100, 700));
        pen.draw(&mut sheet, &line(Tool::Eraser, 2, 100, 900));
        assert!(sheet.picture(Some(&photo)).pixels == photo.pixels);
    }
}
