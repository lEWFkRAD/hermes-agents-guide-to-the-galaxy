//! All pages at a glance, search in what is written on them, and their second copy on the bridge.
//!
//! The bridge gets a copy of every page that changed and reads the handwriting. What it read is kept on
//! the tablet, so search works without a connection. Copying never touches the pages themselves.
use super::*;
use crate::bridge::{KeptPage, KeptText};
use std::time::Duration;

const TEXTS_FILE: &str = "paper-texts.json";
const COLS: i32 = 4;
const ROWS: i32 = 3;
const PER_SCREEN: usize = (COLS * ROWS) as usize;
const LOOK_EVERY: Duration = Duration::from_secs(5);
const COPIES_AT_ONCE: usize = 8;
const FIRST_WAIT: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(600);
/// The bridge needs this long to read a page it just got.
const READING_TIME: Duration = Duration::from_secs(15);
const PICTURES_KEPT: usize = 48;

#[derive(Debug, Clone, Copy)]
pub enum PagesKey {
    Open,
    Back,
    Search,
    All,
    Turn(i32),
    Pick(usize),
}

enum PagesMsg {
    Copied { done: Vec<(String, String)>, failed: bool },
    Texts(Result<Vec<KeptPage>, String>),
}

/// One page in the overview.
#[derive(Clone, PartialEq)]
struct Shown {
    idx: usize,
    /// Where the words were found, for a search.
    at: Option<i32>,
    title: String,
    line: String,
}

pub struct PagesState {
    tx: mpsc::Sender<PagesMsg>,
    rx: Receiver<PagesMsg>,
    /// What the bridge has: its copy of each page and the words on it.
    kept: HashMap<String, KeptPage>,
    busy: bool,
    pub(super) next_look: Option<Instant>,
    wait: Duration,
    texts_at: Option<Instant>,
    query: String,
    first: usize,
    shown: Vec<Shown>,
    pictures: HashMap<String, Canvas>,
    /// The longest one picture took to draw.
    slowest: Duration,
}

impl PagesState {
    pub(super) fn new(store: &LocalStore) -> Self {
        let (tx, rx) = mpsc::channel();
        let kept: Vec<KeptPage> = store.load_text(TEXTS_FILE).and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
        Self {
            tx,
            rx,
            kept: kept.into_iter().map(|p| (p.id.clone(), p)).collect(),
            busy: false,
            next_look: Some(Instant::now() + LOOK_EVERY),
            wait: FIRST_WAIT,
            texts_at: Some(Instant::now() + READING_TIME),
            query: String::new(),
            first: 0,
            shown: Vec::new(),
            pictures: HashMap::new(),
            slowest: Duration::ZERO,
        }
    }

    /// The connection may be back.
    pub(super) fn hurry(&mut self) {
        self.next_look = Some(Instant::now() + LOOK_EVERY);
        self.wait = FIRST_WAIT;
    }
}

/// Changes whenever the page does.
fn page_rev(page: &PaperPage) -> String {
    format!("{}-{}-{}", page.changed_ms, page.strokes.len(), page.replies.len())
}

fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Whether two words differ in at most `most` letters. Handwriting is sometimes read a letter off.
fn nearly(a: &str, b: &str, most: usize) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > most {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let change = corner + usize::from(ca != cb);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()] <= most
}

/// 2 when `word` is in the text, 1 when something close to it is, 0 otherwise.
fn has_word(text: &str, word: &str) -> u8 {
    if text.to_lowercase().contains(word) {
        return 2;
    }
    let most = match word.chars().count() {
        0..=4 => return 0,
        5..=7 => 1,
        _ => 2,
    };
    u8::from(words_of(text).iter().any(|w| nearly(w, word, most)))
}

