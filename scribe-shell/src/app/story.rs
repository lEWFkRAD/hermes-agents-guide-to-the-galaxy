//! Story Adventure: a story is told page by page, and the reader decides what happens.
//!
//! The bridge writes, paints and keeps the books; this screen shows them like a book. Every page has
//! two leaves: the picture with the first part of the text, then the rest with the choices and a
//! sheet to write or draw on. Nothing here waits for the bridge: calls run beside the screen.
use super::*;
use crate::font::{BOOK, BOOK_BOLD, BOOK_ITALIC};
use crate::ink::{feel, join, Pen, Sheet, Tool};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::time::Duration;

const HEAD_H: i32 = 128;
const LEFT: i32 = 90;
const WIDE: i32 = 1680;
const PICTURE_TOP: i32 = 156;
const PICTURE_H: i32 = 760;
const PROSE_TOP: i32 = 1074;
const PROSE_BOTTOM: i32 = 2350;
const FOOT_TOP: i32 = 2374;
const SECOND_TOP: i32 = 186;
const TEXT: f32 = 49.0;
const LINE: i32 = 69;
const INDENT: i32 = 58;
const COVER: (usize, usize) = (500, 670);
const BIG_COVER: (usize, usize) = (820, 1099);
const COVERS_A_PAGE: usize = 6;
const LOOK_EVERY: Duration = Duration::from_millis(900);
const REST_FOR_GRAYS: Duration = Duration::from_millis(750);
const TUMBLE_STEP: Duration = Duration::from_millis(140);
const TUMBLE_LEAST: Duration = Duration::from_millis(950);
const SHOW_THROW: Duration = Duration::from_millis(1700);
const SHELF_FILE: &str = "story-shelf.json";

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Roll {
    die: i32,
    bonus: i32,
    total: i32,
    word: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Taken {
    how: String,
    index: i32,
    text: String,
    roll: Option<Roll>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Choice {
    text: String,
    risky: bool,
    talent: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Ending {
    name: String,
    kind: String,
    note: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Scene {
    n: usize,
    title: String,
    paragraphs: Vec<String>,
    picture: String,
    picture_id: String,
    choices: Vec<Choice>,
    carrying: Vec<String>,
    taken: Option<Taken>,
    ending: Option<Ending>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Hero {
    name: String,
    who: String,
    talent: String,
}

/// A story as the bridge tells it. The plan and its secrets never come here.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Tale {
    id: String,
    rev: i64,
    same: bool,
    title: String,
    genre: String,
    premise: String,
    hero: Option<Hero>,
    length: usize,
    state: String,
    step: String,
    trouble: String,
    cover: String,
    pending: Option<Taken>,
    endings: Vec<Ending>,
    endings_in_all: usize,
    scenes: Vec<Scene>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Label {
    id: String,
    label: String,
    title: String,
    blurb: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct OnShelf {
    id: String,
    title: String,
    genre: String,
    page: usize,
    length: usize,
    state: String,
    cover: String,
    ending: String,
    endings: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Shelf {
    library: bool,
    genres: Vec<Label>,
    worlds: Vec<Label>,
    stories: Vec<OnShelf>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Known {
    name: String,
    known: String,
    status: String,
    learned: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Question {
    question: String,
    answered: bool,
    notes: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Told {
    n: usize,
    title: String,
    text: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Journal {
    people: Vec<Known>,
    places: Vec<Known>,
    things: Vec<Known>,
    questions: Vec<Question>,
    so_far: Vec<Told>,
    carrying: Vec<String>,
}

enum StoryMsg {
    Shelf(Result<Shelf, String>),
    Tale(Result<Tale, String>),
    Picture(String, Result<Canvas, String>),
    Journal(Result<Journal, String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum StoryPage {
    #[default]
    Shelf,
    New,
    Tale,
    Journal,
}

/// What a tap on the Story screen does.
#[derive(Debug, Clone, PartialEq)]
pub enum StoryKey {
    Games,
    Shelf,
    New,
    Open(usize),
    PutAway(usize),
    More(i32),
    Genre(usize),
    World(usize),
    Length(usize),
    Hero,
    Dice,
    Begin,
    ClearInk,
    Type,
    Do,
    Choose(usize),
    Turn(i32),
    Journal,
    /// The journal, open at the list of pages.
    Pages,
    Back,
    GoTo(usize),
    Again,
    Else,
    CardYes,
    CardNo,
}

#[derive(Debug, Clone, PartialEq, Default)]
enum Card {
    #[default]
    None,
    /// The die tumbles until the bridge says how it fell, then shows it for a moment.
    Die { since: Instant, last: Instant, face: i32, fell: Option<(Roll, Instant)> },
    PutAway { id: String, title: String },
    /// Going back to page `n`, to take `choice` there.
    GoBack { n: usize, choice: Option<usize> },
}


#[derive(Debug, Clone)]
struct Making {
    genre: usize,
    world: Option<usize>,
    length: usize,
    hero: String,
    wish: String,
    dice: bool,
}

pub struct StoryState {
    page: StoryPage,
    shelf: Option<Shelf>,
    shelf_from: usize,
    tale: Option<Tale>,
    /// 0 is the title page, then two leaves for every page of the story.
    pos: usize,
    journal: Option<Journal>,
    journal_from: usize,
    to_pages: bool,
    making: Making,
    sheet: Sheet,
    sheet_at: Rect,
    pen: Pen,
    pen_on: bool,
    fresh: Option<Rect>,
    rested: Option<Instant>,
    pictures: HashMap<String, Canvas>,
    wanted: HashSet<String>,
    failed: HashSet<String>,
    asking: bool,
    /// A step of the reader is on its way to the bridge.
    sent: bool,
    next_look: Option<Instant>,
    card: Card,
    dice: u32,
    tx: Sender<StoryMsg>,
    rx: Receiver<StoryMsg>,
}

impl Default for StoryState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            page: StoryPage::Shelf,
            shelf: None,
            shelf_from: 0,
            tale: None,
            pos: 0,
            journal: None,
            journal_from: 0,
            to_pages: false,
            making: Making { genre: 0, world: None, length: 1, hero: String::new(), wish: String::new(), dice: true },
            sheet: Sheet::new(1, 1),
            sheet_at: Rect::new(0, 0, 1, 1),
            pen: Pen::new(1, 1),
            pen_on: false,
            fresh: None,
            rested: None,
            pictures: HashMap::new(),
            wanted: HashSet::new(),
            failed: HashSet::new(),
            asking: false,
            sent: false,
            next_look: None,
            card: Card::None,
            dice: 0x9E37_79B9,
            tx,
            rx,
        }
    }
}

/// One set line of a page.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    words: Vec<String>,
    x: i32,
    w: i32,
    /// The last line of a paragraph is not stretched.
    last: bool,
}

/// Breaks a paragraph into lines. The first `narrow.0` lines start `narrow.1` further in.
fn set_lines(fonts: &Fonts, text: &str, size: f32, style: u8, wide: i32, narrow: (usize, i32)) -> Vec<Line> {
    let space = fonts.measure_book(" ", size, style);
    let mut lines: Vec<Line> = Vec::new();
    let open = |i: usize| if i < narrow.0 { Line { words: vec![], x: narrow.1, w: wide - narrow.1, last: false } } else { Line { words: vec![], x: 0, w: wide, last: false } };
    let mut line = open(0);
    let mut used = 0;
    for word in text.split_whitespace() {
        let w = fonts.measure_book(word, size, style);
        if !line.words.is_empty() && used + space + w > line.w {
            lines.push(line);
            line = open(lines.len());
            used = 0;
        }
        used += w + if line.words.is_empty() { 0 } else { space };
        line.words.push(word.to_string());
    }
    if !line.words.is_empty() {
        line.last = true;
        lines.push(line);
    }
    lines
}

fn draw_line(fonts: &Fonts, canvas: &mut Canvas, x: i32, y: i32, line: &Line, size: f32, style: u8) {
    let widths: Vec<i32> = line.words.iter().map(|w| fonts.measure_book(w, size, style)).collect();
    let space = fonts.measure_book(" ", size, style) as f32;
    let gaps = line.words.len().saturating_sub(1).max(1) as f32;
    let wide = (line.w - widths.iter().sum::<i32>()) as f32 / gaps;
    let gap = if line.last || wide > space * 3.0 { space } else { wide };
    let mut at = (x + line.x) as f32;
    for (word, w) in line.words.iter().zip(&widths) {
        fonts.draw_book(canvas, at.round() as i32, y, word, size, style, BLACK);
        at += *w as f32 + gap;
    }
}

/// Quotes and dashes as a printer would set them.
fn typeset(text: &str) -> String {
    let text = text.replace("--", "—");
    let mut out = String::with_capacity(text.len() + 8);
    let mut before = ' ';
    let mut speaking = false;
    for c in text.chars() {
        let opens = before.is_whitespace() || matches!(before, '(' | '—' | '“' | '‘');
        let c = match c {
            // After a dash only the speech itself tells whether the quote opens or closes.
            '"' | '“' | '”' => {
                speaking = if before == '—' { !speaking } else { opens };
                if speaking { '“' } else { '”' }
            }
            '\'' if opens => '‘',
            '\'' => '’',
            _ => c,
        };
        out.push(c);
        before = c;
    }
    out.replace(" - ", " – ")
}

/// The page's text as lines for the first leaf and for the second. The last paragraph always
/// stands with the choices. `cap` is the width of the first letter when it is drawn large.
fn leaves(fonts: &Fonts, scene: &Scene, room: usize) -> (Vec<Line>, Vec<Line>, Option<char>) {
    let texts: Vec<String> = scene.paragraphs.iter().map(|p| typeset(p)).collect();
    let big = texts.first().and_then(|t| t.chars().next()).filter(|c| c.is_alphabetic());
    let mut lines: Vec<Line> = Vec::new();
    let mut last = 0;
    for (i, text) in texts.iter().enumerate() {
        last = lines.len();
        if let (0, Some(cap)) = (i, big) {
            let indent = fonts.measure_book(&cap.to_string(), CAP, BOOK) + 14;
            let rest: String = text.chars().skip(1).collect();
            // A letter that stands alone keeps its space.
            let rest = rest.trim_start();
            lines.extend(set_lines(fonts, rest, TEXT, BOOK, WIDE, (2, indent)));
        } else {
            lines.extend(set_lines(fonts, text, TEXT, BOOK, WIDE, (1, if i == 0 { 0 } else { INDENT })));
        }
    }
    let mut cut = if texts.len() > 1 { last } else { lines.len() }.min(room);
    // No line of a paragraph stands alone at the top of the next leaf.
    if cut == room && cut > 2 && lines.get(cut).is_some_and(|l| l.last) && !lines[cut - 1].last {
        cut -= 1;
    }
    let rest = lines.split_off(cut);
    (lines, rest, big)
}

const CAP: f32 = 158.0;

/// Without the white rim that the picture model likes to leave, at most a ninth on each side.
fn trimmed(c: &Canvas) -> Canvas {
    let (w, h) = (c.width, c.height);
    let bright = |p: &dyn Fn(usize) -> u8, n: usize| (0..n).filter(|&i| p(i) > 225).count() * 100 >= n * 97;
    let row = |y: usize| bright(&|x| c.pixels[y * w + x], w);
    let col = |x: usize| bright(&|y| c.pixels[y * w + x], h);
    let count = |most: usize, white: &dyn Fn(usize) -> bool| (0..most / 9).take_while(|&i| white(i)).count();
    let (top, bottom) = (count(h, &row), count(h, &|i| row(h - 1 - i)));
    let (left, right) = (count(w, &col), count(w, &|i| col(w - 1 - i)));
    // A line of the frame itself is ragged: go a little into the picture where a rim was found.
    let inside = |n: usize| if n > 3 { n + 5 } else { 0 };
    let (l, t) = (inside(left), inside(top));
    c.crop(Rect::new(l as i32, t as i32, (w - l - inside(right)) as i32, (h - t - inside(bottom)) as i32))
}

fn grown(r: Rect, by: i32) -> Rect {
    Rect::new(r.x - by, r.y - by, r.w + 2 * by, r.h + 2 * by)
}

/// A die with twenty sides, seen from the front.
fn draw_die(canvas: &mut Canvas, fonts: &Fonts, cx: i32, cy: i32, r: i32, face: &str) {
    let at = |angle: f32, far: f32| {
        let a = angle.to_radians();
        (cx + (a.sin() * far * r as f32) as i32, cy - (a.cos() * far * r as f32) as i32)
    };
    let rim: Vec<_> = (0..6).map(|i| at(i as f32 * 60.0, 1.0)).collect();
    let front: Vec<_> = (0..3).map(|i| at(i as f32 * 120.0, 0.66)).collect();
    let pen = (r / 22).max(2);
    canvas.fill_poly(&rim, WHITE);
    canvas.fill_poly(&[rim[2], rim[3], rim[4], front[2], front[1]], if r > 60 { RULE_GRAY } else { WHITE });
    let mut line = |a: (i32, i32), b: (i32, i32), t: i32| canvas.draw_thick_line(a.0, a.1, b.0, b.1, t, BLACK);
    for i in 0..6 {
        line(rim[i], rim[(i + 1) % 6], pen + 1);
    }
    for i in 0..3 {
        line(front[i], front[(i + 1) % 3], pen);
        for k in [5, 0, 1] {
            line(front[i], rim[(i * 2 + k) % 6], pen);
        }
    }
    if !face.is_empty() {
        fonts.draw_centered(canvas, cx, cy + r / 16, face, r as f32 * 0.42, true, BLACK, None);
    }
}

fn word_of(roll: &Roll) -> &'static str {
    match roll.word.as_str() {
        "terrible" => "It goes terribly wrong.",
        "goes wrong" => "It goes wrong.",
        "at a cost" => "It works, at a cost.",
        "works" => "It works.",
        "splendid" => "It could not go better.",
        _ => "The die has fallen.",
    }
}

/// What the die says, in one line.
fn throw_line(roll: &Roll) -> String {
    match roll.bonus {
        0 => format!("You threw {}. {}", roll.die, word_of(roll)),
        b => format!("You threw {} and {b} for your talent. {}", roll.die, word_of(roll)),
    }
}

impl Tale {
    fn last(&self) -> usize {
        self.scenes.len() * 2
    }
    fn waiting(&self) -> bool {
        matches!(self.state.as_str(), "planning" | "writing")
    }
}

impl App {
    // ---- calls to the bridge -------------------------------------------------------------------

    fn story_ask(&self, job: impl FnOnce(&mut BridgeClient, &ShellConfig) -> StoryMsg + Send + 'static) {
        let cfg = self.cfg.clone();
        let base = self.bridge.cached_base();
        let tx = self.story.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job(&mut BridgeClient::with_cached_base(base), &cfg));
        });
    }

    fn story_get<T: serde::de::DeserializeOwned + 'static>(&self, path: String, wrap: fn(Result<T, String>) -> StoryMsg) {
        self.story_ask(move |bridge, cfg| wrap(bridge.story_call(cfg, "GET", &path, None, 20).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))));
    }

    /// A step in the story: the answer is the story as it stands then.
    fn story_send(&mut self, path: &'static str, body: Value) {
        self.story.sent = true;
        self.story.next_look = None;
        self.story_ask(move |bridge, cfg| StoryMsg::Tale(bridge.story_call(cfg, "POST", path, Some(body), 30).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))));
    }

    fn story_look(&mut self) {
        let Some(tale) = self.story.tale.as_ref() else { return };
        let path = format!("/api/story/get?id={}&since={}", tale.id, tale.rev);
        self.story.asking = true;
        self.story_get(path, StoryMsg::Tale);
    }

    fn story_fetch(&mut self, key: String, id: &str, name: &str, size: Option<(usize, usize)>) {
        if self.story.pictures.contains_key(&key) || self.story.failed.contains(&key) || !self.story.wanted.insert(key.clone()) {
            return;
        }
        let path = format!("/api/story/picture?id={id}&name={name}");
        self.story_ask(move |bridge, cfg| {
            let made = bridge.story_picture(cfg, &path).and_then(|png| Canvas::decode_image(&png)).map(|c| match size {
                Some((w, h)) => trimmed(&c).resized(w, h).sixteen_grays(),
                None => trimmed(&c).resized(c.width, c.height).sixteen_grays(),
            });
            StoryMsg::Picture(key, made)
        });
    }

    // ---- coming and going ----------------------------------------------------------------------

    pub fn show_story(&mut self, display: &mut Display) {
        self.screen = Screen::Story;
        if self.story.shelf.is_none() {
            self.story.shelf = self.store.load_text(SHELF_FILE).and_then(|t| serde_json::from_str(&t).ok());
        }
        self.story_to_shelf();
        self.render(display, Waveform::Gc16Full);
    }

    fn story_to_shelf(&mut self) {
        self.story.page = StoryPage::Shelf;
        self.story.tale = None;
        self.story.card = Card::None;
        self.story.failed.clear();
        self.story.pictures.retain(|k, _| k.starts_with("small:"));
        if !self.cfg.air_gap {
            self.story_ask(|bridge, cfg| {
                StoryMsg::Shelf(bridge.story_call(cfg, "GET", "/api/story/shelf", None, 25).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string())))
            });
            self.story.asking = true;
        }
    }

    /// Whether the simulator may go on: nothing is under way for this screen.
    pub fn story_idle(&self) -> bool {
        let s = &self.story;
        self.screen != Screen::Story
            || !(s.asking || s.sent || s.pen_on || s.fresh.is_some() || !s.wanted.is_empty() || matches!(s.card, Card::Die { .. }) || (s.page == StoryPage::Tale && self.story_unfinished()))
    }

    /// Whether the page on the screen still waits for something from the bridge.
    fn story_unfinished(&self) -> bool {
        let Some(tale) = self.story.tale.as_ref() else { return false };
        let picture = |state: &str| matches!(state, "waiting" | "painting");
        tale.waiting() || if self.story.pos == 0 { picture(&tale.cover) } else { tale.scenes.get((self.story.pos - 1) / 2).is_some_and(|s| picture(&s.picture)) }
    }

    /// The room for writing gets a clean sheet when its size or its purpose changes.
    fn story_sheet(&mut self, at: Rect) {
        self.canvas_rect = at;
        if (self.story.sheet_at.w, self.story.sheet_at.h) != (at.w, at.h) {
            self.story.sheet = Sheet::new(at.w, at.h);
            self.story.pen = Pen::new(at.w, at.h);
        }
        self.story.sheet_at = at;
    }

    fn story_wipe(&mut self) {
        let at = self.story.sheet_at;
        self.story.sheet = Sheet::new(at.w, at.h);
        self.story.pen = Pen::new(at.w, at.h);
        self.story.fresh = None;
    }

    fn story_ink(&self) -> Option<String> {
        if self.story.sheet.is_blank() {
            return None;
        }
        self.story.sheet.picture(None).encode_png().ok().map(|png| crate::bridge::png_text(&png))
    }

    // ---- keeping up ----------------------------------------------------------------------------

    pub(super) fn poll_story(&mut self, display: &mut Display) -> bool {
        let mut painted = false;
        while let Ok(msg) = self.story.rx.try_recv() {
            painted |= self.story_take(msg, display);
        }
        let here = self.screen == Screen::Story && !self.sleeping;
        if !here || self.keyboard.is_some() || self.quick_shade_open || self.host_dropdown_open || self.story.pen_on {
            return painted;
        }
        if let Some(area) = self.story.fresh.filter(|_| self.story.rested.is_some_and(|t| t.elapsed() >= REST_FOR_GRAYS)) {
            self.story.fresh = None;
            display.flush(area, Waveform::Gl16);
            painted = true;
        }
        painted |= self.story_tumble(display);
        self.story_want_pictures();
        let due = self.story.next_look.is_none_or(|t| Instant::now() >= t);
        if self.story.page == StoryPage::Tale && !self.story.asking && !self.story.sent && due && !self.cfg.air_gap && self.story_unfinished() {
            self.story.next_look = Some(Instant::now() + LOOK_EVERY);
            self.story_look();
        }
        painted
    }

    fn story_want_pictures(&mut self) {
        match self.story.page {
            StoryPage::Shelf => {
                let from = self.story.shelf_from;
                let ready: Vec<String> = self.story.shelf.iter().flat_map(|s| s.stories.iter().skip(from).take(COVERS_A_PAGE)).filter(|s| s.cover == "ready").map(|s| s.id.clone()).collect();
                for id in ready {
                    self.story_fetch(format!("small:{id}"), &id, "cover", Some(COVER));
                }
            }
            StoryPage::Tale => {
                let Some(tale) = self.story.tale.as_ref() else { return };
                let id = tale.id.clone();
                if self.story.pos == 0 {
                    if tale.cover == "ready" {
                        self.story_fetch("cover".to_string(), &id, "cover", Some(BIG_COVER));
                    }
                } else if let Some(name) = tale.scenes.get((self.story.pos - 1) / 2).filter(|s| s.picture == "ready").map(|s| s.picture_id.clone()) {
                    self.story_fetch(name.clone(), &id, &name, None);
                }
            }
            _ => {}
        }
    }

    fn story_take(&mut self, msg: StoryMsg, display: &mut Display) -> bool {
        let here = self.screen == Screen::Story && !self.sleeping && self.keyboard.is_none() && !self.quick_shade_open && !self.host_dropdown_open;
        match msg {
            StoryMsg::Shelf(Ok(shelf)) => {
                self.story.asking = false;
                self.store.save_text(SHELF_FILE, &json!({ "genres": names(&shelf.genres), "worlds": names(&shelf.worlds), "library": shelf.library }).to_string());
                self.story.shelf_from = if shelf.stories.len() > self.story.shelf_from { self.story.shelf_from } else { 0 };
                self.story.making.genre = self.story.making.genre.min(shelf.genres.len().saturating_sub(1));
                self.story.shelf = Some(shelf);
                if here && self.story.page == StoryPage::Shelf {
                    self.render(display, Waveform::Du);
                    return true;
                }
            }
            StoryMsg::Tale(Ok(tale)) => {
                (self.story.asking, self.story.sent) = (false, false);
                return self.story_take_tale(tale, here, display);
            }
            StoryMsg::Journal(Ok(journal)) => {
                self.story.asking = false;
                self.story.journal = Some(journal);
                if self.story.to_pages {
                    self.story.journal_from = self.journal_pages().iter().position(|p| p.iter().any(|r| matches!(r, Row::Page(..)))).unwrap_or(0);
                }
                if here && self.story.page == StoryPage::Journal {
                    self.render(display, Waveform::Du);
                    return true;
                }
            }
            StoryMsg::Picture(key, made) => {
                self.story.wanted.remove(&key);
                match made {
                    Ok(picture) => {
                        self.story.pictures.insert(key.clone(), picture);
                    }
                    Err(_) => {
                        self.story.failed.insert(key);
                        return false;
                    }
                }
                if here && self.story_shows(&key) && self.story.card == Card::None {
                    self.render(display, Waveform::Du);
                    return true;
                }
            }
            StoryMsg::Shelf(Err(e)) | StoryMsg::Tale(Err(e)) | StoryMsg::Journal(Err(e)) => {
                let told = self.story.sent || self.story.page != StoryPage::Tale;
                (self.story.asking, self.story.sent) = (false, false);
                self.story.next_look = Some(Instant::now() + LOOK_EVERY * 5);
                if matches!(self.story.card, Card::Die { .. }) {
                    self.story.card = Card::None;
                }
                if here && told {
                    self.set_toast(e);
                    self.render(display, Waveform::Du);
                    return true;
                }
            }
        }
        false
    }

    fn story_shows(&self, key: &str) -> bool {
        match self.story.page {
            StoryPage::Shelf => key.starts_with("small:"),
            StoryPage::Tale if self.story.pos == 0 => key == "cover",
            StoryPage::Tale => self.story.pos % 2 == 1 && self.story.tale.as_ref().and_then(|t| t.scenes.get(self.story.pos / 2)).is_some_and(|s| s.picture_id == key),
            _ => false,
        }
    }

    fn story_take_tale(&mut self, tale: Tale, here: bool, display: &mut Display) -> bool {
        let Some(old) = self.story.tale.as_ref() else { return false };
        // An answer to a story that was closed since, or one that came too late.
        if tale.same || (!old.id.is_empty() && tale.id != old.id) || (tale.id == old.id && tale.rev < old.rev) {
            return false;
        }
        let first = old.scenes.is_empty() && old.id.is_empty();
        let grew = tale.scenes.len() > old.scenes.len();
        let shrank = tale.scenes.len() < old.scenes.len();
        let changed = (&tale.state, &tale.step, &tale.title, &tale.trouble) != (&old.state, &old.step, &old.title, &old.trouble);
        let at_end = self.story.pos == old.last();
        if let Card::Die { fell, .. } = &mut self.story.card {
            let taken = tale.pending.clone().or_else(|| tale.scenes.len().checked_sub(2).and_then(|i| tale.scenes[i].taken.clone()));
            match taken.and_then(|t| t.roll) {
                Some(roll) if fell.is_none() => *fell = Some((roll, Instant::now())),
                None if !tale.waiting() => self.story.card = Card::None,
                _ => {}
            }
        }
        let title_page = self.story.pos == 0;
        self.story.tale = Some(tale);
        let last = self.story.tale.as_ref().map(|t| t.last()).unwrap_or(0);
        if self.story.page != StoryPage::Tale {
            return false;
        }
        if first {
            // Straight to the page the reader was on.
            self.story.pos = last.saturating_sub(1);
        } else if shrank {
            self.story.pos = last;
        }
        let die = matches!(self.story.card, Card::Die { .. });
        if grew && at_end && !title_page && !first && !die {
            self.story_wipe();
            self.story.pos = last - 1;
        }
        self.story.pos = self.story.pos.min(last);
        if !here || die {
            return false;
        }
        if first || shrank || (grew && self.story.pos % 2 == 1) {
            self.story_want_pictures();
            self.render(display, Waveform::Gc16Full);
        } else if changed || grew {
            self.render(display, Waveform::Du);
        } else {
            return false;
        }
        true
    }

    /// Moves the die on, shows how it fell, and turns the page after that.
    fn story_tumble(&mut self, display: &mut Display) -> bool {
        let seed = self.story.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let Card::Die { since, last, face, fell } = &mut self.story.card else { return false };
        let now = Instant::now();
        let landed = fell.as_ref().map(|(roll, _)| roll.die).filter(|_| now - *since >= TUMBLE_LEAST);
        match landed {
            None if now - *last < TUMBLE_STEP => return false,
            None => {
                *last = now;
                *face = 1 + ((seed >> 16) % 20) as i32;
                self.story.dice = seed;
                self.draw_story_card(&mut display.canvas);
                display.flush(die_card(), Waveform::A2);
            }
            Some(die) if *face != -die => {
                // Below zero: it lies still.
                *face = -die;
                if let Some((_, at)) = fell {
                    *at = now;
                }
                self.draw_story_card(&mut display.canvas);
                display.flush(die_card(), Waveform::Gl16);
            }
            Some(_) => {
                if fell.as_ref().is_some_and(|(_, at)| now - *at < SHOW_THROW) {
                    return false;
                }
                self.story_after_die(display);
            }
        }
        true
    }

    fn story_after_die(&mut self, display: &mut Display) {
        self.story.card = Card::None;
        let Some(tale) = self.story.tale.as_ref() else { return };
        if tale.waiting() {
            self.render(display, Waveform::Du);
        } else {
            self.story.pos = tale.last().saturating_sub(1);
            self.story_wipe();
            self.story_want_pictures();
            self.render(display, Waveform::Gc16Full);
        }
    }

    // ---- pen and hand --------------------------------------------------------------------------

    pub(super) fn story_pen_down(&mut self, x: i32, y: i32, pressure: f32, end: PenTool, display: &mut Display) {
        let tool = if matches!(end, PenTool::Eraser) { Tool::Eraser } else { Tool::Ink };
        let at = self.story.sheet_at;
        if self.story.sheet.is_blank() && tool != Tool::Eraser {
            let hint = Rect::new(at.x + 8, at.y + at.h / 2 - 60, at.w - 16, 120);
            display.canvas.fill_rect(hint, WHITE);
            display.flush(hint, Waveform::Du);
        }
        self.story.rested = None;
        self.story.pen_on = true;
        let area = self.story.pen.down(tool, if tool == Tool::Eraser { 2 } else { 1 }, x - at.x, y - at.y, feel(pressure));
        self.story_show_stroke(area, display);
    }

    pub(super) fn story_pen_move(&mut self, x: i32, y: i32, pressure: f32, display: &mut Display) {
        if self.story.pen_on {
            let at = self.story.sheet_at;
            let area = self.story.pen.go(x - at.x, y - at.y, feel(pressure));
            self.story_show_stroke(area, display);
        }
    }

    pub(super) fn story_pen_up(&mut self, display: &mut Display) {
        if !std::mem::take(&mut self.story.pen_on) {
            return;
        }
        let area = self.story.pen.tail();
        self.story_show_stroke(area, display);
        self.flush_pending_pen(display);
        self.story.pen.up(&mut self.story.sheet);
        self.story.rested = Some(Instant::now());
    }

    fn story_show_stroke(&mut self, area: Option<Rect>, display: &mut Display) {
        let Some(area) = area else { return };
        let at = self.story.sheet_at;
        self.story.pen.paint_live(&mut display.canvas, at.x, at.y, area, &self.story.sheet, None);
        let area = Rect::new(area.x + at.x, area.y + at.y, area.w, area.h);
        self.pending_pen_dirty = Some(join(self.pending_pen_dirty, area));
        self.story.fresh = Some(join(self.story.fresh, area));
    }

    pub(super) fn story_swipe(&mut self, dx: i32, display: &mut Display) {
        if dx.abs() < 70 || self.story.card != Card::None {
            return;
        }
        let step = if dx < 0 { 1 } else { -1 };
        let key = if self.story.page == StoryPage::Tale { StoryKey::Turn(step) } else { StoryKey::More(step) };
        self.story_key(key, display);
    }

    /// A tap beside the keys turns the page, as in any book.
    pub(super) fn story_tap(&mut self, x: i32, y: i32, display: &mut Display) {
        if matches!(self.story.card, Card::Die { .. }) {
            if let Card::Die { fell: Some((_, at)), face, .. } = &mut self.story.card {
                if *face < 0 {
                    *at = Instant::now() - SHOW_THROW;
                }
            }
            return;
        }
        if self.story.page != StoryPage::Tale || self.story.card != Card::None || y < HEAD_H || self.canvas_rect.contains(x, y) {
            return;
        }
        let step = if x < display.width() / 4 { -1 } else { 1 };
        self.story_key(StoryKey::Turn(step), display);
    }

    // ---- keys ----------------------------------------------------------------------------------

    pub(super) fn story_key(&mut self, key: StoryKey, display: &mut Display) {
        match key {
            StoryKey::Games => {
                self.screen = Screen::GamesHub;
                self.render(display, Waveform::Gc16Full);
            }
            StoryKey::Shelf => {
                self.story_to_shelf();
                self.render(display, Waveform::Gc16Full);
            }
            StoryKey::New => {
                self.story.page = StoryPage::New;
                self.story.tale = None;
                self.story.making.wish.clear();
                self.story_wipe();
                self.render(display, Waveform::Gc16Full);
            }
            StoryKey::Open(i) => {
                let Some(id) = self.story.shelf.as_ref().and_then(|s| s.stories.get(i)).map(|s| s.id.clone()) else { return };
                self.story_open(&id);
                self.render(display, Waveform::Du);
            }
            StoryKey::PutAway(i) => {
                let Some(story) = self.story.shelf.as_ref().and_then(|s| s.stories.get(i)) else { return };
                self.story.card = Card::PutAway { id: story.id.clone(), title: story.title.clone() };
                self.render(display, Waveform::Du);
            }
            StoryKey::More(step) => self.story_more(step, display),
            StoryKey::Genre(i) => {
                (self.story.making.genre, self.story.making.world) = (i, None);
                self.render(display, Waveform::Du);
            }
            StoryKey::World(i) => {
                self.story.making.world = if self.story.making.world == Some(i) { None } else { Some(i) };
                self.render(display, Waveform::Du);
            }
            StoryKey::Length(i) => {
                self.story.making.length = i;
                self.render(display, Waveform::Du);
            }
            StoryKey::Dice => {
                self.story.making.dice = !self.story.making.dice;
                self.render(display, Waveform::Du);
            }
            StoryKey::Hero => {
                let now = self.story.making.hero.clone();
                self.keyboard = Some((OnScreenKeyboard::new("Your name in the story", "Leave it empty to be somebody new every time", "Take it", &now), KeyboardTarget::StoryHero));
                self.render(display, Waveform::Du);
            }
            StoryKey::Type => {
                let (title, hint) = if self.story.page == StoryPage::New { ("Anything you want in it?", "A place, a person, a thing, a first sentence", ) } else { ("What do you do?", "Say what you do, in a few words") };
                let now = if self.story.page == StoryPage::New { self.story.making.wish.clone() } else { String::new() };
                self.keyboard = Some((OnScreenKeyboard::new(title, hint, "Take it", &now), KeyboardTarget::StoryWords));
                self.render(display, Waveform::Du);
            }
            StoryKey::ClearInk => {
                self.story_wipe();
                self.story.making.wish.clear();
                self.render(display, Waveform::Gl16);
            }
            StoryKey::Begin => self.story_begin(display),
            StoryKey::Do => match self.story_ink() {
                Some(ink) => self.story_act(json!({ "inkDataUrl": ink }), false, display),
                None => {
                    self.set_toast("Write or draw what you do first.");
                    self.render(display, Waveform::Du);
                }
            },
            StoryKey::Choose(i) => {
                let Some(tale) = self.story.tale.as_ref() else { return };
                let n = self.story.pos.div_ceil(2);
                if self.story.pos < tale.last() {
                    self.story.card = Card::GoBack { n, choice: Some(i) };
                    self.render(display, Waveform::Du);
                    return;
                }
                if tale.state == "open" && !self.story.sent {
                    let risky = tale.scenes.last().and_then(|s| s.choices.get(i)).is_some_and(|c| c.risky);
                    self.story_act(json!({ "index": i }), risky, display);
                }
            }
            StoryKey::Turn(step) => {
                let Some(last) = self.story.tale.as_ref().map(|t| t.last()) else { return };
                let to = (self.story.pos as i32 + step).clamp(0, last as i32) as usize;
                if to != self.story.pos {
                    self.story.pos = to;
                    self.story.failed.clear();
                    self.story_want_pictures();
                    // A flash clears the picture away; the second leaf has none and stays calm.
                    self.render(display, if to % 2 == 1 || to == 0 { Waveform::Gc16Full } else { Waveform::Gl16 });
                }
            }
            StoryKey::Journal | StoryKey::Pages => {
                self.story.to_pages = key == StoryKey::Pages;
                let Some(id) = self.story.tale.as_ref().map(|t| t.id.clone()) else { return };
                self.story.page = StoryPage::Journal;
                (self.story.journal, self.story.journal_from) = (None, 0);
                self.story.asking = true;
                self.story_get(format!("/api/story/journal?id={id}"), StoryMsg::Journal);
                self.render(display, Waveform::Gl16);
            }
            StoryKey::Back => {
                self.story.page = if self.story.tale.is_some() { StoryPage::Tale } else { StoryPage::Shelf };
                self.render(display, Waveform::Gc16Full);
            }
            StoryKey::GoTo(n) => {
                self.story.page = StoryPage::Tale;
                self.story.pos = n * 2 - 1;
                self.story_want_pictures();
                self.render(display, Waveform::Gc16Full);
            }
            StoryKey::Again | StoryKey::Else => {
                let Some(id) = self.story.tale.as_ref().map(|t| t.id.clone()) else { return };
                self.story_send("/api/story/retry", json!({ "id": id, "drop": key == StoryKey::Else }));
                self.render(display, Waveform::Du);
            }
            StoryKey::CardNo => {
                self.story.card = Card::None;
                self.render(display, Waveform::Du);
            }
            StoryKey::CardYes => self.story_card_yes(display),
        }
    }

    fn story_open(&mut self, id: &str) {
        self.story.page = StoryPage::Tale;
        self.story.pos = 0;
        self.story.card = Card::None;
        self.story.journal = None;
        // Without a number the answer counts as the first one.
        self.story.tale = Some(Tale { state: "opening".to_string(), ..Tale::default() });
        self.story_wipe();
        self.story.asking = true;
        self.story_get(format!("/api/story/get?id={id}"), StoryMsg::Tale);
    }

    fn story_more(&mut self, step: i32, display: &mut Display) {
        let was = (self.story.shelf_from, self.story.journal_from);
        match self.story.page {
            StoryPage::Shelf => {
                let count = self.story.shelf.as_ref().map(|s| s.stories.len()).unwrap_or(0);
                let pages = count.div_ceil(COVERS_A_PAGE).max(1) as i32;
                self.story.shelf_from = ((self.story.shelf_from / COVERS_A_PAGE) as i32 + step).clamp(0, pages - 1) as usize * COVERS_A_PAGE;
            }
            StoryPage::Journal => {
                let pages = self.journal_pages().len().max(1) as i32;
                self.story.journal_from = (self.story.journal_from as i32 + step).clamp(0, pages - 1) as usize;
            }
            _ => return,
        }
        if was != (self.story.shelf_from, self.story.journal_from) {
            self.story_want_pictures();
            self.render(display, Waveform::Gl16);
        }
    }

    fn story_begin(&mut self, display: &mut Display) {
        if self.story.sent {
            return;
        }
        let Some(shelf) = self.story.shelf.as_ref() else { return };
        let m = &self.story.making;
        let length = ["short", "medium", "long"][m.length.min(2)];
        let mut body = json!({
            "genre": shelf.genres.get(m.genre).map(|g| g.id.as_str()).unwrap_or(""),
            "world": m.world.and_then(|i| shelf.worlds.get(i)).map(|w| w.id.as_str()).unwrap_or(""),
            "length": length, "hero": m.hero, "wish": m.wish, "dice": m.dice
        });
        if let Some(ink) = self.story_ink().filter(|_| m.wish.is_empty()) {
            body["inkDataUrl"] = json!(ink);
        }
        self.story.page = StoryPage::Tale;
        self.story.pos = 0;
        self.story.tale = Some(Tale { state: "planning".to_string(), step: "world".to_string(), ..Tale::default() });
        self.story_wipe();
        self.story_send("/api/story/new", body);
        self.render(display, Waveform::Gc16Full);
    }

    /// The reader does something on the newest page.
    fn story_act(&mut self, mut what: Value, risky: bool, display: &mut Display) {
        let Some(tale) = self.story.tale.as_mut() else { return };
        if self.story.sent || tale.state != "open" {
            return;
        }
        what["id"] = json!(tale.id);
        what["page"] = json!(tale.scenes.len());
        tale.pending = Some(Taken { how: "sent".to_string(), index: what["index"].as_i64().unwrap_or(-1) as i32, ..Taken::default() });
        tale.state = "writing".to_string();
        if risky {
            let now = Instant::now();
            self.story.card = Card::Die { since: now, last: now - TUMBLE_STEP, face: 20, fell: None };
        }
        self.story_send("/api/story/choose", what);
        self.render(display, Waveform::Du);
    }

    pub(super) fn story_words(&mut self, text: &str, display: &mut Display) {
        let words = text.trim().to_string();
        if self.story.page == StoryPage::New {
            self.story.making.wish = words;
        } else if !words.is_empty() {
            return self.story_act(json!({ "words": words }), false, display);
        }
        self.render(display, Waveform::Gc16Full);
    }

    pub(super) fn story_hero(&mut self, text: &str, display: &mut Display) {
        self.story.making.hero = text.trim().chars().take(30).collect();
        self.render(display, Waveform::Gc16Full);
    }

    fn story_card_yes(&mut self, display: &mut Display) {
        match std::mem::take(&mut self.story.card) {
            Card::PutAway { id, .. } => {
                if let Some(shelf) = self.story.shelf.as_mut() {
                    shelf.stories.retain(|s| s.id != id);
                }
                self.story.asking = true;
                self.story_ask(move |bridge, cfg| {
                    let gone = bridge.story_call(cfg, "POST", "/api/story/remove", Some(json!({ "id": id })), 60);
                    StoryMsg::Shelf(gone.and_then(|_| bridge.story_call(cfg, "GET", "/api/story/shelf", None, 25)).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string())))
                });
            }
            Card::GoBack { n, choice } => {
                let Some(id) = self.story.tale.as_ref().map(|t| t.id.clone()) else { return };
                self.story_wipe();
                self.story.sent = true;
                self.story_ask(move |bridge, cfg| {
                    let mut told = bridge.story_call(cfg, "POST", "/api/story/back", Some(json!({ "id": id, "page": n })), 30);
                    if let (Ok(_), Some(index)) = (&told, choice) {
                        told = bridge.story_call(cfg, "POST", "/api/story/choose", Some(json!({ "id": id, "page": n, "index": index })), 30);
                    }
                    StoryMsg::Tale(told.and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string())))
                });
                // The answer has fewer pages than before; it is taken as a new beginning.
                if let Some(tale) = self.story.tale.as_mut() {
                    tale.id.clear();
                    tale.scenes.clear();
                    tale.state = "opening".to_string();
                }
                self.story.pos = 0;
            }
            _ => {}
        }
        self.render(display, Waveform::Du);
    }

    // ---- drawing -------------------------------------------------------------------------------

    pub(super) fn draw_story(&mut self, canvas: &mut Canvas, w: i32, _h: i32) {
        self.canvas_rect = Rect::new(0, 0, 0, 0);
        match self.story.page {
            StoryPage::Shelf => self.draw_story_shelf(canvas, w),
            StoryPage::New => self.draw_story_new(canvas, w),
            StoryPage::Tale if self.story.pos == 0 => self.draw_story_title(canvas, w),
            StoryPage::Tale => self.draw_story_leaf(canvas, w),
            StoryPage::Journal => self.draw_story_journal(canvas, w),
        }
        if self.story.card != Card::None {
            // Behind a card nothing can be tapped.
            self.buttons.clear();
            self.canvas_rect = Rect::new(0, 0, 0, 0);
            self.draw_story_card(canvas);
        }
    }

    fn story_button(&mut self, canvas: &mut Canvas, r: Rect, label: &str, dark: bool, key: StoryKey) {
        self.draw_key(canvas, r, label, 34.0, dark);
        self.buttons.push(HitButton { rect: r, action: BtnAction::Story(key) });
    }

    fn book_centered(&self, canvas: &mut Canvas, cx: i32, y: i32, text: &str, size: f32, style: u8, color: u8) {
        let w = self.fonts.measure_book(text, size, style);
        self.fonts.draw_book(canvas, cx - w / 2, y, text, size, style, color);
    }

    /// Centred lines of the book face. Returns the y below them.
    #[allow(clippy::too_many_arguments)]
    fn book_block(&self, canvas: &mut Canvas, cx: i32, mut y: i32, text: &str, size: f32, style: u8, wide: i32, most: usize) -> i32 {
        let lines = set_lines(&self.fonts, &typeset(text), size, style, wide, (0, 0));
        let cut = lines.len() > most;
        for (i, line) in lines.iter().take(most).enumerate() {
            let mut words = line.words.join(" ");
            if cut && i + 1 == most {
                words = format!("{}…", words.trim_end_matches(|c: char| !c.is_alphanumeric()));
            }
            self.book_centered(canvas, cx, y, &words, size, style, BLACK);
            y += (size * 1.36) as i32;
        }
        y
    }

    /// A small ornament between two parts of a page.
    fn draw_rule(&self, canvas: &mut Canvas, cx: i32, y: i32, half: i32) {
        canvas.fill_rect(Rect::new(cx - half, y, half - 26, 2), DARK_GRAY);
        canvas.fill_rect(Rect::new(cx + 26, y, half - 26, 2), DARK_GRAY);
        canvas.fill_poly(&[(cx, y - 11), (cx + 12, y + 1), (cx, y + 13), (cx - 12, y + 1)], BLACK);
    }

    fn draw_story_shelf(&mut self, canvas: &mut Canvas, w: i32) {
        let count = self.story.shelf.as_ref().map(|s| s.stories.len());
        let under = match count {
            _ if self.cfg.air_gap => "AIR-GAP IS ON".to_string(),
            None => "OPENING THE SHELF".to_string(),
            Some(0) => "NO STORY YET".to_string(),
            Some(1) => "1 STORY".to_string(),
            Some(n) => format!("{n} STORIES"),
        };
        self.draw_header(canvas, w, Some(("Games", BtnAction::Story(StoryKey::Games))), "Story Adventure", &under, None);
        if count.is_some() && !self.cfg.air_gap {
            self.story_button(canvas, Rect::new(w - 300, 22, 272, 82), "New story", true, StoryKey::New);
        }
        if self.cfg.air_gap {
            self.book_block(canvas, w / 2, 700, "Stories are told by the model on your computer. Turn Air-Gap off to go on reading.", 52.0, BOOK_ITALIC, 1100, 4);
            return;
        }
        if count.unwrap_or(0) == 0 {
            if count.is_some() && !self.story.asking {
                self.draw_rule(canvas, w / 2, 620, 300);
                self.book_centered(canvas, w / 2, 700, "A book that listens.", 92.0, BOOK, BLACK);
                let y = self.book_block(canvas, w / 2, 850, "Choose what kind of story it is. Modesty makes up the world, the people and a secret, and tells it page by page. You decide what happens: tap a choice, or write or draw something of your own.", 52.0, BOOK_ITALIC, 1240, 8);
                self.story_button(canvas, Rect::new(w / 2 - 300, y + 70, 600, 128), "Begin the first story", true, StoryKey::New);
            }
            return;
        }
        let from = self.story.shelf_from;
        let shown: Vec<OnShelf> = self.story.shelf.iter().flat_map(|s| s.stories.iter().skip(from).take(COVERS_A_PAGE).cloned()).collect();
        for (i, story) in shown.iter().enumerate() {
            let (col, row) = ((i % 3) as i32, (i / 3) as i32);
            let at = Rect::new(LEFT + col * 590, 190 + row * 1060, COVER.0 as i32, COVER.1 as i32);
            canvas.fill_rect(Rect::new(at.x + 9, at.y + 11, at.w, at.h), MID_GRAY);
            match self.story.pictures.get(&format!("small:{}", story.id)) {
                Some(cover) => canvas.put(cover, at.x, at.y),
                None => canvas.fill_rect(at, WHITE),
            }
            canvas.stroke_rect(at, 3, BLACK);
            let title = if story.title.is_empty() { "A new story" } else { story.title.as_str() };
            let mut y = at.y + at.h + 28;
            for line in set_lines(&self.fonts, &typeset(title), 50.0, BOOK_BOLD, at.w, (0, 0)).iter().take(2) {
                self.fonts.draw_book(canvas, at.x, y, &line.words.join(" "), 50.0, BOOK_BOLD, BLACK);
                y += 58;
            }
            let state = match story.state.as_str() {
                "ended" => format!("The end: {}", story.ending),
                "planning" => "Being made".to_string(),
                "trouble" => "Waiting for you".to_string(),
                _ => format!("Page {} of about {}", story.page, story.length),
            };
            for line in set_lines(&self.fonts, &state, 38.0, BOOK_ITALIC, at.w - 100, (0, 0)).iter().take(2) {
                self.fonts.draw_book(canvas, at.x, y + 6, &line.words.join(" "), 38.0, BOOK_ITALIC, BLACK);
                y += 46;
            }
            self.fonts.draw_label(canvas, at.x, y + 14, &story.genre, 22.0, DARK_GRAY, Some(at.w - 100));
            let away = Rect::new(at.x + at.w - 84, at.y + at.h + 96, 84, 66);
            self.draw_key(canvas, away, "×", 40.0, false);
            self.buttons.push(HitButton { rect: grown(away, 10), action: BtnAction::Story(StoryKey::PutAway(from + i)) });
            self.buttons.push(HitButton { rect: Rect::new(at.x, at.y, at.w, 860), action: BtnAction::Story(StoryKey::Open(from + i)) });
        }
        let pages = count.unwrap_or(0).div_ceil(COVERS_A_PAGE);
        if pages > 1 {
            self.draw_story_pager(canvas, w, from / COVERS_A_PAGE, pages);
        }
    }

    fn draw_story_pager(&mut self, canvas: &mut Canvas, w: i32, at: usize, pages: usize) {
        self.fonts.draw_centered(canvas, w / 2, 2412, &format!("{} / {pages}", at + 1), 32.0, true, BLACK, None);
        if at > 0 {
            self.story_button(canvas, Rect::new(LEFT, FOOT_TOP, 260, 80), "Back", false, StoryKey::More(-1));
        }
        if at + 1 < pages {
            self.story_button(canvas, Rect::new(w - LEFT - 260, FOOT_TOP, 260, 80), "More", false, StoryKey::More(1));
        }
    }

    fn draw_story_new(&mut self, canvas: &mut Canvas, w: i32) {
        self.draw_header(canvas, w, Some(("Shelf", BtnAction::Story(StoryKey::Shelf))), "A new story", "WHAT SHALL IT BE", None);
        let (genres, worlds) = self.story.shelf.as_ref().map(|s| (s.genres.clone(), s.worlds.clone())).unwrap_or_default();
        let making = self.story.making.clone();
        let mut y = self.draw_section_label(canvas, LEFT, 172, WIDE, "What kind of story");
        for (i, genre) in genres.iter().take(8).enumerate() {
            let r = Rect::new(LEFT + (i % 4) as i32 * 426, y + (i / 4) as i32 * 166, 402, 148);
            let on = making.world.is_none() && making.genre == i;
            let face = self.draw_key_blank(canvas, r, on);
            let ink = if on { WHITE } else { BLACK };
            self.fonts.draw_text(canvas, face.x + 26, face.y + 20, &genre.label, 40.0, true, ink, Some(face.w - 40));
            for (k, line) in self.fonts.wrap_serif(&genre.blurb, 27.0, crate::font::SERIF_ITALIC, face.w - 48).iter().take(3).enumerate() {
                self.fonts.draw_serif(canvas, face.x + 26, face.y + 76 + k as i32 * 33, line, 27.0, crate::font::SERIF_ITALIC, if on { WHITE } else { DARK_GRAY }, Some(face.w - 40));
            }
            self.buttons.push(HitButton { rect: r, action: BtnAction::Story(StoryKey::Genre(i)) });
        }
        y += 344;
        if !worlds.is_empty() {
            y = self.draw_section_label(canvas, LEFT, y, WIDE, "Or in the world of one of your books");
            let across = worlds.len().min(4) as i32;
            let wide = (WIDE - (across - 1) * 24) / across;
            for (i, world) in worlds.iter().take(4).enumerate() {
                let r = Rect::new(LEFT + i as i32 * (wide + 24), y, wide, 116);
                let on = making.world == Some(i);
                let face = self.draw_key_blank(canvas, r, on);
                let lines = self.fonts.wrap_lines(&world.title, 30.0, true, face.w - 36);
                let top = face.y + face.h / 2 - lines.len().min(2) as i32 * 18 + 1;
                for (k, line) in lines.iter().take(2).enumerate() {
                    self.fonts.draw_centered(canvas, face.x + face.w / 2, top + 16 + k as i32 * 36, line, 30.0, true, if on { WHITE } else { BLACK }, Some(face.w - 20));
                }
                self.buttons.push(HitButton { rect: r, action: BtnAction::Story(StoryKey::World(i)) });
            }
            y += 156;
        }
        self.draw_section_label(canvas, LEFT, y, 760, "How long");
        self.draw_section_label(canvas, LEFT + 800, y, 400, "Dice");
        self.draw_section_label(canvas, LEFT + 1240, y, 440, "Who you are");
        y += 62;
        for (i, (label, pages)) in [("Short", "8 pages"), ("Medium", "14 pages"), ("Long", "22 pages")].into_iter().enumerate() {
            let r = Rect::new(LEFT + i as i32 * 256, y, 240, 116);
            let face = self.draw_key_blank(canvas, r, making.length == i);
            let ink = if making.length == i { WHITE } else { BLACK };
            self.fonts.draw_centered(canvas, face.x + face.w / 2, face.y + 40, label, 34.0, true, ink, None);
            self.fonts.draw_centered(canvas, face.x + face.w / 2, face.y + 80, pages, 25.0, false, ink, None);
            self.buttons.push(HitButton { rect: r, action: BtnAction::Story(StoryKey::Length(i)) });
        }
        let r = Rect::new(LEFT + 800, y, 400, 116);
        let face = self.draw_key_blank(canvas, r, false);
        draw_die(canvas, &self.fonts, face.x + 66, face.y + face.h / 2, 42, "");
        self.fonts.draw_text(canvas, face.x + 126, face.y + 16, if making.dice { "Dice decide" } else { "No dice" }, 32.0, true, BLACK, Some(260));
        self.fonts.draw_text(canvas, face.x + 126, face.y + 60, if making.dice { "when it is risky" } else { "only your choices" }, 25.0, false, DARK_GRAY, Some(260));
        self.buttons.push(HitButton { rect: r, action: BtnAction::Story(StoryKey::Dice) });
        let r = Rect::new(LEFT + 1240, y, 440, 116);
        let face = self.draw_key_blank(canvas, r, false);
        let name = if making.hero.is_empty() { "Somebody new" } else { making.hero.as_str() };
        self.fonts.draw_centered(canvas, face.x + face.w / 2, face.y + 40, name, 34.0, true, BLACK, Some(face.w - 30));
        self.fonts.draw_centered(canvas, face.x + face.w / 2, face.y + 80, "tap to choose a name", 25.0, false, DARK_GRAY, None);
        self.buttons.push(HitButton { rect: r, action: BtnAction::Story(StoryKey::Hero) });
        y += 158;
        self.draw_section_label(canvas, LEFT, y, WIDE - 470, "Anything you want in it? Leave it empty for a surprise");
        self.story_button(canvas, Rect::new(LEFT + WIDE - 440, y - 34, 210, 80), "Type", false, StoryKey::Type);
        self.story_button(canvas, Rect::new(LEFT + WIDE - 210, y - 34, 210, 80), "Clear", false, StoryKey::ClearInk);
        y += 66;
        self.draw_story_sheet(canvas, Rect::new(LEFT, y, WIDE, 2230 - y), if making.wish.is_empty() { "Write it or draw it here" } else { &making.wish });
        self.story_button(canvas, Rect::new(w / 2 - 330, 2276, 660, 132), "Begin", true, StoryKey::Begin);
    }

    /// The sheet with what was written on it, or a quiet hint while it is empty.
    fn draw_story_sheet(&mut self, canvas: &mut Canvas, at: Rect, hint: &str) {
        self.story_sheet(at);
        self.story.sheet.paint(canvas, at.x, at.y, Rect::new(0, 0, at.w, at.h), None);
        if self.story.sheet.is_blank() {
            let lines = set_lines(&self.fonts, &typeset(hint), 46.0, BOOK_ITALIC, at.w - 200, (0, 0));
            let top = at.y + at.h / 2 - 24 - lines.len().min(2) as i32 * 28 + 28;
            for (i, line) in lines.iter().take(2).enumerate() {
                self.book_centered(canvas, at.x + at.w / 2, top + i as i32 * 56, &line.words.join(" "), 46.0, BOOK_ITALIC, DARK_GRAY);
            }
        }
        canvas.stroke_rect(at, 3, BLACK);
    }

    fn story_header(&mut self, canvas: &mut Canvas, w: i32) {
        let Some(tale) = self.story.tale.clone() else { return };
        let title = if tale.title.is_empty() { "A new story".to_string() } else { typeset(&tale.title) };
        let under = match self.story.pos {
            0 => tale.genre.to_uppercase(),
            p => format!("PAGE {} OF ABOUT {}  ·  {}", p.div_ceil(2), tale.length.max(tale.scenes.len()), tale.genre.to_uppercase()),
        };
        let journal = (!tale.scenes.is_empty()).then_some(("Journal", BtnAction::Story(StoryKey::Journal)));
        self.draw_header(canvas, w, Some(("Shelf", BtnAction::Story(StoryKey::Shelf))), &title, &under, journal);
    }

    /// The title page. While the story is being made it says how far that is.
    fn draw_story_title(&mut self, canvas: &mut Canvas, w: i32) {
        self.story_header(canvas, w);
        let Some(tale) = self.story.tale.clone() else { return };
        if tale.state == "opening" {
            self.book_centered(canvas, w / 2, 1100, "Opening the book…", 60.0, BOOK_ITALIC, BLACK);
            return;
        }
        let cx = w / 2;
        let at = Rect::new(cx - BIG_COVER.0 as i32 / 2, 176, BIG_COVER.0 as i32, BIG_COVER.1 as i32);
        canvas.fill_rect(Rect::new(at.x + 12, at.y + 14, at.w, at.h), MID_GRAY);
        match self.story.pictures.get("cover") {
            Some(cover) => canvas.put(cover, at.x, at.y),
            None => {
                canvas.fill_rect(at, WHITE);
                canvas.stroke_rect(grown(at, -34), 2, DARK_GRAY);
                canvas.stroke_rect(grown(at, -46), 5, BLACK);
                self.draw_rule(canvas, cx, at.y + at.h / 2, 190);
            }
        }
        canvas.stroke_rect(at, 3, BLACK);
        let mut y = at.y + at.h + 62;
        if !tale.title.is_empty() {
            y = self.book_block(canvas, cx, y, &tale.title, 98.0, BOOK, WIDE, 2) + 6;
            y = self.book_block(canvas, cx, y, &tale.premise, 47.0, BOOK_ITALIC, 1420, 5) + 26;
            if let Some(hero) = &tale.hero {
                self.draw_rule(canvas, cx, y, 200);
                y = self.book_block(canvas, cx, y + 34, &format!("You are {}. You are good at {}.", hero.name, lower_first(&hero.talent)), 44.0, BOOK, 1500, 2);
            }
        }
        if tale.state == "trouble" {
            self.draw_story_trouble(canvas, y.max(1900));
        } else if tale.scenes.is_empty() {
            let steps = [("world", "Thinking up a world"), ("secret", "Hiding a secret in it"), ("book", "Writing down the people and places"), ("page", "Telling the first page")];
            let now = steps.iter().position(|(id, _)| *id == tale.step).unwrap_or(0);
            let top = (y + 40).max(if tale.title.is_empty() { 1420 } else { 0 }).min(2440 - 4 * 62);
            for (i, (_, label)) in steps.iter().enumerate() {
                let y = top + i as i32 * 62;
                let mark = Rect::new(cx - 420, y + 8, 30, 30);
                canvas.fill_rect(mark, if i < now { BLACK } else { WHITE });
                canvas.stroke_rect(mark, 3, BLACK);
                if i == now {
                    canvas.fill_rect(grown(mark, -9), BLACK);
                }
                self.fonts.draw_book(canvas, cx - 360, y, label, 44.0, if i == now { BOOK_BOLD } else { BOOK }, if i > now { DARK_GRAY } else { BLACK });
            }
        } else {
            self.story_button(canvas, Rect::new(cx - 330, 2290, 660, 128), "Open the book", true, StoryKey::Turn(1));
        }
    }

    fn draw_story_leaf(&mut self, canvas: &mut Canvas, w: i32) {
        self.story_header(canvas, w);
        let Some(tale) = self.story.tale.clone() else { return };
        let i = (self.story.pos - 1) / 2;
        let Some(scene) = tale.scenes.get(i) else { return };
        let roll = i.checked_sub(1).and_then(|b| tale.scenes[b].taken.as_ref()).and_then(|t| t.roll.clone());
        let top = PROSE_TOP + if roll.is_some() { 74 } else { 0 };
        let (first, rest, big) = leaves(&self.fonts, scene, ((PROSE_BOTTOM - top) / LINE) as usize);
        if self.story.pos % 2 == 1 {
            self.draw_story_first(canvas, w, scene, &first, big, roll, top);
        } else {
            self.draw_story_second(canvas, w, &tale, scene, &rest, i + 1 == tale.scenes.len());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_story_first(&mut self, canvas: &mut Canvas, w: i32, scene: &Scene, lines: &[Line], big: Option<char>, roll: Option<Roll>, top: i32) {
        let at = Rect::new(LEFT, PICTURE_TOP, WIDE, PICTURE_H);
        match self.story.pictures.get(&scene.picture_id) {
            Some(picture) => canvas.put(picture, at.x, at.y),
            None => {
                canvas.fill_rect(at, LIGHT_BG);
                let word = if scene.picture == "failed" || self.story.failed.contains(&scene.picture_id) { "This page has no picture." } else { "The picture is being drawn…" };
                self.book_centered(canvas, w / 2, at.y + at.h / 2 - 30, word, 46.0, BOOK_ITALIC, DARK_GRAY);
            }
        }
        canvas.stroke_rect(at, 3, BLACK);
        let mut y = PICTURE_TOP + PICTURE_H + 36;
        if let Some(roll) = roll {
            let line = throw_line(&roll);
            let wide = self.fonts.measure_book(&line, 42.0, BOOK_ITALIC) + 74;
            draw_die(canvas, &self.fonts, w / 2 - wide / 2 + 28, y + 24, 30, "");
            self.fonts.draw_book(canvas, w / 2 - wide / 2 + 74, y, &line, 42.0, BOOK_ITALIC, BLACK);
            y += 74;
        }
        self.book_centered(canvas, w / 2, y, &typeset(&scene.title), 72.0, BOOK_BOLD, BLACK);
        if let Some(cap) = big {
            self.fonts.draw_book(canvas, LEFT, top - 28, &cap.to_string(), CAP, BOOK, BLACK);
        }
        for (i, line) in lines.iter().enumerate() {
            draw_line(&self.fonts, canvas, LEFT, top + i as i32 * LINE, line, TEXT, BOOK);
        }
        self.book_centered(canvas, w / 2, FOOT_TOP + 22, &format!("{}", scene.n), 42.0, BOOK, BLACK);
        let turn = Rect::new(w - LEFT - 300, FOOT_TOP, 300, 82);
        self.story_button(canvas, turn, "Turn the page", false, StoryKey::Turn(1));
    }

    fn draw_story_second(&mut self, canvas: &mut Canvas, w: i32, tale: &Tale, scene: &Scene, lines: &[Line], newest: bool) {
        for (i, line) in lines.iter().enumerate() {
            draw_line(&self.fonts, canvas, LEFT, SECOND_TOP + i as i32 * LINE, line, TEXT, BOOK);
        }
        let mut y = SECOND_TOP + lines.len() as i32 * LINE + 34;
        if let Some(ending) = &scene.ending {
            return self.draw_story_ending(canvas, w, tale, ending, y);
        }
        self.draw_rule(canvas, w / 2, y, 420);
        y += 40;
        let done = if newest { tale.pending.as_ref() } else { scene.taken.as_ref() };
        for (i, choice) in scene.choices.iter().enumerate() {
            let r = Rect::new(LEFT, y, WIDE, 122);
            let on = done.is_some_and(|t| t.index == i as i32);
            let face = self.draw_key_blank(canvas, r, on);
            let ink = if on { WHITE } else { BLACK };
            let lines = self.fonts.wrap_lines(&choice.text, 38.0, true, face.w - 270);
            let top = face.y + face.h / 2 - lines.len().min(2) as i32 * 23 + 2;
            for (k, line) in lines.iter().take(2).enumerate() {
                self.fonts.draw_text(canvas, face.x + 38, top + k as i32 * 46, line, 38.0, true, ink, Some(face.w - 250));
            }
            if choice.risky {
                draw_die(canvas, &self.fonts, face.x + face.w - 66, face.y + face.h / 2, 38, "");
                if choice.talent {
                    self.fonts.draw_text(canvas, face.x + face.w - 170, face.y + face.h / 2 - 20, "+3", 36.0, true, ink, None);
                }
            }
            if done.is_none() || !newest {
                self.buttons.push(HitButton { rect: r, action: BtnAction::Story(StoryKey::Choose(i)) });
            }
            y += 140;
        }
        y += 26;
        if !newest {
            let own = scene.taken.as_ref().filter(|t| t.index < 0);
            if let Some(taken) = own {
                let text = if taken.how == "drew" { format!("You drew {}.", taken.text) } else { format!("“{}”", taken.text) };
                y = self.book_block(canvas, w / 2, y + 20, &text, 52.0, BOOK_ITALIC, 1400, 4) + 30;
            }
            self.book_block(canvas, w / 2, y + 20, "This is behind you already. Tap another choice to go back to this page and see what would have happened.", 42.0, BOOK_ITALIC, 1200, 3);
            self.story_button(canvas, Rect::new(w - LEFT - 300, FOOT_TOP, 300, 82), "Turn the page", false, StoryKey::Turn(1));
        } else if tale.state == "trouble" {
            self.draw_story_trouble(canvas, y + 20);
        } else if tale.state == "writing" {
            let text = match tale.pending.as_ref() {
                Some(t) if t.how == "wrote" => format!("“{}”", t.text),
                Some(t) if t.how == "drew" => format!("You drew {}.", t.text),
                _ => String::new(),
            };
            if !text.is_empty() {
                y = self.book_block(canvas, w / 2, y + 20, &text, 52.0, BOOK_ITALIC, 1400, 4) + 20;
            }
            self.book_centered(canvas, w / 2, y + 40, "The next page is being written…", 48.0, BOOK_ITALIC, BLACK);
        } else {
            self.draw_section_label(canvas, LEFT, y + 34, WIDE - 740, "Or write or draw what you do");
            self.story_button(canvas, Rect::new(LEFT + WIDE - 710, y, 190, 80), "Type", false, StoryKey::Type);
            self.story_button(canvas, Rect::new(LEFT + WIDE - 500, y, 190, 80), "Clear", false, StoryKey::ClearInk);
            self.story_button(canvas, Rect::new(LEFT + WIDE - 290, y, 290, 80), "Do this", true, StoryKey::Do);
            let top = y + 100;
            let carrying = scene.carrying.join(", ");
            let bottom = if carrying.is_empty() { 2440 } else { 2384 };
            self.draw_story_sheet(canvas, Rect::new(LEFT, top, WIDE, bottom - top), "Anything goes: open the window, shout, draw a ladder");
            if !carrying.is_empty() {
                self.fonts.draw_book(canvas, LEFT, 2404, &format!("You carry: {}", clip(&typeset(&carrying), 90)), 40.0, BOOK_ITALIC, BLACK);
            }
        }
    }

    fn draw_story_trouble(&mut self, canvas: &mut Canvas, y: i32) {
        let Some(tale) = self.story.tale.clone() else { return };
        let cx = canvas.width as i32 / 2;
        let y = self.book_block(canvas, cx, y, &format!("{}.", tale.trouble.trim_end_matches('.')), 48.0, BOOK_ITALIC, 1300, 3) + 34;
        if tale.pending.as_ref().is_some_and(|t| t.how != "chose") {
            self.story_button(canvas, Rect::new(cx - 460, y, 440, 116), "Try again", true, StoryKey::Again);
            self.story_button(canvas, Rect::new(cx + 20, y, 440, 116), "Do something else", false, StoryKey::Else);
        } else {
            self.story_button(canvas, Rect::new(cx - 220, y, 440, 116), "Try again", true, StoryKey::Again);
        }
    }

    fn draw_story_ending(&mut self, canvas: &mut Canvas, w: i32, tale: &Tale, ending: &Ending, y: i32) {
        let cx = w / 2;
        self.draw_rule(canvas, cx, y + 10, 420);
        let kind = match ending.kind.as_str() {
            "good" => "A good ending",
            "bad" => "A bad ending",
            _ => "A bitter ending",
        };
        // What is left of the page stands above and below, two parts to three.
        let mut y = y + 86 + ((2440 - 1000 - y) * 2 / 5).max(0);
        let label = self.fonts.measure_label(kind, 27.0);
        self.fonts.draw_label(canvas, cx - label / 2, y, kind, 27.0, DARK_GRAY, None);
        y = self.book_block(canvas, cx, y + 60, &ending.name, 104.0, BOOK, WIDE, 2) + 20;
        y = self.book_block(canvas, cx, y, &ending.note, 48.0, BOOK_ITALIC, 1360, 7) + 50;
        // One lantern for every ending there is, lit for the ones the reader has seen.
        let all = tale.endings_in_all.max(tale.endings.len()).max(1) as i32;
        for i in 0..all {
            let x = cx - (all - 1) * 45 + i * 90;
            canvas.fill_circle(x, y + 24, 26, BLACK);
            if i as usize >= tale.endings.len() {
                canvas.fill_circle(x, y + 24, 22, WHITE);
            }
        }
        let found = tale.endings.len();
        let line = if found as i32 >= all { "You have found every ending.".to_string() } else { format!("You have found {found} of {all} endings.") };
        self.book_centered(canvas, cx, y + 74, &line, 44.0, BOOK, BLACK);
        let y = (y + 176).min(2300);
        self.story_button(canvas, Rect::new(LEFT, y, 540, 124), "Choose differently", true, StoryKey::Pages);
        self.story_button(canvas, Rect::new(LEFT + 570, y, 540, 124), "A new story", false, StoryKey::New);
        self.story_button(canvas, Rect::new(LEFT + 1140, y, 540, 124), "Back to the shelf", false, StoryKey::Shelf);
    }

    fn draw_story_card(&mut self, canvas: &mut Canvas) {
        let card = self.story.card.clone();
        let frame = |canvas: &mut Canvas, r: Rect| {
            canvas.fill_rounded_rect(r, 18, WHITE, Some((5, BLACK)));
        };
        let (cx, top) = (canvas.width as i32 / 2, die_card().y);
        match card {
            Card::None => {}
            Card::Die { face, fell, .. } => {
                frame(canvas, die_card());
                draw_die(canvas, &self.fonts, cx, top + 250, 180, &face.abs().to_string());
                match fell.filter(|_| face < 0) {
                    Some((roll, _)) => {
                        if roll.bonus > 0 {
                            self.fonts.draw_text(canvas, cx + 210, top + 218, &format!("+{} = {}", roll.bonus, roll.total), 56.0, true, BLACK, None);
                        }
                        self.book_centered(canvas, cx, top + 482, word_of(&roll), 66.0, BOOK, BLACK);
                    }
                    None => self.book_centered(canvas, cx, top + 482, "The die is rolling…", 56.0, BOOK_ITALIC, BLACK),
                }
            }
            Card::PutAway { title, .. } => {
                let r = Rect::new(cx - 620, top, 1240, 520);
                frame(canvas, r);
                let title = if title.is_empty() { "this story".to_string() } else { format!("“{}”", typeset(&title)) };
                self.book_block(canvas, cx, top + 70, &format!("Put {title} away?"), 62.0, BOOK, 1120, 2);
                self.book_block(canvas, cx, top + 250, "It leaves the shelf. Your computer keeps it in a folder of its own.", 42.0, BOOK_ITALIC, 1100, 2);
                self.story_button(canvas, Rect::new(cx - 520, top + 360, 500, 112), "Put it away", true, StoryKey::CardYes);
                self.story_button(canvas, Rect::new(cx + 20, top + 360, 500, 112), "Keep it", false, StoryKey::CardNo);
            }
            Card::GoBack { n, choice } => {
                let r = Rect::new(cx - 620, top, 1240, 560);
                frame(canvas, r);
                self.book_centered(canvas, cx, top + 60, &format!("Go back to page {n}?"), 62.0, BOOK, BLACK);
                let text = choice.and_then(|i| self.story.tale.as_ref()?.scenes.get(n - 1)?.choices.get(i).map(|c| c.text.clone()));
                let line = text.map(|t| format!("You will then: {}.", lower_first(t.trim_end_matches('.')))).unwrap_or_default();
                self.book_block(canvas, cx, top + 160, &format!("{line} The endings you found are kept."), 44.0, BOOK_ITALIC, 1100, 4);
                self.story_button(canvas, Rect::new(cx - 520, top + 400, 500, 112), "Go back", true, StoryKey::CardYes);
                self.story_button(canvas, Rect::new(cx + 20, top + 400, 500, 112), "Stay here", false, StoryKey::CardNo);
            }
        }
    }

    // ---- the journal ---------------------------------------------------------------------------

    fn journal_rows(&self) -> Vec<Row> {
        let Some(journal) = self.story.journal.as_ref() else { return vec![] };
        let mut rows = Vec::new();
        let text = |rows: &mut Vec<Row>, text: &str, style: u8, x: i32| {
            for line in set_lines(&self.fonts, &typeset(text), 42.0, style, WIDE - x, (0, 0)) {
                rows.push(Row::Text(line.words.join(" "), style, x));
            }
        };
        if !journal.questions.is_empty() {
            rows.push(Row::Head("What you want to know"));
            for q in &journal.questions {
                rows.push(Row::Name(q.question.clone(), if q.answered { "answered" } else { "" }.to_string()));
                q.notes.iter().for_each(|n| text(&mut rows, n, BOOK, 40));
                rows.push(Row::Gap);
            }
        }
        for (head, known) in [("People", &journal.people), ("Places", &journal.places), ("Things", &journal.things)] {
            if known.is_empty() {
                continue;
            }
            rows.push(Row::Head(head));
            for k in known {
                rows.push(Row::Name(k.name.clone(), if matches!(k.status.as_str(), "alive" | "same") { String::new() } else { k.status.clone() }));
                text(&mut rows, &k.known, BOOK_ITALIC, 40);
                k.learned.iter().rev().take(4).rev().for_each(|n| text(&mut rows, n, BOOK, 40));
                rows.push(Row::Gap);
            }
        }
        if !journal.carrying.is_empty() {
            rows.push(Row::Head("You carry"));
            text(&mut rows, &journal.carrying.join(", "), BOOK, 0);
            rows.push(Row::Gap);
        }
        if !journal.so_far.is_empty() {
            rows.push(Row::Head("The story so far: tap a page to go there"));
            for told in &journal.so_far {
                rows.push(Row::Page(told.n, told.title.clone()));
                text(&mut rows, &told.text, BOOK_ITALIC, 40);
                rows.push(Row::Gap);
            }
        }
        rows
    }

    /// The rows of the journal, page by page. A heading never stands alone at the foot.
    fn journal_pages(&self) -> Vec<Vec<Row>> {
        let mut pages: Vec<Vec<Row>> = vec![vec![]];
        let mut used = 0;
        for row in self.journal_rows() {
            let h = row.height();
            let need = h + match row {
                Row::Head(_) => 180,
                Row::Name(..) | Row::Page(..) => 60,
                _ => 0,
            };
            if used + need > 2360 - 176 && !pages.last().is_some_and(|p| p.is_empty()) {
                pages.push(vec![]);
                used = 0;
            }
            if matches!(row, Row::Gap) && used == 0 {
                continue;
            }
            used += h;
            if let Some(page) = pages.last_mut() {
                page.push(row);
            }
        }
        pages
    }

    fn draw_story_journal(&mut self, canvas: &mut Canvas, w: i32) {
        let title = self.story.tale.as_ref().map(|t| typeset(&t.title)).unwrap_or_default();
        self.draw_header(canvas, w, Some(("Story", BtnAction::Story(StoryKey::Back))), "Journal", &title.to_uppercase(), None);
        if self.story.journal.is_none() {
            self.book_centered(canvas, w / 2, 1100, "Looking it up…", 56.0, BOOK_ITALIC, BLACK);
            return;
        }
        let pages = self.journal_pages();
        let at = self.story.journal_from.min(pages.len() - 1);
        let mut y = 176;
        for row in &pages[at] {
            match row {
                Row::Head(label) => {
                    self.draw_section_label(canvas, LEFT, y, WIDE, label);
                }
                Row::Name(name, note) => {
                    let used = self.fonts.draw_book(canvas, LEFT, y, &typeset(name), 48.0, BOOK_BOLD, BLACK);
                    if !note.is_empty() {
                        self.fonts.draw_label(canvas, LEFT + used + 24, y + 14, note, 24.0, DARK_GRAY, None);
                    }
                }
                Row::Page(n, title) => {
                    self.fonts.draw_book(canvas, LEFT, y, &format!("{n}.  {}", typeset(title)), 48.0, BOOK_BOLD, BLACK);
                    self.buttons.push(HitButton { rect: Rect::new(LEFT, y - 14, WIDE, 150), action: BtnAction::Story(StoryKey::GoTo(*n)) });
                }
                Row::Text(line, style, x) => {
                    self.fonts.draw_book(canvas, LEFT + x, y, line, 42.0, *style, BLACK);
                }
                Row::Gap => {}
            }
            y += row.height();
        }
        if pages.len() > 1 {
            self.draw_story_pager(canvas, w, at, pages.len());
        }
    }
}

enum Row {
    Head(&'static str),
    Name(String, String),
    Page(usize, String),
    Text(String, u8, i32),
    Gap,
}

impl Row {
    fn height(&self) -> i32 {
        match self {
            Row::Head(_) => 78,
            Row::Name(..) | Row::Page(..) => 62,
            Row::Text(..) => 54,
            Row::Gap => 26,
        }
    }
}

fn die_card() -> Rect {
    Rect::new(480, 860, 900, 640)
}

/// The labels alone, to draw the first page before the bridge answers.
fn names(labels: &[Label]) -> Value {
    labels.iter().map(|l| json!({ "id": l.id, "label": l.label, "title": l.title, "blurb": l.blurb })).collect()
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match (chars.next(), chars.clone().next()) {
        // "I" and shouting stay as they are.
        (Some(a), Some(b)) if b.is_lowercase() => a.to_lowercase().chain(chars).collect(),
        _ => text.to_string(),
    }
}

fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    format!("{}…", text.chars().take(most - 1).collect::<String>().trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(paragraphs: &[&str]) -> Scene {
        Scene { paragraphs: paragraphs.iter().map(|p| p.to_string()).collect(), ..Scene::default() }
    }

    fn words(lines: &[Line]) -> Vec<String> {
        lines.iter().flat_map(|l| l.words.clone()).collect()
    }

    #[test]
    fn quotes_and_dashes_are_set_like_in_a_book() {
        assert_eq!(typeset("\"Don't,\" he says. \"I want--\" He stops."), "“Don’t,” he says. “I want—” He stops.");
        assert_eq!(typeset("“Gate wants a—“ he says—\"now\"."), "“Gate wants a—” he says—“now”.");
        assert_eq!(typeset("the '49 rush (\"gold\")"), "the ‘49 rush (“gold”)");
    }

    #[test]
    fn no_word_is_lost_or_told_twice_and_the_last_paragraph_stands_with_the_choices() {
        let fonts = Fonts::load();
        let long = "The lamp keeper puts the second cup down and says nothing about the first. ".repeat(6);
        for (texts, room) in [(vec!["You wait.", &long, &long, "She nods."], 18), (vec![long.as_str(), "A door."], 4), (vec!["One line."], 18), (vec!["“Who?” you ask.", "Nobody."], 9)] {
            let page = scene(&texts);
            let (first, rest, big) = leaves(&fonts, &page, room);
            assert!(first.len() <= room);
            let mut told = words(&first);
            told.extend(words(&rest));
            if let Some(cap) = big {
                told[0] = format!("{cap}{}", told[0]);
            }
            assert_eq!(told, texts.iter().flat_map(|t| typeset(t).split_whitespace().map(str::to_string).collect::<Vec<_>>()).collect::<Vec<_>>());
            if texts.len() > 1 {
                assert!(words(&rest).join(" ").ends_with(texts[texts.len() - 1]));
            }
            let space = fonts.measure_book(" ", TEXT, BOOK);
            for line in first.iter().chain(&rest) {
                let used: i32 = line.words.iter().map(|w| fonts.measure_book(w, TEXT, BOOK)).sum::<i32>() + space * (line.words.len() as i32 - 1);
                assert!(used <= line.w && line.x + line.w <= WIDE, "{used} in {}", line.w);
            }
        }
    }

    #[test]
    fn a_white_rim_is_cut_and_a_picture_without_one_stays() {
        let mut c = Canvas::new(900, 600);
        c.clear(BLACK);
        assert_eq!((trimmed(&c).width, trimmed(&c).height), (900, 600));
        c.clear(WHITE);
        c.fill_rect(Rect::new(40, 30, 820, 540), 60);
        let t = trimmed(&c);
        assert_eq!((t.width, t.height), (900 - 90, 600 - 70));
        assert!(t.pixels.iter().all(|&p| p == 60));
        // An empty sheet is cut at most by a ninth on each side.
        c.clear(WHITE);
        assert!(trimmed(&c).width > 600);
    }

    #[test]
    fn what_the_bridge_sends_is_understood_and_gaps_do_no_harm() {
        let tale: Tale = serde_json::from_str(r#"{"id":"adventure-abc123","rev":7,"title":"T","state":"open","endingsInAll":4,"extra":1,
            "scenes":[{"n":1,"title":"One","paragraphs":["You wait."],"picture":"ready","pictureId":"p-1","choices":[{"text":"Go","risky":true,"talent":false}],"taken":{"how":"chose","index":0,"text":"Go","roll":{"die":4,"bonus":3,"total":7,"word":"at a cost"}},"ending":null}]}"#).unwrap();
        assert_eq!((tale.endings_in_all, tale.scenes[0].picture_id.as_str(), tale.last()), (4, "p-1", 2));
        let roll = tale.scenes[0].taken.clone().and_then(|t| t.roll).unwrap();
        assert_eq!(throw_line(&roll), "You threw 4 and 3 for your talent. It works, at a cost.");
        let same: Tale = serde_json::from_str(r#"{"id":"adventure-abc123","rev":7,"same":true}"#).unwrap();
        assert!(same.same && same.scenes.is_empty());
        assert_eq!(serde_json::from_str::<Shelf>("{}").unwrap().stories.len(), 0);
    }
}
