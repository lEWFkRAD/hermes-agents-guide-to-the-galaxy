use crate::fb::Canvas;
use fontdue::{Font, FontSettings, Metrics};
use std::cell::RefCell;
use std::collections::HashMap;

static REGULAR_TTF: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");
static BOLD_TTF: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");
static SCRIPT_OTF: &[u8] = include_bytes!("../assets/Courgette-Regular.ttf");
static MONO_TTF: &[u8] = include_bytes!("../assets/DejaVuSansMono.ttf");
// The Instrument faces, as in Modesty's desktop app. DejaVu fills in any
// glyph they lack (arrows, box drawing, symbols).
static UI_TTF: &[u8] = include_bytes!("../assets/ChakraPetch-Medium.ttf");
static UI_BOLD_TTF: &[u8] = include_bytes!("../assets/ChakraPetch-Bold.ttf");
static UI_QUIET_TTF: &[u8] = include_bytes!("../assets/ChakraPetch-Regular.ttf");
static LABEL_TTF: &[u8] = include_bytes!("../assets/JetBrainsMono-Medium.ttf");
static LABEL_BOLD_TTF: &[u8] = include_bytes!("../assets/JetBrainsMono-Bold.ttf");
static BOOK_OTFS: [&[u8]; 3] = [include_bytes!("../assets/StorySerif-Regular.otf"), include_bytes!("../assets/StorySerif-Italic.otf"), include_bytes!("../assets/StorySerif-Bold.otf")];

/// Display styles for headings and reading text: pass one as `style`.
/// (The names date from when these were a serif family.)
pub const SERIF: u8 = 4;
pub const SERIF_BOLD: u8 = 5;
pub const SERIF_ITALIC: u8 = 6;
/// Bold monospace for instrument labels.
pub const LABEL: u8 = 7;
/// A real book face, for the pages of a story only.
pub const BOOK: u8 = 8;
pub const BOOK_ITALIC: u8 = 9;
pub const BOOK_BOLD: u8 = 10;

pub struct Fonts {
    pub regular: Font,
    pub bold: Font,
    pub script: Font,
    pub mono: Font,
    quiet: Font,
    label_bold: Font,
    fallback: [Font; 3],
    book: [Font; 3],
    /// Rasterized glyph cache: (font_id: 0=reg, 1=bold, 2=script, 3=mono, ch, size_x4) -> (Metrics, bitmap).
    /// Eliminates ~95% of CPU text rendering time on ARMv7 e-ink!
    cache: RefCell<HashMap<(u8, char, u16), (Metrics, Vec<u8>)>>,
}

impl Fonts {
    pub fn load() -> Self {
        let parse = |bytes: &'static [u8]| Font::from_bytes(bytes, FontSettings::default()).expect("bundled font must parse");
        let regular = parse(UI_TTF);
        let bold = parse(UI_BOLD_TTF);
        let script = Font::from_bytes(SCRIPT_OTF, FontSettings::default())
            .expect("bundled Courgette must parse");
        let mono = parse(LABEL_TTF);
        let fallback = [REGULAR_TTF, BOLD_TTF, MONO_TTF].map(parse);
        Self {
            regular,
            bold,
            script,
            mono,
            quiet: parse(UI_QUIET_TTF),
            label_bold: parse(LABEL_BOLD_TTF),
            fallback,
            book: BOOK_OTFS.map(parse),
            cache: RefCell::new(HashMap::with_capacity(512)),
        }
    }

    fn font_by_id(&self, font_id: u8) -> &Font {
        match font_id {
            1 | SERIF_BOLD => &self.bold,
            2 => &self.script,
            3 => &self.mono,
            SERIF_ITALIC => &self.quiet,
            LABEL => &self.label_bold,
            BOOK..=BOOK_BOLD => &self.book[(font_id - BOOK) as usize],
            _ => &self.regular,
        }
    }

