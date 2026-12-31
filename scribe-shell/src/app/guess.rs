//! Draw and Guess: one word to draw, and Modesty says what it sees as the drawing grows.
//!
//! Every time the pen rests the drawing goes to the bridge. The model there gets the picture and the
//! guesses that were wrong, never the word itself.
use super::*;
use crate::games::xorshift64;
use crate::ink::{feel, join, Pen, Sheet, Tool};
use serde::Deserialize;
use serde_json::json;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// "Level: WORD WORD …", a line for each level.
static DRAWINGS: &str = include_str!("../games/drawings.txt");
const SHEET: Rect = Rect { x: 60, y: 290, w: 1740, h: 1500 };
const PEN_RESTS: Duration = Duration::from_millis(1100);
const REST_FOR_GRAYS: Duration = Duration::from_millis(600);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Seen {
    guess: String,
    right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuessKey {
    Games,
    Pick(usize),
    Others,
    Own,
    Undo,
    Clean,
    Look,
    Right,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Choose,
    Draw,
    Done,
}

pub struct GuessState {
    page: Page,
    choices: Vec<(String, String)>,
    word: String,
    sheet: Sheet,
    pen: Pen,
    pen_on: bool,
    fresh: Option<Rect>,
    rested: Option<Instant>,
    strokes: usize,
    /// The drawing changed since it was last looked at.
    changed: bool,
    asking: bool,
    /// Answers to an earlier word are thrown away.
    round: u32,
    guess: String,
    wrong: Vec<String>,
    trouble: String,
    since: Option<Instant>,
    took: u32,
    tx: Sender<(u32, Result<Seen, String>)>,
    rx: Receiver<(u32, Result<Seen, String>)>,
}

impl Default for GuessState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            page: Page::Choose, choices: vec![], word: String::new(), sheet: Sheet::new(1, 1), pen: Pen::new(1, 1), pen_on: false, fresh: None, rested: None,
            strokes: 0, changed: false, asking: false, round: 0, guess: String::new(), wrong: vec![], trouble: String::new(), since: None, took: 0, tx, rx,
        }
    }
}

/// One word of each level: the level's name and the word.
fn three_words(rng: &mut u64) -> Vec<(String, String)> {
    DRAWINGS.lines().filter_map(|l| l.split_once(": ")).map(|(level, words)| {
        let words: Vec<&str> = words.split(' ').collect();
        (level.to_string(), words[(xorshift64(rng) % words.len() as u64) as usize].replace('_', " "))
    }).collect()
}

fn many(n: usize, what: &str) -> String {
    let s = if what.ends_with('D') { "S" } else { "s" };
    format!("{n} {what}{}", if n == 1 { "" } else { s })
}

fn a_or_an(word: &str) -> String {
    let word = word.to_lowercase();
    let plain = word.split(' ').next().is_some_and(|w| ["the", "a", "an", "some", "two", "three", "tug"].contains(&w)) || (word.ends_with('s') && !word.ends_with("ss") && !word.ends_with("us"));
    match word.chars().next() {
        _ if plain => word,
        Some('a' | 'e' | 'i' | 'o' | 'u') if !word.starts_with("uni") => format!("an {word}"),
        _ => format!("a {word}"),
    }
}

impl App {
    pub fn show_guess(&mut self, display: &mut Display) {
        self.screen = Screen::Guess;
        self.guess_choose();
        self.render(display, Waveform::Gc16Full);
    }

    fn guess_choose(&mut self) {
        self.guess.page = Page::Choose;
        self.guess.round += 1;
        self.guess.asking = false;
        self.guess.choices = three_words(&mut self.games.rng_state);
    }

    fn guess_begin(&mut self, word: &str) {
        let g = &mut self.guess;
        (g.page, g.word) = (Page::Draw, word.trim().to_uppercase().chars().take(24).collect());
        (g.sheet, g.pen) = (Sheet::new(SHEET.w, SHEET.h), Pen::new(SHEET.w, SHEET.h));
        (g.pen_on, g.fresh, g.rested, g.strokes, g.changed, g.asking) = (false, None, None, 0, false, false);
        g.round += 1;
        g.guess.clear();
        g.wrong.clear();
        g.trouble.clear();
        (g.since, g.took) = (None, 0);
    }

    /// Whether the simulator may go on.
    pub fn guess_idle(&self) -> bool {
        let g = &self.guess;
        self.screen != Screen::Guess || !(g.asking || g.pen_on || g.fresh.is_some() || (g.page == Page::Draw && g.changed && g.trouble.is_empty()))
    }

