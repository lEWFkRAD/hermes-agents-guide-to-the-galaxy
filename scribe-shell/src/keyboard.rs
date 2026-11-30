use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, WHITE};
use crate::font::Fonts;

#[derive(Debug, Clone)]
pub enum KeyboardAction {
    None,
    Changed,
    Cancel,
    Submit(String),
}

pub struct OnScreenKeyboard {
    pub title: String,
    pub hint: String,
    pub submit_label: String,
    pub buffer: String,
    pub shift: bool,
    pub symbols: bool,
    keys: Vec<(Rect, String, KeyKind)>,
}

#[derive(Debug, Clone, Copy)]
enum KeyKind {
    Char(char),
    Shift,
    Symbols,
    Backspace,
    Space,
    Clear,
    Cancel,
    Submit,
}

impl OnScreenKeyboard {
    pub fn new(title: &str, hint: &str, submit_label: &str, initial: &str) -> Self {
        Self {
            title: title.to_string(),
            hint: hint.to_string(),
            submit_label: submit_label.to_string(),
            buffer: initial.to_string(),
            shift: false,
            symbols: false,
            keys: Vec::new(),
        }
    }

    pub fn draw(&mut self, canvas: &mut Canvas, fonts: &Fonts) {
        let w = canvas.width as i32;
        let h = canvas.height as i32;
        let kb_h = 1040;
        let top = h - kb_h;

        // Clean full-width bottom sheet with strong top border
        canvas.fill_rect(Rect::new(0, top, w, kb_h), WHITE);
        canvas.fill_rect(Rect::new(0, top, w, 5), BLACK);

        // Header + input preview box
        fonts.draw_text(canvas, 44, top + 26, &self.title, 34.0, true, BLACK, Some(w - 88));

        let box_rect = Rect::new(40, top + 84, w - 80, 210);
        canvas.fill_rounded_rect(box_rect, 14, LIGHT_BG, Some((3, BLACK)));
        if self.buffer.is_empty() {
            fonts.draw_text(canvas, box_rect.x + 24, box_rect.y + 24, &self.hint, 32.0, false, DARK_GRAY, Some(box_rect.w - 48));
        } else {
            let display = format!("{}|", self.buffer);
            let lines = fonts.wrap_lines(&display, 34.0, false, box_rect.w - 48);
            let start = lines.len().saturating_sub(4);
            for (i, line) in lines[start..].iter().enumerate() {
                fonts.draw_text(canvas, box_rect.x + 24, box_rect.y + 20 + i as i32 * 44, line, 34.0, false, BLACK, Some(box_rect.w - 48));
            }
        }

        // Build key rows
        self.keys.clear();
        let rows: [&[&str]; 3] = if self.symbols {
            [
                &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
                &["-", "/", ":", ";", "(", ")", "$", "&", "@", "\""],
                &[".", ",", "?", "!", "'", "+", "=", "_", "#", "*"],
            ]
        } else if self.shift {
            [
                &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
                &["A", "S", "D", "F", "G", "H", "J", "K", "L", "'"],
                &["Z", "X", "C", "V", "B", "N", "M", ",", ".", "?"],
            ]
        } else {
            [
                &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
                &["a", "s", "d", "f", "g", "h", "j", "k", "l", "'"],
                &["z", "x", "c", "v", "b", "n", "m", ",", ".", "?"],
            ]
        };

        let pad_x = 32;
        let gap = 14;
        let row_h = 132;
        let mut y = top + 320;

        for row in rows {
            let n = row.len() as i32;
            let key_w = (w - pad_x * 2 - gap * (n - 1)) / n;
            let mut x = pad_x;
            for label in row {
                let rect = Rect::new(x, y, key_w, row_h);
                let ch = label.chars().next().unwrap_or(' ');
                self.keys.push((rect, (*label).to_string(), KeyKind::Char(ch)));
                x += key_w + gap;
            }
            y += row_h + gap;
        }

        // Row 4: Shift, 123/ABC, Space, Backspace, Clear
        let r4_specs: [(&str, i32, KeyKind); 5] = [
            (if self.shift { "SHIFT" } else { "Shift" }, 220, KeyKind::Shift),
            (if self.symbols { "ABC" } else { "123" }, 200, KeyKind::Symbols),
            ("Space", w - pad_x * 2 - 220 - 200 - 240 - 180 - gap * 4, KeyKind::Space),
            ("Back", 240, KeyKind::Backspace),
            ("Clear", 180, KeyKind::Clear),
        ];
        let mut x = pad_x;
        for (lbl, kw, kind) in r4_specs {
            self.keys.push((Rect::new(x, y, kw, row_h), lbl.to_string(), kind));
            x += kw + gap;
        }
        y += row_h + gap + 8;

        // Row 5: Cancel & Primary Submit
        let btn_w = (w - pad_x * 2 - gap) / 2;
        self.keys.push((Rect::new(pad_x, y, btn_w, 124), "Cancel".to_string(), KeyKind::Cancel));
        self.keys.push((Rect::new(pad_x + btn_w + gap, y, btn_w, 124), self.submit_label.clone(), KeyKind::Submit));

        // Render all keys crisply
        for (rect, label, kind) in &self.keys {
            let (fill, fg) = match kind {
                KeyKind::Submit => (BLACK, WHITE),
                KeyKind::Shift if self.shift => (BLACK, WHITE),
                KeyKind::Symbols if self.symbols => (BLACK, WHITE),
                KeyKind::Cancel | KeyKind::Clear | KeyKind::Backspace => (LIGHT_BG, BLACK),
                _ => (WHITE, BLACK),
            };
            canvas.fill_rounded_rect(*rect, 12, fill, Some((3, BLACK)));
            let fsize = if label.len() <= 1 { 42.0 } else { 32.0 };
            fonts.draw_centered(canvas, rect.x + rect.w / 2, rect.y + rect.h / 2, label, fsize, true, fg, Some(rect.w - 16));
        }
    }

    pub fn handle_tap(&mut self, x: i32, y: i32) -> KeyboardAction {
        for (rect, _, kind) in &self.keys {
            if rect.contains(x, y) {
                match *kind {
                    KeyKind::Char(ch) => {
                        self.buffer.push(ch);
                        if self.shift {
                            self.shift = false;
                        }
                        return KeyboardAction::Changed;
                    }
                    KeyKind::Space => {
                        self.buffer.push(' ');
                        return KeyboardAction::Changed;
                    }
                    KeyKind::Backspace => {
                        self.buffer.pop();
                        return KeyboardAction::Changed;
                    }
                    KeyKind::Clear => {
                        self.buffer.clear();
                        return KeyboardAction::Changed;
                    }
                    KeyKind::Shift => {
                        self.shift = !self.shift;
                        return KeyboardAction::Changed;
                    }
                    KeyKind::Symbols => {
                        self.symbols = !self.symbols;
                        return KeyboardAction::Changed;
                    }
                    KeyKind::Cancel => return KeyboardAction::Cancel,
                    KeyKind::Submit => return KeyboardAction::Submit(self.buffer.clone()),
                }
            }
        }
        KeyboardAction::None
    }
}
