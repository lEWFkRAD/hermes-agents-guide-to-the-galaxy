use crate::fb::Canvas;
use fontdue::{Font, FontSettings};

static REGULAR_TTF: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");
static BOLD_TTF: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");
static SCRIPT_OTF: &[u8] = include_bytes!("../assets/Handwriting.otf");

pub struct Fonts {
    pub regular: Font,
    pub bold: Font,
    pub script: Font,
}

impl Fonts {
    pub fn load() -> Self {
        let regular = Font::from_bytes(REGULAR_TTF, FontSettings::default())
            .expect("bundled DejaVuSans.ttf must parse");
        let bold = Font::from_bytes(BOLD_TTF, FontSettings::default())
            .expect("bundled DejaVuSans-Bold.ttf must parse");
        let script = Font::from_bytes(SCRIPT_OTF, FontSettings::default())
            .expect("bundled Handwriting.otf must parse");
        Self { regular, bold, script }
    }

    pub fn select(&self, bold: bool) -> &Font {
        if bold { &self.bold } else { &self.regular }
    }

    fn draw_with_font(
        font: &Font,
        canvas: &mut Canvas,
        x: i32,
        y_top: i32,
        text: &str,
        size: f32,
        color: u8,
        max_width: Option<i32>,
    ) -> i32 {
        let baseline = y_top as f32 + size * 0.85;
        let mut pen_x = x as f32;
        let limit = max_width.map(|mw| x as f32 + mw as f32);

        for ch in text.chars() {
            let (metrics, bitmap) = font.rasterize(ch, size);
            if let Some(lim) = limit {
                if pen_x + metrics.advance_width > lim {
                    break;
                }
            }
            let gx = (pen_x + metrics.xmin as f32).round() as i32;
            let gy = (baseline - metrics.height as f32 - metrics.ymin as f32).round() as i32;
            for row in 0..metrics.height {
                for col in 0..metrics.width {
                    let cov = bitmap[row * metrics.width + col];
                    if cov > 20 {
                        canvas.blend_pixel(gx + col as i32, gy + row as i32, color, cov);
                    }
                }
            }
            pen_x += metrics.advance_width;
        }
        (pen_x - x as f32).ceil() as i32
    }

    fn measure_with_font(font: &Font, text: &str, size: f32) -> i32 {
        let mut w = 0.0f32;
        for ch in text.chars() {
            let m = font.metrics(ch, size);
            w += m.advance_width;
        }
        w.ceil() as i32
    }

    fn wrap_with_font(font: &Font, text: &str, size: f32, max_width: i32) -> Vec<String> {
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
                if Self::measure_with_font(font, &candidate, size) <= max_width || cur.is_empty() {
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
        Self::measure_with_font(self.select(bold), text, size)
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
        Self::draw_with_font(self.select(bold), canvas, x, y_top, text, size, color, max_width)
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
        Self::draw_with_font(&self.script, canvas, x, y_top, text, size, color, max_width)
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
        Self::wrap_with_font(self.select(bold), text, size, max_width)
    }

    pub fn wrap_script_lines(&self, text: &str, size: f32, max_width: i32) -> Vec<String> {
        Self::wrap_with_font(&self.script, text, size, max_width)
    }
}
