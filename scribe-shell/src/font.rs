use crate::fb::Canvas;
use fontdue::{Font, FontSettings, Metrics};
use std::cell::RefCell;
use std::collections::HashMap;

static REGULAR_TTF: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");
static BOLD_TTF: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");
static SCRIPT_OTF: &[u8] = include_bytes!("../assets/Handwriting.otf");

pub struct Fonts {
    pub regular: Font,
    pub bold: Font,
    pub script: Font,
    /// Rasterized glyph cache: (font_id: 0=reg, 1=bold, 2=script, ch, size_x4) -> (Metrics, bitmap).
    /// Eliminates ~95% of CPU text rendering time on ARMv7 e-ink!
    cache: RefCell<HashMap<(u8, char, u16), (Metrics, Vec<u8>)>>,
}

impl Fonts {
    pub fn load() -> Self {
        let regular = Font::from_bytes(REGULAR_TTF, FontSettings::default())
            .expect("bundled DejaVuSans.ttf must parse");
        let bold = Font::from_bytes(BOLD_TTF, FontSettings::default())
            .expect("bundled DejaVuSans-Bold.ttf must parse");
        let script = Font::from_bytes(SCRIPT_OTF, FontSettings::default())
            .expect("bundled Handwriting.otf must parse");
        Self {
            regular,
            bold,
            script,
            cache: RefCell::new(HashMap::with_capacity(512)),
        }
    }

    fn font_by_id(&self, font_id: u8) -> &Font {
        match font_id {
            1 => &self.bold,
            2 => &self.script,
            _ => &self.regular,
        }
    }

    fn draw_with_font(
        &self,
        font_id: u8,
        canvas: &mut Canvas,
        x: i32,
        y_top: i32,
        text: &str,
        size: f32,
        color: u8,
        max_width: Option<i32>,
    ) -> i32 {
        let font = self.font_by_id(font_id);
        let size_key = (size * 4.0).round().clamp(1.0, 65000.0) as u16;
        let baseline = y_top as f32 + size * 0.85;
        let mut pen_x = x as f32;
        let limit = max_width.map(|mw| x as f32 + mw as f32);
        let mut cache = self.cache.borrow_mut();

        for ch in text.chars() {
            let entry = cache
                .entry((font_id, ch, size_key))
                .or_insert_with(|| font.rasterize(ch, size));
            let metrics = entry.0;
            if let Some(lim) = limit {
                if pen_x + metrics.advance_width > lim {
                    break;
                }
            }
            let gx = (pen_x + metrics.xmin as f32).round() as i32;
            let gy = (baseline - metrics.height as f32 - metrics.ymin as f32).round() as i32;
            let bitmap = &entry.1;
            let mw = metrics.width;
            for row in 0..metrics.height {
                let py = gy + row as i32;
                if py < 0 || py >= canvas.height as i32 {
                    continue;
                }
                let row_off = row * mw;
                for col in 0..mw {
                    let cov = bitmap[row_off + col];
                    if cov > 20 {
                        canvas.blend_pixel(gx + col as i32, py, color, cov);
                    }
                }
            }
            pen_x += metrics.advance_width;
        }
        (pen_x - x as f32).ceil() as i32
    }

    fn measure_with_font(&self, font_id: u8, text: &str, size: f32) -> i32 {
        let font = self.font_by_id(font_id);
        let mut w = 0.0f32;
        for ch in text.chars() {
            let m = font.metrics(ch, size);
            w += m.advance_width;
        }
        w.ceil() as i32
    }

    fn wrap_with_font(&self, font_id: u8, text: &str, size: f32, max_width: i32) -> Vec<String> {
        let mut lines = Vec::new();
        for raw_para in text.split('\n') {
            if raw_para.trim().is_empty() {
                lines.push(String::new());
                continue;
            }
            let mut cur = String::new();
            for word in raw_para.split_whitespace() {
                let candidate = if cur.is_empty() {
                    word.to_string()
                } else {
                    format!("{cur} {word}")
                };
                if self.measure_with_font(font_id, &candidate, size) <= max_width || cur.is_empty() {
                    cur = candidate;
                } else {
                    lines.push(cur);
                    cur = word.to_string();
                }
            }
            if !cur.is_empty() {
                lines.push(cur);
            }
        }
        lines
    }

    pub fn measure_width(&self, text: &str, size: f32, bold: bool) -> i32 {
        self.measure_with_font(if bold { 1 } else { 0 }, text, size)
    }

    pub fn draw_text(
        &self,
        canvas: &mut Canvas,
        x: i32,
        y_top: i32,
        text: &str,
        size: f32,
        bold: bool,
        color: u8,
        max_width: Option<i32>,
    ) -> i32 {
        self.draw_with_font(if bold { 1 } else { 0 }, canvas, x, y_top, text, size, color, max_width)
    }

    pub fn draw_script_text(
        &self,
        canvas: &mut Canvas,
        x: i32,
        y_top: i32,
        text: &str,
        size: f32,
        color: u8,
        max_width: Option<i32>,
    ) -> i32 {
        self.draw_with_font(2, canvas, x, y_top, text, size, color, max_width)
    }

    pub fn draw_centered(
        &self,
        canvas: &mut Canvas,
        cx: i32,
        cy: i32,
        text: &str,
        size: f32,
        bold: bool,
        color: u8,
        max_width: Option<i32>,
    ) {
        let w = self.measure_width(text, size, bold);
        let clamped_w = max_width.map(|mw| w.min(mw)).unwrap_or(w);
        let x = cx - clamped_w / 2;
        let y_top = cy - (size * 0.55) as i32;
        self.draw_text(canvas, x, y_top, text, size, bold, color, max_width);
    }

    pub fn wrap_lines(&self, text: &str, size: f32, bold: bool, max_width: i32) -> Vec<String> {
        self.wrap_with_font(if bold { 1 } else { 0 }, text, size, max_width)
    }

    pub fn wrap_script_lines(&self, text: &str, size: f32, max_width: i32) -> Vec<String> {
        self.wrap_with_font(2, text, size, max_width)
    }
}