    pub(super) fn poll_guess(&mut self, display: &mut Display) -> bool {
        let here = self.screen == Screen::Guess && !self.sleeping && self.keyboard.is_none() && !self.quick_shade_open && !self.host_dropdown_open;
        if !here || self.guess.pen_on {
            return false;
        }
        let mut painted = false;
        while let Ok((round, seen)) = self.guess.rx.try_recv() {
            if round == self.guess.round {
                self.guess.asking = false;
                self.guess_take(seen, display);
                painted = true;
            }
        }
        let rested = self.guess.rested.map(|t| t.elapsed()).unwrap_or_default();
        if let Some(area) = self.guess.fresh.filter(|_| rested >= REST_FOR_GRAYS) {
            self.guess.fresh = None;
            display.flush(area, Waveform::Gl16);
            painted = true;
        }
        if self.guess.page == Page::Draw && self.guess.changed && !self.guess.asking && rested >= PEN_RESTS && !self.guess.sheet.is_blank() {
            painted |= self.guess_look(display);
        }
        painted
    }

    fn guess_look(&mut self, display: &mut Display) -> bool {
        self.guess.changed = false;
        if self.cfg.air_gap {
            self.guess.trouble = "Air-Gap is on, so Modesty cannot look.".to_string();
            self.render(display, Waveform::Du);
            return true;
        }
        let g = &mut self.guess;
        g.asking = true;
        let picture = g.sheet.picture(None);
        let (round, word, mut wrong, tx) = (g.round, g.word.clone(), g.wrong.clone(), g.tx.clone());
        if !g.guess.is_empty() {
            wrong.push(g.guess.clone());
        }
        let (cfg, base) = (self.cfg.clone(), self.bridge.cached_base());
        std::thread::spawn(move || {
            let small = picture.resized(SHEET.w as usize / 2, SHEET.h as usize / 2);
            let seen = small.encode_png().and_then(|png| {
                let body = json!({ "word": word, "wrong": wrong, "drawingDataUrl": crate::bridge::png_text(&png) });
                BridgeClient::with_cached_base(base).story_call(&cfg, "POST", "/api/games/guess", Some(body), 40)
            });
            let _ = tx.send((round, seen.and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))));
        });
        false
    }

    fn guess_take(&mut self, seen: Result<Seen, String>, display: &mut Display) {
        let g = &mut self.guess;
        match seen {
            Err(e) => g.trouble = e,
            Ok(seen) => {
                g.trouble.clear();
                if !seen.guess.is_empty() {
                    if !g.guess.is_empty() && g.guess != seen.guess {
                        g.wrong.push(std::mem::take(&mut g.guess));
                    }
                    g.guess = seen.guess;
                }
                if seen.right {
                    self.guess_won();
                }
            }
        }
        self.render(display, Waveform::Du);
    }

    fn guess_won(&mut self) {
        let g = &mut self.guess;
        g.page = Page::Done;
        g.round += 1;
        g.took = g.since.map(|t| t.elapsed().as_secs() as u32).unwrap_or(0).max(1);
        let stats = &mut self.games.stats;
        stats.drawings_guessed += 1;
        stats.drawing_fastest = if stats.drawing_fastest == 0 { g.took } else { stats.drawing_fastest.min(g.took) };
        self.store.save_game_stats(&self.games.stats);
    }

    // ---- pen ---------------------------------------------------------------------------------------

    pub(super) fn guess_pen_down(&mut self, x: i32, y: i32, pressure: f32, end: PenTool, display: &mut Display) {
        let g = &mut self.guess;
        let tool = if matches!(end, PenTool::Eraser) { Tool::Eraser } else { Tool::Ink };
        g.since.get_or_insert_with(Instant::now);
        (g.pen_on, g.rested) = (true, None);
        let area = g.pen.down(tool, 1, x - SHEET.x, y - SHEET.y, feel(pressure));
        self.guess_show_stroke(area, display);
    }

    pub(super) fn guess_pen_move(&mut self, x: i32, y: i32, pressure: f32, display: &mut Display) {
        if self.guess.pen_on {
            let area = self.guess.pen.go(x - SHEET.x, y - SHEET.y, feel(pressure));
            self.guess_show_stroke(area, display);
        }
    }

    pub(super) fn guess_pen_up(&mut self, display: &mut Display) {
        if !std::mem::take(&mut self.guess.pen_on) {
            return;
        }
        let area = self.guess.pen.tail();
        self.guess_show_stroke(area, display);
        self.flush_pending_pen(display);
        let g = &mut self.guess;
        g.pen.up(&mut g.sheet);
        g.strokes += 1;
        (g.changed, g.rested) = (true, Some(Instant::now()));
    }

    fn guess_show_stroke(&mut self, area: Option<Rect>, display: &mut Display) {
        let Some(area) = area else { return };
        self.guess.pen.paint_live(&mut display.canvas, SHEET.x, SHEET.y, area, &self.guess.sheet, None);
        let area = Rect::new(area.x + SHEET.x, area.y + SHEET.y, area.w, area.h);
        self.pending_pen_dirty = Some(join(self.pending_pen_dirty, area));
        self.guess.fresh = Some(join(self.guess.fresh, area));
    }

    // ---- keys --------------------------------------------------------------------------------------

    pub(super) fn guess_key(&mut self, key: GuessKey, display: &mut Display) {
        match key {
            GuessKey::Games => {
                self.guess.round += 1;
                self.screen = Screen::GamesHub;
            }
            GuessKey::Pick(i) => {
                let Some((_, word)) = self.guess.choices.get(i).cloned() else { return };
                self.guess_begin(&word);
            }
            GuessKey::Others | GuessKey::Next => self.guess_choose(),
            GuessKey::Own => {
                self.keyboard = Some((OnScreenKeyboard::new("Your own word", "Something you can draw. Modesty does not get to see it", "Draw it", ""), KeyboardTarget::GuessWord));
                self.render(display, Waveform::Du);
                return;
            }
            GuessKey::Undo => {
                if self.guess.sheet.undo().is_none() {
                    return;
                }
                (self.guess.changed, self.guess.rested) = (!self.guess.sheet.is_blank(), Some(Instant::now()));
                self.render(display, Waveform::Du);
                return;
            }
            GuessKey::Clean => {
                (self.guess.sheet, self.guess.pen) = (Sheet::new(SHEET.w, SHEET.h), Pen::new(SHEET.w, SHEET.h));
                (self.guess.changed, self.guess.fresh) = (false, None);
            }
            GuessKey::Look => {
                if !self.guess.asking && !self.guess.sheet.is_blank() {
                    self.guess.trouble.clear();
                    self.guess_look(display);
                    self.render(display, Waveform::Du);
                }
                return;
            }
            GuessKey::Right => {
                self.guess_won();
                self.render(display, Waveform::Du);
                return;
            }
        }
        self.render(display, Waveform::Gc16Full);
    }

    pub(super) fn guess_word(&mut self, text: &str, display: &mut Display) {
        let word: String = text.chars().filter(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'')).collect();
        if !word.trim().is_empty() {
            self.guess_begin(&word);
        }
        self.render(display, Waveform::Gc16Full);
    }

    // ---- the pages ---------------------------------------------------------------------------------

    pub(super) fn draw_guess(&mut self, canvas: &mut Canvas, w: i32, _h: i32) {
        let s = &self.games.stats;
        let under = match (s.drawings_guessed, s.drawing_fastest) {
            (0, _) => "YOU DRAW, MODESTY GUESSES".to_string(),
            (n, t) => format!("GUESSED {n}  ·  FASTEST {}", many(t as usize, "SECOND")),
        };
        self.canvas_rect = Rect::new(0, 0, 0, 0);
        self.draw_header(canvas, w, Some(("Games", BtnAction::Guess(GuessKey::Games))), "Draw and Guess", &under, None);
        if self.guess.page == Page::Choose {
            self.draw_guess_choices(canvas, w);
            return;
        }
        let done = self.guess.page == Page::Done;
        self.fonts.draw_text(canvas, SHEET.x + 6, 166, &format!("Draw:  {}", self.guess.word), 66.0, true, BLACK, Some(1100));
        if !done {
            self.canvas_rect = SHEET;
            self.draw_button(canvas, Rect::new(SHEET.x + SHEET.w - 520, 164, 250, 92), "Take back", false, BtnAction::Guess(GuessKey::Undo));
            self.draw_button(canvas, Rect::new(SHEET.x + SHEET.w - 250, 164, 250, 92), "Start over", false, BtnAction::Guess(GuessKey::Clean));
        }
        canvas.fill_rect(SHEET, WHITE);
        self.guess.sheet.paint(canvas, SHEET.x, SHEET.y, Rect::new(0, 0, SHEET.w, SHEET.h), None);
        canvas.stroke_rect(Rect::new(SHEET.x - 5, SHEET.y - 5, SHEET.w + 10, SHEET.h + 10), 5, BLACK);

        let g = &self.guess;
        let (top, middle) = (SHEET.y + SHEET.h + 40, w / 2);
        let said = if done {
            format!("It is {}!", a_or_an(&g.guess))
        } else if !g.guess.is_empty() {
            format!("Is it {}?", a_or_an(&g.guess))
        } else if g.sheet.is_blank() {
            "Draw, then rest the pen. No letters!".to_string()
        } else {
            "Let me see…".to_string()
        };
        self.fonts.draw_centered(canvas, middle, top + 44, &said, 76.0, true, BLACK, Some(w - 140));
        let (more, ink) = if done {
            (format!("{}, {}.", many(g.took as usize, "second"), many(g.strokes, "stroke")), BLACK)
        } else if !g.trouble.is_empty() {
            (g.trouble.clone(), BLACK)
        } else if g.wrong.is_empty() {
            (String::new(), BLACK)
        } else {
            (format!("Not {}", g.wrong.iter().rev().take(9).map(String::as_str).collect::<Vec<_>>().join(", ")), DARK_GRAY)
        };
        for (i, line) in self.fonts.wrap_lines(&more, 38.0, false, w - 240).iter().take(3).enumerate() {
            self.fonts.draw_centered(canvas, middle, top + 130 + i as i32 * 50, line, 38.0, false, ink, None);
        }
        let keys: &[(&str, bool, GuessKey)] = if done {
            &[("Next word", true, GuessKey::Next)]
        } else if self.guess.guess.is_empty() {
            &[("Another word", false, GuessKey::Next)]
        } else {
            &[("Yes, that is it", true, GuessKey::Right), ("Guess again", false, GuessKey::Look), ("Another word", false, GuessKey::Next)]
        };
        let (wide, gap) = (520, 40);
        let left = (w - keys.len() as i32 * (wide + gap) + gap) / 2;
        for (i, &(label, dark, key)) in keys.iter().enumerate() {
            let at = Rect::new(left + i as i32 * (wide + gap), 2190, wide, 140);
            self.draw_key(canvas, at, label, 44.0, dark);
            self.buttons.push(HitButton { rect: at, action: BtnAction::Guess(key) });
        }
    }

    fn draw_guess_choices(&mut self, canvas: &mut Canvas, w: i32) {
        let middle = w / 2;
        self.fonts.draw_centered(canvas, middle, 270, "What do you draw?", 84.0, true, BLACK, None);
        self.fonts.draw_centered(canvas, middle, 366, "Pick one. Modesty sees your drawing, but never the word.", 42.0, false, BLACK, None);
        for (i, (level, word)) in self.guess.choices.clone().into_iter().enumerate() {
            let at = Rect::new(230, 480 + i as i32 * 440, w - 460, 390);
            let face = self.draw_key_blank(canvas, at, false);
            self.fonts.draw_centered(canvas, middle, face.y + 96, &level, 42.0, false, DARK_GRAY, None);
            self.fonts.draw_centered(canvas, middle, face.y + 214, &word, 116.0, true, BLACK, Some(face.w - 60));
            self.buttons.push(HitButton { rect: at, action: BtnAction::Guess(GuessKey::Pick(i)) });
        }
        for (i, (label, key)) in [("Three other words", GuessKey::Others), ("Your own word", GuessKey::Own)].into_iter().enumerate() {
            let at = Rect::new(middle - 720 + i as i32 * 740, 1870, 700, 140);
            self.draw_key(canvas, at, label, 44.0, false);
            self.buttons.push(HitButton { rect: at, action: BtnAction::Guess(key) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_to_draw_are_whole() {
        let mut rng = 5;
        for _ in 0..200 {
            let three = three_words(&mut rng);
            assert_eq!(three.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["Easy", "Medium", "Tricky"]);
            assert!(three.iter().all(|t| t.1.chars().all(|c| c.is_ascii_uppercase() || c == ' ')));
        }
        for (word, said) in [("OWL", "an owl"), ("lighthouse", "a lighthouse"), ("SCISSORS", "scissors"), ("octopus", "an octopus"), ("unicorn", "a unicorn"), ("the sun", "the sun"), ("tug of war", "tug of war")] {
            assert_eq!(a_or_an(word), said);
        }
    }
}