/// Finds the pages with all the words, wherever on the page they are. Returns for each the best place
/// and whether every word was there letter by letter.
fn find_on_page(texts: &[KeptText], words: &[String]) -> Option<(usize, bool)> {
    let mut sure = true;
    for word in words {
        match texts.iter().map(|t| has_word(&t.text, word)).max().unwrap_or(0) {
            0 => return None,
            1 => sure = false,
            _ => {}
        }
    }
    let score = |t: &KeptText| words.iter().map(|w| has_word(&t.text, w) as usize).sum::<usize>();
    let best = (0..texts.len()).rev().max_by_key(|i| score(&texts[*i]))?;
    Some((best, sure))
}

/// The words around the place where one of `words` stands.
fn around(text: &str, words: &[String], window: usize) -> String {
    let flat = strip_inline_md(&text.split_whitespace().collect::<Vec<_>>().join(" "));
    let lower = flat.to_lowercase();
    let at = words.iter().filter_map(|w| lower.find(w.as_str())).min().map_or(0, |b| lower[..b].chars().count());
    toast_window(&flat, at.saturating_sub(window / 4), window)
}

/// "Today 21:14", "Yesterday", "Dec 20" or "Dec 20, 2025". Empty when the time is not known.
pub(crate) fn day_label(ms: u64, now_ms: u64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if ms == 0 {
        return String::new();
    }
    #[allow(deprecated)]
    let local = |ms: u64| unsafe {
        let t = (ms / 1000) as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    let (then, now, day_ago) = (local(ms), local(now_ms), local(now_ms.saturating_sub(86_400_000)));
    let same_day = |a: &libc::tm, b: &libc::tm| a.tm_year == b.tm_year && a.tm_yday == b.tm_yday;
    let day = format!("{} {}", MONTHS[then.tm_mon.clamp(0, 11) as usize], then.tm_mday);
    if same_day(&then, &now) {
        format!("Today {:02}:{:02}", then.tm_hour, then.tm_min)
    } else if same_day(&then, &day_ago) {
        "Yesterday".to_string()
    } else if then.tm_year == now.tm_year {
        day
    } else {
        format!("{day}, {}", then.tm_year + 1900)
    }
}

impl App {
    // ---- The copy on the bridge ----

    fn copies_are_on(&self) -> bool {
        self.has_bridge() && !self.cfg.air_gap
    }

    fn has_bridge(&self) -> bool {
        !self.cfg.onyx_bridge_url.trim().is_empty() || !self.cfg.bridge_url.trim().is_empty()
    }

    /// The pages always go to the same place, whichever agent is picked: the second bridge if there
    /// is one, otherwise the first.
    fn copy_cfg(&self) -> ShellConfig {
        let host = if self.cfg.onyx_bridge_url.trim().is_empty() { "primary" } else { "onyx" };
        ShellConfig { active_host: host.to_string(), active_host_label: String::new(), ..self.cfg.clone() }
    }

    fn page_is_copied(&self, page: &PaperPage) -> bool {
        match self.pages.kept.get(&page.id) {
            Some(kept) => kept.rev == page_rev(page),
            None => page.is_blank(),
        }
    }

    /// Copies what changed and takes what was read. True when it painted.
    pub(super) fn poll_pages(&mut self, display: &mut Display) -> bool {
        let mut news = false;
        while let Ok(msg) = self.pages.rx.try_recv() {
            self.pages.busy = false;
            let now = Instant::now();
            match msg {
                PagesMsg::Copied { done, failed } => {
                    news = true;
                    for (id, rev) in done {
                        let kept = self.pages.kept.entry(id.clone()).or_insert_with(|| KeptPage { id, rev: String::new(), read: false, text: Vec::new() });
                        kept.rev = rev;
                        kept.read = false;
                    }
                    self.pages.wait = if failed { (self.pages.wait * 2).min(LONGEST_WAIT) } else { FIRST_WAIT };
                    self.pages.next_look = Some(if failed { now + self.pages.wait } else { now });
                    self.pages.texts_at = Some(now + READING_TIME);
                }
                PagesMsg::Texts(Ok(list)) => {
                    let unread = list.iter().any(|p| !p.read);
                    let looking = self.screen == Screen::PaperPages;
                    self.pages.texts_at = unread.then(|| now + if looking { READING_TIME } else { READING_TIME * 8 });
                    let kept: HashMap<String, KeptPage> = list.into_iter().map(|p| (p.id.clone(), p)).collect();
                    if kept != self.pages.kept {
                        news = true;
                        self.pages.kept = kept;
                        let mut list: Vec<&KeptPage> = self.pages.kept.values().collect();
                        list.sort_by(|a, b| a.id.cmp(&b.id));
                        if let Ok(raw) = serde_json::to_string(&list) {
                            self.store.save_text(TEXTS_FILE, &raw);
                        }
                    }
                }
                PagesMsg::Texts(Err(_)) => self.pages.texts_at = Some(now + LONGEST_WAIT),
            }
        }
        self.copy_pages();

        let covered = self.keyboard.is_some() || self.quick_shade_open || self.host_dropdown_open || self.sleeping;
        if self.screen != Screen::PaperPages || covered {
            return false;
        }
        if news {
            let before = self.pages.shown.clone();
            self.gather_shown_pages();
            if before != self.pages.shown {
                self.render(display, Waveform::Gl16);
                return true;
            }
        }
        self.draw_next_page_picture(display)
    }

    fn copy_pages(&mut self) {
        let now = Instant::now();
        if self.pages.busy || self.sleeping || self.pages.next_look.is_some_and(|at| now < at) || !self.copies_are_on() {
            return;
        }
        self.pages.next_look = Some(now + LOOK_EVERY);
        let writing = self.drafts_dirty_at.is_some() || self.active_paper_stroke.is_some();
        let changed: Vec<PaperPage> = self
            .paper_pages
            .iter()
            .enumerate()
            .filter(|(i, page)| !(writing && *i == self.paper_page_idx) && !self.page_is_copied(page))
            .take(COPIES_AT_ONCE)
            .map(|(_, page)| page.clone())
            .collect();
        let (cfg, tx) = (self.copy_cfg(), self.pages.tx.clone());
        if !changed.is_empty() {
            self.pages.busy = true;
            std::thread::spawn(move || {
                let mut client = BridgeClient::new();
                let mut done = Vec::new();
                for page in &changed {
                    let rev = page_rev(page);
                    if client.put_paper_page(&cfg, &rev, page).is_err() {
                        break;
                    }
                    done.push((page.id.clone(), rev));
                }
                let failed = done.len() < changed.len();
                let _ = tx.send(PagesMsg::Copied { done, failed });
            });
        } else if self.pages.texts_at.is_some_and(|at| at <= now) {
            self.pages.busy = true;
            std::thread::spawn(move || {
                let _ = tx.send(PagesMsg::Texts(BridgeClient::new().list_paper_pages(&cfg)));
            });
        }
    }

    /// For the simulator: everything is copied and read, and every picture on the screen is drawn.
    pub fn pages_idle(&self) -> bool {
        let read = || self.paper_pages.iter().all(|p| p.is_blank() || self.pages.kept.get(&p.id).is_some_and(|k| k.read));
        let drawn = || self.pages.shown.iter().skip(self.pages.first).take(PER_SCREEN).all(|s| self.pages.pictures.contains_key(&self.picture_name(s)));
        (!self.copies_are_on() || (self.paper_pages.iter().all(|p| self.page_is_copied(p)) && read())) && (self.screen != Screen::PaperPages || drawn())
    }

    /// For the simulator: how far the copying is, in numbers only.
    pub fn pages_report(&self) -> String {
        let count = |test: &dyn Fn(&KeptPage) -> bool| self.pages.kept.values().filter(|k| test(k)).count();
        format!(
            "{} pages, {} copied, {} read, {} with words, {} shown, outbox {}, slowest picture {:?}",
            self.paper_pages.len(), self.paper_pages.iter().filter(|p| self.page_is_copied(p)).count(),
            count(&|k| k.read), count(&|k| !k.text.is_empty()), self.pages.shown.len(), self.outbox_items.len(), self.pages.slowest
        )
    }

    // ---- What the overview shows ----

    /// Everything readable on a page, from top to bottom: handwriting, typed notes and answers.
    fn page_texts(&self, page: &PaperPage) -> Vec<KeptText> {
        let mut texts = self.pages.kept.get(&page.id).map(|k| k.text.clone()).unwrap_or_default();
        texts.extend(page.replies.iter().filter(|r| !r.text.trim().is_empty()).map(|r| KeptText { y: r.start_y, text: r.text.clone() }));
        texts.extend(page.attachments.iter().map(|a| KeptText { y: a.start_y, text: a.title.clone() }));
        texts.sort_by_key(|t| t.y);
        texts
    }

    fn page_title(&self, page: &PaperPage) -> String {
        let first_line = |text: &str| {
            let line = text.lines().map(|l| strip_inline_md(l.trim_start_matches(['#', '-', '*', '>', ' ']))).find(|l| words_of(l).iter().any(|w| w.len() > 1));
            line.map(|l| toast_window(&l, 0, 60))
        };
        let kept = self.pages.kept.get(&page.id);
        let own = kept.into_iter().flat_map(|k| k.text.iter()).find_map(|t| first_line(&t.text));
        let typed = || page.replies.iter().filter(|r| r.host.eq_ignore_ascii_case("you")).find_map(|r| first_line(&r.text));
        let answer = || page.replies.iter().find_map(|r| first_line(&r.text));
        own.or_else(typed).or_else(answer).unwrap_or_else(|| {
            if page.strokes.is_empty() { "Empty page" } else if kept.is_some_and(|k| k.read) { "Drawing" } else { "Not read yet" }.to_string()
        })
    }

    fn gather_shown_pages(&mut self) {
        self.sync_current_paper_page();
        let words = words_of(&self.pages.query);
        let now = crate::storage::now_ms();
        let mut found: Vec<(bool, Shown)> = Vec::new();
        for (idx, page) in self.paper_pages.iter().enumerate().rev() {
            // Empty pages only fill the overview. The one in use stays, so there is always a way back.
            if page.is_blank() && (idx != self.paper_page_idx || !words.is_empty()) {
                continue;
            }
            let title = self.page_title(page);
            let day = day_label(page.when_ms(), now);
            let line = if day.is_empty() { format!("Page {}", idx + 1) } else { format!("{day}  ·  Page {}", idx + 1) };
            if words.is_empty() {
                found.push((true, Shown { idx, at: None, title, line }));
                continue;
            }
            let texts = self.page_texts(page);
            if let Some((best, sure)) = find_on_page(&texts, &words) {
                let title = around(&texts[best].text, &words, 60);
                found.push((sure, Shown { idx, at: Some(texts[best].y), title, line }));
            }
        }
        // Pages with the very words first, then pages with something close, each newest first.
        found.sort_by_key(|(sure, _)| !sure);
        self.pages.shown = found.into_iter().map(|(_, s)| s).collect();
        if self.pages.first >= self.pages.shown.len() {
            self.pages.first = 0;
        }
    }

    // ---- Keys ----

    pub(super) fn pages_key(&mut self, key: PagesKey, display: &mut Display) {
        match key {
            PagesKey::Open => {
                self.sync_current_paper_page();
                self.store.save_paper_pages(&mut self.paper_pages);
                self.screen = Screen::PaperPages;
                self.pages.query.clear();
                self.pages.first = 0;
                if self.pages.texts_at.is_some() {
                    self.pages.texts_at = Some(Instant::now());
                }
                self.pages.hurry();
                self.gather_shown_pages();
                self.render(display, Waveform::Gc16Full);
            }
            PagesKey::Back => {
                self.screen = Screen::Paper;
                self.pages.pictures.clear();
                self.render(display, Waveform::Gc16Full);
            }
            PagesKey::Search => {
                self.keyboard = Some((
                    OnScreenKeyboard::new("Search your pages", "Words you wrote, typed or got as an answer…", "Search", &self.pages.query),
                    KeyboardTarget::PaperPageSearch,
                ));
                self.render(display, Waveform::Du);
            }
            PagesKey::All => self.search_pages("", display),
            PagesKey::Turn(by) => {
                let next = self.pages.first as i64 + by as i64 * PER_SCREEN as i64;
                if next >= 0 && (next as usize) < self.pages.shown.len() {
                    self.pages.first = next as usize;
                    self.render(display, Waveform::Gc16Full);
                }
            }
            PagesKey::Pick(i) => {
                let Some(shown) = self.pages.shown.get(i).cloned() else { return };
                self.sync_current_paper_page();
                self.store.save_paper_pages(&mut self.paper_pages);
                self.load_paper_page(shown.idx);
                self.paper_view.pan_y = Self::page_view_top(shown.at) as f32;
                self.screen = Screen::Paper;
                self.pages.pictures.clear();
                self.render(display, Waveform::Gc16Full);
            }
        }
    }

    pub(super) fn search_pages(&mut self, words: &str, display: &mut Display) {
        self.pages.query = words.split_whitespace().collect::<Vec<_>>().join(" ");
        self.pages.first = 0;
        self.screen = Screen::PaperPages;
        self.gather_shown_pages();
        self.render(display, Waveform::Gc16Full);
    }

    /// How far down a page is opened: at the place that was found, otherwise at the top.
    fn page_view_top(at: Option<i32>) -> i32 {
        at.map_or(0, |y| (y - 320).max(0))
    }

    // ---- Drawing ----

    fn page_cell(w: i32, h: i32, place: i32) -> Rect {
        let (pad, gap, top, dock) = (44, 28, 128 + 26, 126);
        let cell_w = (w - pad * 2 - gap * (COLS - 1)) / COLS;
        let cell_h = (h - top - dock - 18 * (ROWS - 1)) / ROWS;
        Rect::new(pad + place % COLS * (cell_w + gap), top + place / COLS * (cell_h + 18), cell_w, cell_h)
    }

    fn page_picture_rect(cell: Rect) -> Rect {
        Rect::new(cell.x, cell.y, cell.w, cell.h - 128)
    }

    pub(super) fn draw_paper_pages(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let searching = !self.pages.query.is_empty();
        let count = self.pages.shown.len();
        let pages = if count == 1 { "1 page".to_string() } else { format!("{count} pages") };
        let title = if searching { format!("\"{}\"", self.pages.query) } else { "All pages".to_string() };
        let back = Some(("< Paper", BtnAction::Pages(PagesKey::Back)));
        self.draw_header(canvas, w, back, &title, &format!("{pages}  ·  {}", self.copy_line()), Some(("Search", BtnAction::Pages(PagesKey::Search))));
        if searching {
            self.draw_button(canvas, Rect::new(w - 498, 22, 224, 82), "Show all", false, BtnAction::Pages(PagesKey::All));
        }
        if count == 0 {
            let waiting = self.paper_pages.iter().filter(|p| !p.strokes.is_empty() && !self.pages.kept.get(&p.id).is_some_and(|k| k.read)).count();
            self.fonts.draw_centered(canvas, w / 2, h / 2 - 40, "Nothing found.", 44.0, true, BLACK, Some(w - 200));
            if waiting > 0 {
                let line = format!("The handwriting on {waiting} pages has not been read yet.");
                self.fonts.draw_centered(canvas, w / 2, h / 2 + 30, &line, 30.0, false, DARK_GRAY, Some(w - 200));
            }
            return;
        }
        for place in 0..PER_SCREEN {
            self.draw_page_cell(canvas, w, h, place);
        }
        if count > PER_SCREEN {
            let dock = Rect::new(0, h - 118, w, 118);
            self.draw_panel(canvas, dock);
            let (now, all) = (self.pages.first / PER_SCREEN + 1, count.div_ceil(PER_SCREEN));
            if now > 1 {
                self.draw_button(canvas, Rect::new(28, dock.y + 18, 300, 82), "< Newer", false, BtnAction::Pages(PagesKey::Turn(-1)));
            }
            if now < all {
                self.draw_button(canvas, Rect::new(w - 328, dock.y + 18, 300, 82), "Older >", false, BtnAction::Pages(PagesKey::Turn(1)));
            }
            self.fonts.draw_centered(canvas, w / 2, dock.y + 58, &format!("{now} of {all}"), 32.0, true, BLACK, None);
        }
    }

    #[cfg(test)]
    pub(super) fn copy_line_for_test(&self) -> String {
        self.copy_line()
    }

    fn copy_line(&self) -> String {
        if !self.has_bridge() {
            return "only on this tablet".to_string();
        }
        match self.paper_pages.iter().filter(|p| !self.page_is_copied(p)).count() {
            0 => "all copied to your computer".to_string(),
            1 => "1 page not copied yet".to_string(),
            n => format!("{n} pages not copied yet"),
        }
    }

    fn picture_name(&self, shown: &Shown) -> String {
        format!("{} {} {}", self.paper_pages[shown.idx].id, page_rev(&self.paper_pages[shown.idx]), shown.at.unwrap_or(-1))
    }

    fn draw_page_cell(&mut self, canvas: &mut Canvas, w: i32, h: i32, place: usize) {
        let number = self.pages.first + place;
        let Some(shown) = self.pages.shown.get(number).cloned() else { return };
        let cell = Self::page_cell(w, h, place as i32);
        let frame = Self::page_picture_rect(cell);
        let here = shown.idx == self.paper_page_idx;
        canvas.fill_rounded_rect(frame, 12, WHITE, Some(if here { (6, BLACK) } else { (2, KEY_EDGE) }));
        if let Some(picture) = self.pages.pictures.get(&self.picture_name(&shown)) {
            canvas.put(picture, frame.x + 8, frame.y + 8);
        }
        let mut y = frame.y + frame.h + 10;
        for line in self.fonts.wrap_lines(&shown.title, 27.0, true, cell.w - 8).iter().take(2) {
            self.fonts.draw_text(canvas, cell.x + 4, y, line, 27.0, true, BLACK, Some(cell.w - 8));
            y += 35;
        }
        self.fonts.draw_mono_text(canvas, cell.x + 4, y + 4, &shown.line, 21.0, DARK_GRAY, Some(cell.w - 8));
        self.buttons.push(HitButton { rect: cell, action: BtnAction::Pages(PagesKey::Pick(number)) });
    }

    /// Draws one missing picture and shows it. One at a time, so a tap never waits for the others.
    fn draw_next_page_picture(&mut self, display: &mut Display) -> bool {
        let (w, h) = (display.width(), display.height());
        for place in 0..PER_SCREEN {
            let Some(shown) = self.pages.shown.get(self.pages.first + place).cloned() else { return false };
            let name = self.picture_name(&shown);
            if self.pages.pictures.contains_key(&name) {
                continue;
            }
            if self.pages.pictures.len() >= PICTURES_KEPT {
                self.pages.pictures.clear();
            }
            let frame = Self::page_picture_rect(Self::page_cell(w, h, place as i32));
            let started = Instant::now();
            let picture = self.page_picture(&shown, w, (frame.w - 16) as usize, (frame.h - 16) as usize);
            self.pages.slowest = self.pages.slowest.max(started.elapsed());
            display.canvas.put(&picture, frame.x + 8, frame.y + 8);
            self.pages.pictures.insert(name, picture);
            display.flush(frame, Waveform::Gl16);
            return true;
        }
        false
    }

    /// A small picture of a page, from its first writing on or from the place that was found.
    fn page_picture(&mut self, shown: &Shown, page_w: i32, w: usize, h: usize) -> Canvas {
        let area = Rect::new(0, 0, page_w, page_w * h as i32 / w as i32);
        // The answers leave the lowest strip free for the zoom keys, which a small picture has not.
        let mut canvas = Canvas::new(area.w as usize, area.h as usize + 110);
        let whole = Rect::new(0, 0, area.w, area.h + 110);
        canvas.clear(WHITE);

        // The same drawing as on the Paper screen, with this page put in for a moment.
        self.sync_current_paper_page();
        let page = self.paper_pages[shown.idx].clone();
        let first = page.strokes.iter().filter(|s| !is_stray_micro_dot(s)).flat_map(|s| s.points.iter()).map(|p| p.1);
        let first = first.chain(page.replies.iter().map(|r| r.start_y)).chain(page.attachments.iter().map(|a| a.start_y)).min().unwrap_or(0);
        let pan_y = match shown.at {
            Some(_) => Self::page_view_top(shown.at),
            None => (first - 90).max(0),
        };
        let pictures: Vec<String> = page.attachments.iter().map(|a| a.cache_file.clone()).filter(|f| !f.is_empty()).collect();
        let loaded: Vec<String> = pictures.into_iter().filter(|f| !self.paper_media_cache.contains_key(f) && self.ensure_paper_attachment_canvas(f)).collect();

        let mut other = PaperPage { strokes: page.strokes, replies: page.replies, attachments: page.attachments, ..PaperPage::blank(0) };
        let mut view = CanvasView { pan_y: pan_y as f32, ..Default::default() };
        let mut idx = shown.idx;
        let mut keys = Vec::new();
        let mut swap = |app: &mut App| {
            std::mem::swap(&mut app.paper_strokes, &mut other.strokes);
            std::mem::swap(&mut app.paper_replies, &mut other.replies);
            std::mem::swap(&mut app.paper_attachments, &mut other.attachments);
            std::mem::swap(&mut app.paper_view, &mut view);
            std::mem::swap(&mut app.paper_page_idx, &mut idx);
            std::mem::swap(&mut app.buttons, &mut keys);
        };
        swap(self);
        self.draw_paper_inline_attachments(&mut canvas, whole);
        self.draw_paper_inline_replies(&mut canvas, whole);
        self.paint_paper_strokes(&mut canvas, whole, self.paper_view);
        swap(self);
        for file in loaded {
            self.paper_media_cache.remove(&file);
        }

        let mut small = canvas.crop(area).resized(w, h);
        // Thin lines turn pale when they shrink. This brings them back.
        for v in small.pixels.iter_mut() {
            *v = 255 - ((255 - *v as u32) * 9 / 5).min(255) as u8;
        }
        small
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, text: &str) -> KeptText {
        KeptText { y, text: text.to_string() }
    }

    #[test]
    fn words_are_found_across_the_page_and_a_letter_off() {
        let page = [at(100, "Call Dana about the forecst"), at(900, "Milk, eggs")];
        let find = |q: &str| find_on_page(&page, &words_of(q));
        assert_eq!(find("dana"), Some((0, true)));
        assert_eq!(find("EGGS milk"), Some((1, true)));
        assert_eq!(find("forecast"), Some((0, false)), "one letter was misread");
        assert_eq!(find("dana eggs"), Some((0, true)), "on different places of the page");
        assert_eq!(find("mile"), None, "short words have to be right");
        assert_eq!(find("dana taxes"), None);
    }

    #[test]
    fn a_long_answer_shows_the_part_that_was_found() {
        let text = format!("{} the **quarterly** estimate {}", "word ".repeat(60), "more ".repeat(60));
        let seen = around(&text, &words_of("quarterly"), 60);
        assert!(seen.contains("quarterly") && seen.chars().count() <= 62, "{seen}");
        assert!(!seen.contains('*'));
    }

    #[test]
    fn days_read_like_a_calendar() {
        let now = 1_798_600_000_000;
        assert!(day_label(now - 60_000, now).starts_with("Today "));
        assert_eq!(day_label(now - 86_400_000, now), "Yesterday");
        assert_eq!(day_label(0, now), "");
        assert!(day_label(now - 400 * 86_400_000, now).contains(", 20"));
    }

    #[test]
    fn older_pages_know_their_day_from_their_conversation() {
        let page = PaperPage { session_id: "my3essvr-tynrsv".to_string(), ..PaperPage::blank(3) };
        assert_eq!(page.when_ms() / 1000, 1_798_228_466);
        assert_eq!(PaperPage { session_id: "tynrsv".to_string(), ..PaperPage::blank(3) }.when_ms(), 0);
    }
}