    /// The face for one character: the style's own, or DejaVu when it lacks the glyph.
    fn font_for(&self, font_id: u8, ch: char) -> &Font {
        let font = self.font_by_id(font_id);
        if ch == ' ' || font.lookup_glyph_index(ch) != 0 {
            return font;
        }
        match font_id {
            1 | SERIF_BOLD => &self.fallback[1],
            3 | LABEL => &self.fallback[2],
            _ => &self.fallback[0],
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
        let size_key = (size * 4.0).round().clamp(1.0, 65000.0) as u16;
        let baseline = y_top as f32 + size * 0.85;
        let mut pen_x = x as f32;
        let limit = max_width.map(|mw| x as f32 + mw as f32);
        let mut cache = self.cache.borrow_mut();

        for ch in text.chars() {
            let entry = cache
                .entry((font_id, ch, size_key))
                .or_insert_with(|| self.font_for(font_id, ch).rasterize(ch, size));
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
                    let raw_cov = bitmap[row_off + col];
                    if raw_cov > 20 {
                        // Gentle e-ink stem-darkening gamma for pure black text so 300-PPI fonts
                        // stay rich and crisp on physical e-ink panels without looking thin/faint.
                        let cov = if color == 0 {
                            let inv = 255u32 - raw_cov as u32;
                            (255 - ((inv * inv) / 255)) as u8
                        } else {
                            raw_cov
                        };
                        canvas.blend_pixel(gx + col as i32, py, color, cov);
                    }
                }
            }
            pen_x += metrics.advance_width;
        }
        (pen_x - x as f32).ceil() as i32
    }

    fn measure_with_font(&self, font_id: u8, text: &str, size: f32) -> i32 {
        let mut w = 0.0f32;
        for ch in text.chars() {
            let m = self.font_for(font_id, ch).metrics(ch, size);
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

    #[allow(clippy::too_many_arguments)]
    pub fn draw_serif(
        &self,
        canvas: &mut Canvas,
        x: i32,
        y_top: i32,
        text: &str,
        size: f32,
        style: u8,
        color: u8,
        max_width: Option<i32>,
    ) -> i32 {
        self.draw_with_font(style.clamp(SERIF, LABEL), canvas, x, y_top, text, size, color, max_width)
    }

    /// The book face. `style` is BOOK, BOOK_ITALIC or BOOK_BOLD.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_book(&self, canvas: &mut Canvas, x: i32, y_top: i32, text: &str, size: f32, style: u8, color: u8) -> i32 {
        self.draw_with_font(style, canvas, x, y_top, text, size, color, None)
    }

    pub fn measure_book(&self, text: &str, size: f32, style: u8) -> i32 {
        self.measure_with_font(style, text, size)
    }

    pub fn measure_serif(&self, text: &str, size: f32, style: u8) -> i32 {
        self.measure_with_font(style.clamp(SERIF, SERIF_ITALIC), text, size)
    }

    pub fn wrap_serif(&self, text: &str, size: f32, style: u8, max_width: i32) -> Vec<String> {
        self.wrap_with_font(style.clamp(SERIF, SERIF_ITALIC), text, size, max_width)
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

    pub fn draw_mono_text(
        &self,
        canvas: &mut Canvas,
        x: i32,
        y_top: i32,
        text: &str,
        size: f32,
        color: u8,
        max_width: Option<i32>,
    ) -> i32 {
        self.draw_with_font(3, canvas, x, y_top, text, size, color, max_width)
    }

    /// Text engraved into a grey panel: dark ink with a white lower edge.
    pub fn draw_embossed(&self, canvas: &mut Canvas, x: i32, y_top: i32, text: &str, size: f32, style: u8, max_width: Option<i32>) -> i32 {
        let d = ((size / 26.0).round() as i32).clamp(1, 4);
        self.draw_with_font(style, canvas, x + d, y_top + d, text, size, 0xFF, max_width);
        self.draw_with_font(style, canvas, x, y_top, text, size, 0x00, max_width)
    }

    /// Uppercase instrument label in bold monospace. Returns its width.
    pub fn draw_label(&self, canvas: &mut Canvas, x: i32, y_top: i32, text: &str, size: f32, color: u8, max_width: Option<i32>) -> i32 {
        self.draw_with_font(LABEL, canvas, x, y_top, &text.to_uppercase(), size, color, max_width)
    }

    pub fn measure_label(&self, text: &str, size: f32) -> i32 {
        self.measure_with_font(LABEL, &text.to_uppercase(), size)
    }

    pub fn measure_mono_width(&self, text: &str, size: f32) -> i32 {
        self.measure_with_font(3, text, size)
    }

    /// Wraps monospace code/ASCII-art lines while preserving leading indentation & internal spacing verbatim!
    pub fn wrap_mono_lines(&self, text: &str, size: f32, max_width: i32) -> Vec<String> {
        let mut lines = Vec::new();
        for raw_line in text.split('\n') {
            if raw_line.is_empty() {
                lines.push(String::new());
                continue;
            }
            if self.measure_mono_width(raw_line, size) <= max_width {
                lines.push(raw_line.to_string());
                continue;
            }
            let mut cur = String::new();
            for ch in raw_line.chars() {
                let mut cand = cur.clone();
                cand.push(ch);
                if !cur.is_empty() && self.measure_mono_width(&cand, size) > max_width {
                    lines.push(cur);
                    cur = ch.to_string();
                } else {
                    cur = cand;
                }
            }
            if !cur.is_empty() {
                lines.push(cur);
            }
        }
        lines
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
