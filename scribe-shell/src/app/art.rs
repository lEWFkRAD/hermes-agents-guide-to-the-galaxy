//! The Art screen: a sketch with four proofs under it, and the full page a proof opens into.
//!
//! Resting the pen on the sketch asks the bridge for proofs. Tapping one makes it the full page,
//! where a circled spot and a few written words change only that spot. Everything that waits for the
//! bridge runs beside the drawing, so the pen never has to wait.
use super::*;
use crate::bridge::{ArtChange, ArtRound};
use crate::ink::{feel, join, overlap, Mark, Pen, Sheet, Tool, TOOLS};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::Duration;

/// The drawing area, on the sketch and on the full page.
pub const SHEET_W: i32 = 1860;
pub const SHEET_H: i32 = 1600;
const HEAD_H: i32 = 128;
const SKETCH_TOP: i32 = 320;
const STRIP_TOP: i32 = SKETCH_TOP + SHEET_H;
const PAGE_TOP: i32 = HEAD_H;
const TRAY_TOP: i32 = 2291;
/// Below the picture there is room to write, down to the tips of the pens.
const PAGE_BOTTOM: i32 = 2210;
/// What the picture model paints at once; a sketch need not be sent any larger.
const SENT: (usize, usize) = (1216, 1046);
const CARD_W: i32 = 434;
const CARD_H: i32 = 439;
const THUMB: (usize, usize) = (420, 361);
const GALLERY_THUMB: (usize, usize) = (562, 440);
const GALLERY_COLUMNS: usize = 3;
const GALLERY_ROWS: usize = 4;

const REST_FOR_GRAYS: Duration = Duration::from_millis(750);
const REST_FOR_PROOFS: Duration = Duration::from_millis(2600);
const REST_FOR_READING: Duration = Duration::from_millis(1600);
const REST_FOR_QUESTION: Duration = Duration::from_millis(3000);
const REST_FOR_SAVING: Duration = Duration::from_millis(1200);

const STYLES: [(&str, &str); 4] = [("ink", "Ink"), ("pencil", "Pencil"), ("woodcut", "Woodcut"), ("manga", "Manga")];

const SKETCH_FILE: &str = "art-sketch.json";
const SKETCH_PICTURE: &str = "art-sketch.png";
const UNDER_PICTURE: &str = "art-under.png";
const OVER_FILE: &str = "art-over.json";

type Note = Vec<(i32, i32)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtPage {
    Sketch,
    Full,
}

/// What a tap on the Art screen does.
#[derive(Debug, Clone, PartialEq)]
pub enum ArtKey {
    Tool(Tool),
    ChangePen,
    Size(u8),
    Undo,
    Redo,
    New,
    Say,
    Pause,
    Redraw,
    Open(usize),
    ToSketch,
    ToPage,
    Trace,
    HideTrace,
    Make,
    CardGo,
    CardType,
    CardLater,
    Gallery,
    GalleryPage(i32),
    Nothing,
}

/// One of the four proofs under the sketch.
#[derive(Default)]
struct Proof {
    state: String,
    round: String,
    title: String,
    thumb: Option<Canvas>,
    picture: Option<Canvas>,
}

/// The picture on the full page.
#[derive(Default)]
struct Page {
    art: Option<Canvas>,
    /// The same in the grays of the screen.
    shown: Option<Canvas>,
    title: String,
    id: String,
}

/// What undo goes back to on the full page.
enum Step {
    Notes(Vec<Note>),
    Ink,
    Page(Box<(Canvas, Vec<Note>, Sheet)>),
}

#[derive(Debug, Clone, PartialEq)]
enum Card {
    None,
    Reading { then_go: bool },
    Ask { text: String },
    What,
    Working,
}

enum ArtMsg {
    Round(u64, Result<ArtRound, String>),
    Proof { ticket: u64, round: String, style: usize, thumb: Canvas, picture: Canvas },
    Kept(u64, Result<ArtworkMeta, String>),
    Read(u64, Result<String, String>),
    Changed(u64, Result<Canvas, String>),
    Saved(u64, Result<ArtworkMeta, String>),
    List(Result<Vec<ArtworkMeta>, String>),
    Thumb(String, Canvas),
    Picture(Result<(ArtworkMeta, Canvas), String>),
}

#[derive(Serialize, Deserialize, Default)]
struct SavedSketch {
    #[serde(default)]
    said: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    style: String,
    #[serde(default)]
    tool: Option<Tool>,
    #[serde(default)]
    sizes: Vec<u8>,
    #[serde(default)]
    marks: Vec<Mark>,
    /// Belongs to the picture of this drawing, so that it need not be drawn again.
    #[serde(default)]
    picture: u64,
}

pub struct ArtState {
    loaded: bool,
    pub page: ArtPage,
    pub tool: Tool,
    sizes: [u8; TOOLS.len()],
    /// On the full page the pen writes wishes unless another tool was picked.
    change_pen: bool,
    pen: Pen,
    pub sketch: Sheet,
    under: Option<Canvas>,
    over: Sheet,
    full: Page,
    before_new: Option<(String, String, Option<Canvas>)>,

    said: String,
    title: String,
    style: String,
    proofs: [Proof; 4],
    paused: bool,
    changed: bool,
    trouble: String,
    ticket: u64,
    alive: Arc<AtomicBool>,

    past: Vec<Step>,
    future: Vec<Step>,
    notes: Vec<Note>,
    live_note: Option<Note>,
    rubbed: bool,
    card: Card,
    card_rect: Rect,
    asked: u64,
    page_no: u64,
    wish_seen: bool,
    working: Vec<Note>,

    unsaved: bool,
    save_after: Option<Instant>,
    /// The stroke in progress started on this page.
    pen_on: Option<ArtPage>,
    rested: Option<Instant>,
    /// Part of the screen that still shows dots instead of grays.
    dotted: Option<Rect>,
    dirty: bool,
    word: Option<(String, Instant)>,
    swatches: Vec<Canvas>,

    pub gallery: Vec<ArtworkMeta>,
    gallery_page: usize,
    gallery_loading: bool,
    thumbs: HashMap<String, Canvas>,

    tx: Sender<ArtMsg>,
    rx: Receiver<ArtMsg>,
    saving: Arc<Mutex<u64>>,
    save_no: u64,
}

impl Default for ArtState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            loaded: false,
            page: ArtPage::Sketch,
            tool: Tool::Pencil,
            sizes: [1; TOOLS.len()],
            change_pen: true,
            pen: Pen::new(SHEET_W, SHEET_H),
            sketch: Sheet::new(SHEET_W, SHEET_H),
            under: None,
            over: Sheet::new(SHEET_W, SHEET_H),
            full: Page::default(),
            before_new: None,
            said: String::new(),
            title: String::new(),
            style: String::new(),
            proofs: Default::default(),
            paused: false,
            changed: false,
            trouble: String::new(),
            ticket: 0,
            alive: Arc::new(AtomicBool::new(false)),
            past: Vec::new(),
            future: Vec::new(),
            notes: Vec::new(),
            live_note: None,
            rubbed: false,
            card: Card::None,
            card_rect: Rect::new(0, 0, 0, 0),
            asked: 0,
            page_no: 0,
            wish_seen: true,
            working: Vec::new(),
            unsaved: false,
            save_after: None,
            pen_on: None,
            rested: None,
            dotted: None,
            dirty: false,
            word: None,
            swatches: Vec::new(),
            gallery: Vec::new(),
            gallery_page: 0,
            gallery_loading: false,
            thumbs: HashMap::new(),
            tx,
            rx,
            saving: Arc::default(),
            save_no: 0,
        }
    }
}

impl ArtState {
    fn size(&self, tool: Tool) -> u8 {
        TOOLS.iter().position(|&t| t == tool).map_or(1, |i| self.sizes[i])
    }

    fn set_size(&mut self, tool: Tool, size: u8) {
        if let Some(i) = TOOLS.iter().position(|&t| t == tool) {
            self.sizes[i] = size.min(2);
        }
    }

    pub fn has_page(&self) -> bool {
        self.full.art.is_some()
    }

    /// Stops the proofs that are being made. What is there stays.
    fn end_round(&mut self) {
        if self.alive.swap(false, Ordering::Relaxed) {
            self.changed = true;
        }
        self.ticket += 1;
        for proof in &mut self.proofs {
            proof.state.clear();
        }
    }

    fn painting(&self) -> Option<usize> {
        self.proofs.iter().position(|p| p.state == "painting")
    }

    /// The full page with everything drawn into it.
    fn finished(&self) -> Option<Canvas> {
        self.full.art.as_ref().map(|art| self.over.picture(Some(art)))
    }

    fn set_page(&mut self, art: Canvas, title: String, id: String) {
        self.full = Page { shown: Some(on_screen(&art)), art: Some(art), title, id };
        self.over = Sheet::new(SHEET_W, SHEET_H);
        self.notes.clear();
        self.working.clear();
        self.past.clear();
        self.future.clear();
        self.card = Card::None;
        self.asked += 1;
        self.page_no += 1;
        self.wish_seen = true;
        self.change_pen = true;
        self.unsaved = false;
        self.page = ArtPage::Full;
        self.dotted = None;
    }

    fn remember(&mut self, step: Step) {
        self.past.push(step);
        self.future.clear();
        // Every kept picture is three megabytes.
        let mut pages = 0;
        let cut = self.past.iter().rposition(|s| {
            pages += matches!(s, Step::Page(_)) as usize;
            pages > 6
        });
        if let Some(cut) = cut {
            self.past.drain(..=cut);
        }
    }
}

// ---- What the owner drew -----------------------------------------------------

fn bounds_of(points: &[(i32, i32)]) -> Rect {
    let x = points.iter().map(|p| p.0).min().unwrap_or(0);
    let y = points.iter().map(|p| p.1).min().unwrap_or(0);
    let w = points.iter().map(|p| p.0).max().unwrap_or(0) - x + 1;
    let h = points.iter().map(|p| p.1).max().unwrap_or(0) - y + 1;
    Rect::new(x, y, w, h)
}

fn bounds_of_all<'a>(notes: impl IntoIterator<Item = &'a Note>) -> Option<Rect> {
    notes.into_iter().filter(|n| !n.is_empty()).fold(None, |all, n| Some(join(all, bounds_of(n))))
}

fn grown(r: Rect, by: i32) -> Rect {
    Rect::new(r.x - by, r.y - by, r.w + by * 2, r.h + by * 2)
}

/// Whether a stroke goes around something: large, closed, and with room inside.
/// Letters are smaller, and a long word never closes.
fn is_ring(note: &[(i32, i32)]) -> bool {
    let b = bounds_of(note);
    if note.len() < 6 || b.w.min(b.h) < 110 {
        return false;
    }
    let part = (note.len() / 4).max(1);
    let gap = note[..part]
        .iter()
        .flat_map(|a| note[note.len() - part..].iter().map(move |z| (a.0 - z.0).pow(2) + (a.1 - z.1).pow(2)))
        .min()
        .unwrap_or(i32::MAX);
    if (gap as f32).sqrt() > 0.3 * b.w.max(b.h) as f32 {
        return false;
    }
    let twice: i64 = (0..note.len())
        .map(|i| {
            let (p, q) = (note[i], note[(i + 1) % note.len()]);
            p.0 as i64 * q.1 as i64 - q.0 as i64 * p.1 as i64
        })
        .sum();
    twice.abs() * 10 > b.w as i64 * b.h as i64 * 8
}

/// Circles around a part of the picture, and everything else, which is writing.
fn sort_notes(notes: &[Note]) -> (Vec<Note>, Vec<Note>) {
    let picture = Rect::new(0, PAGE_TOP, SHEET_W, SHEET_H);
    notes.iter().cloned().partition(|n| {
        let b = bounds_of(n);
        let inside = overlap(b, picture);
        is_ring(n) && inside.w as i64 * inside.h as i64 * 2 > b.w as i64 * b.h as i64
    })
}

/// The square cut out of the picture around a spot. The model needs to see what is around it. Small
/// spots are shown closer, for their details; what belongs on a large one often reaches past it.
fn window_around(spot: Rect) -> Rect {
    let long = spot.w.max(spot.h) as f32;
    let side = ((long * (1.6 + ((long - 450.0) / 350.0).clamp(0.0, 1.0) * 0.5)) as i32).max(560);
    let side = (side + 15) / 16 * 16;
    if side >= SHEET_H {
        return Rect::new(0, 0, SHEET_W, SHEET_H);
    }
    let x = (spot.x + spot.w / 2 - side / 2).clamp(0, SHEET_W - side);
    let y = (spot.y + spot.h / 2 - side / 2).clamp(0, SHEET_H - side);
    Rect::new(x, y, side, side)
}

/// Where in the cut-out the spot is, in words. At the edge of the picture it is not in the middle.
fn place_in(area: Rect, spot: Rect) -> &'static str {
    let third = |at: i32, from: i32, len: i32| match (at - from) as f32 / len as f32 {
        p if p < 0.36 => 0,
        p if p > 0.64 => 2,
        _ => 1,
    };
    let column = third(spot.x + spot.w / 2, area.x, area.w);
    let row = third(spot.y + spot.h / 2, area.y, area.h);
    [
        ["the top left", "the top", "the top right"],
        ["the left side", "the middle", "the right side"],
        ["the bottom left", "the bottom", "the bottom right"],
    ][row][column]
}

/// The picture faded, with what was drawn on it in black.
fn marks_on_pale(art: &Canvas, over: &Sheet) -> Canvas {
    let mut pale = art.clone();
    for (i, v) in pale.pixels.iter_mut().enumerate() {
        let ink = over.ink((i % art.width) as i32, (i / art.width) as i32);
        *v = if ink > 12 { 255 - ink } else { 255 - (255 - *v) / 4 };
    }
    pale
}

/// White where the owner drew, with the inside of closed shapes and small gaps filled.
fn drawn_area(over: &Sheet) -> Canvas {
    const CELL: i32 = 8;
    const REACH: i32 = 5;
    let (w, h) = ((SHEET_W + CELL - 1) / CELL + 2, (SHEET_H + CELL - 1) / CELL + 2);
    let mut near = vec![false; (w * h) as usize];
    for cy in 0..h - 2 {
        for cx in 0..w - 2 {
            let inked = (0..CELL * CELL).step_by(3).any(|i| over.ink(cx * CELL + i % CELL, cy * CELL + i / CELL) > 12);
            if inked {
                for y in (cy + 1 - REACH).max(1)..=(cy + 1 + REACH).min(h - 2) {
                    let row = (y * w) as usize;
                    near[row + (cx + 1 - REACH).max(1) as usize..=row + (cx + 1 + REACH).min(w - 2) as usize].fill(true);
                }
            }
        }
    }
    // Whatever cannot be reached from the edge is inside.
    let mut outside = vec![false; near.len()];
    let mut open = vec![0i32];
    outside[0] = true;
    while let Some(at) = open.pop() {
        let (x, y) = (at % w, at / w);
        for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            let next = (ny * w + nx) as usize;
            if nx >= 0 && ny >= 0 && nx < w && ny < h && !outside[next] && !near[next] {
                outside[next] = true;
                open.push(ny * w + nx);
            }
        }
    }
    let mut mask = Canvas::new(SHEET_W as usize, SHEET_H as usize);
    mask.clear(BLACK);
    for cy in 1..h - 1 {
        for cx in 1..w - 1 {
            if !outside[(cy * w + cx) as usize] {
                mask.fill_rect(Rect::new((cx - 1) * CELL, (cy - 1) * CELL, CELL, CELL), WHITE);
            }
        }
    }
    mask
}

/// The smallest box around the white part of a mask.
fn white_bounds(mask: &Canvas) -> Option<Rect> {
    let mut found = None;
    for (y, row) in mask.pixels.chunks_exact(mask.width).enumerate() {
        if let (Some(a), Some(b)) = (row.iter().position(|&v| v == WHITE), row.iter().rposition(|&v| v == WHITE)) {
            found = Some(join(found, Rect::new(a as i32, y as i32, (b - a) as i32 + 1, 1)));
        }
    }
    found
}

/// A place for the card near the spot that covers neither the spot nor the writing, and as little
/// of the drawing on `page` as it can.
fn card_place(w: i32, h: i32, spot: Rect, keep_free: &[Rect], page: Option<&Canvas>) -> Rect {
    const STEP: i32 = 50;
    // Every sample stands for a square of 5 by 5 pixels.
    let ink_at = |x: i32, y: i32| -> i64 {
        let Some(page) = page else { return 0 };
        let xs = (x..x + STEP).step_by(5).filter(|&x| x < page.width as i32);
        let dark = |y: i32| xs.clone().filter(|&x| page.pixels[y as usize * page.width + x as usize] < 150).count() as i64;
        (y..y + STEP).step_by(5).filter(|&y| y < page.height as i32).map(dark).sum::<i64>() * 25
    };
    let (left, top) = (26, PAGE_TOP + 24);
    let (across, down) = ((SHEET_W / STEP) as usize, ((PAGE_BOTTOM - top) / STEP + 1) as usize);
    let ink: Vec<i64> = (0..across * down).map(|i| ink_at(left + (i % across) as i32 * STEP, top + (i / across) as i32 * STEP)).collect();
    let mut best = (i64::MAX, Rect::new((SHEET_W - w) / 2, PAGE_BOTTOM - h - 20, w, h));
    for y in (top..=PAGE_BOTTOM - 10 - h).step_by(STEP as usize) {
        for x in (left..=SHEET_W - 26 - w).step_by(STEP as usize) {
            let r = Rect::new(x, y, w, h);
            let covered: i64 = keep_free
                .iter()
                .map(|&k| {
                    let o = overlap(grown(k, 24), r);
                    o.w as i64 * o.h as i64
                })
                .sum();
            let (col, row) = (((x - left) / STEP) as usize, ((y - top) / STEP) as usize);
            let cells = |n: i32| ((n + STEP - 1) / STEP) as usize;
            let hidden: i64 = (row..(row + cells(h)).min(down)).map(|j| ink[j * across + col..j * across + (col + cells(w)).min(across)].iter().sum::<i64>()).sum();
            let (dx, dy) = ((x + w / 2 - spot.x - spot.w / 2) as i64, (y + h / 2 - spot.y - spot.h / 2) as i64);
            let cost = covered * 1000 + hidden * 40 + dx * dx + dy * dy;
            if cost < best.0 {
                best = (cost, r);
            }
        }
    }
    best.1
}

/// A stroke of the writing pen, with a light edge so that it shows on dark parts too.
fn paint_note(canvas: &mut Canvas, note: &[(i32, i32)], thick: i32) {
    for (color, w) in [(WHITE, thick + 10), (BLACK, thick)] {
        if let [(x, y)] = note {
            canvas.fill_circle(*x, *y, w / 2, color);
        }
        for p in note.windows(2) {
            canvas.draw_thick_line(p[0].0, p[0].1, p[1].0, p[1].1, w, color);
        }
    }
}

const RING_PEN: i32 = 10;
const WORD_PEN: i32 = 7;

/// The writing alone, black on white, for the reader.
fn writing(words: &[Note]) -> Option<Canvas> {
    let area = grown(bounds_of_all(words)?, 40);
    let mut page = Canvas::new(area.w as usize, area.h as usize);
    for note in words {
        let moved: Note = note.iter().map(|&(x, y)| (x - area.x, y - area.y)).collect();
        if let [(x, y)] = moved[..] {
            page.fill_circle(x, y, WORD_PEN / 2 + 1, BLACK);
        }
        for p in moved.windows(2) {
            page.draw_thick_line(p[0].0, p[0].1, p[1].0, p[1].1, WORD_PEN, BLACK);
        }
    }
    // A sheet full of large writing need not travel in full size.
    let long = page.width.max(page.height);
    if long > 1400 {
        page = page.resized(page.width * 1400 / long, page.height * 1400 / long);
    }
    Some(page)
}

struct ChangeJob {
    /// The picture, with the owner's drawing in it.
    art: Canvas,
    /// Circles in picture coordinates.
    rings: Vec<Note>,
    drawn: Option<Canvas>,
    want: String,
    title: String,
    /// What was drawn, black on the faded picture, so that it can be told what it is.
    pale: Option<Canvas>,
}

impl ChangeJob {
    /// Asks for the change and puts it into the picture.
    fn run(self, client: &mut BridgeClient, cfg: &ShellConfig) -> Result<Canvas, String> {
        let marks = self.drawn.is_some();
        if self.rings.is_empty() && !marks {
            let cut = self.art.resized(SENT.0, SENT.1).encode_png()?;
            let new = client.art_change(cfg, &ArtChange { cut: &cut, mask: None, marked: None, want: &self.want, marks, place: "", title: &self.title })?;
            return Ok(Canvas::decode_image(&new)?.resized(SHEET_W as usize, SHEET_H as usize));
        }
        let mut mask = self.drawn.unwrap_or_else(|| {
            let mut m = Canvas::new(SHEET_W as usize, SHEET_H as usize);
            m.clear(BLACK);
            m
        });
        for ring in &self.rings {
            mask.fill_poly(ring, WHITE);
        }
        let spot = white_bounds(&mask).ok_or("There is nothing inside the circle")?;
        let area = window_around(spot);
        let cut = self.art.crop(area);
        let marked = (!marks).then(|| {
            let mut m = cut.clone();
            for ring in &self.rings {
                let moved: Note = ring.iter().map(|&(x, y)| (x - area.x, y - area.y)).collect();
                paint_note(&mut m, &moved, RING_PEN);
            }
            m.fitted(m.width.min(900), m.height.min(900))
        });
        let marked = marked.or_else(|| {
            let m = self.pale.as_ref()?.crop(area);
            Some(m.fitted(m.width.min(900), m.height.min(900)))
        });
        let marked = marked.map(|m| m.encode_png()).transpose()?;
        let (cut, mask) = (cut.encode_png()?, mask.crop(area).encode_mask()?);
        let new = client.art_change(cfg, &ArtChange { cut: &cut, mask: Some(&mask), marked: marked.as_deref(), want: &self.want, marks, place: place_in(area, spot), title: &self.title })?;
        let new = Canvas::decode_image(&new)?;
        if (new.width as i32, new.height as i32) != (area.w, area.h) {
            return Err("The changed part came back in another size".to_string());
        }
        let mut art = self.art;
        art.put(&new, area.x, area.y);
        Ok(art)
    }
}

/// From which brightness on the picture is bare paper. Read from its border, where the model paints
/// the paper lighter or darker from one picture to the next.
fn paper_from(art: &Canvas) -> u32 {
    const RIM: usize = 24;
    let (w, h) = (art.width, art.height);
    let (mut bright, mut all) = ([0u32; 256], 0u32);
    for y in 0..h {
        let row = &art.pixels[y * w..(y + 1) * w];
        let sides = if y < RIM || y + RIM >= h { [row, &[]] } else { [&row[..RIM.min(w)], &row[w - RIM.min(w)..]] };
        for &v in sides.into_iter().flatten() {
            bright[v as usize] += 1;
            all += 1;
        }
    }
    let paper: u32 = bright[216..].iter().sum();
    if paper * 2 < all {
        return 244;
    }
    let mut seen = 0;
    let dark_end = (216..=255).find(|&v| {
        seen += bright[v];
        seen * 20 > paper
    });
    (dark_end.unwrap_or(244) as u32).clamp(226, 244)
}

/// The picture with bare paper as white as the page, or it would lie there as a pale gray block.
fn on_white(art: &Canvas) -> Canvas {
    let mut shown = art.clone();
    let from = paper_from(art) - 24;
    shown.pixels.iter_mut().filter(|v| **v as u32 > from).for_each(|v| *v = (from + (*v as u32 - from) * (255 - from) / 24).min(255) as u8);
    shown
}

/// The picture as the panel shows it, in 16 grays.
fn on_screen(art: &Canvas) -> Canvas {
    on_white(art).sixteen_grays()
}

/// Lighter, so that the lines drawn over it stand out.
fn lightened(art: &Canvas) -> Canvas {
    let mut light = art.clone();
    light.pixels.iter_mut().for_each(|v| *v = 255 - (255 - *v) / 3);
    light.sixteen_grays()
}

fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325u64 ^ bytes.len() as u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3)) >> 12
}

/// The sketch of the screen before this one: its strokes become ink lines.
fn from_old_strokes(old: &[Stroke]) -> Vec<Mark> {
    let low = old.iter().flat_map(|s| &s.points).map(|p| p.1).max().unwrap_or(0);
    let scale = if low > SHEET_H { SHEET_H as f32 / (low + 40) as f32 } else { 1.0 };
    let aside = (SHEET_W as f32 * (1.0 - scale) / 2.0) as i32;
    old.iter()
        .map(|s| {
            let thick = s.points.first().map_or(8, |p| p.2);
            let tool = match s.color {
                WHITE => Tool::Eraser,
                BLACK => Tool::Ink,
                _ => Tool::Marker,
            };
            let size = if tool == Tool::Marker { 0 } else { (thick / 8).clamp(0, 2) as u8 };
            let points: Vec<_> = s.points.iter().map(|p| ((p.0 as f32 * scale) as i32 + aside, (p.1 as f32 * scale) as i32, 700)).collect();
            Mark::from_points(tool, size, &points)
        })
        .collect()
}

// ---- The screen --------------------------------------------------------------

const UNDO_AT: Rect = Rect::new(1204, 22, 110, 82);
const REDO_AT: Rect = Rect::new(1328, 22, 110, 82);
const NEW_AT: Rect = Rect::new(1456, 22, 180, 82);
const GALLERY_AT: Rect = Rect::new(1650, 22, 184, 82);
const SAY_AT: Rect = Rect::new(1350, 150, 484, 147);

fn tool_at(i: usize) -> Rect {
    Rect::new(26 + i as i32 * 166, 150, 152, 147)
}

fn size_at(i: usize) -> Rect {
    Rect::new(1050 + i as i32 * 92, 150, 80, 147)
}

fn proof_at(i: usize) -> Rect {
    Rect::new(26 + i as i32 * (CARD_W + 24), STRIP_TOP + 92, CARD_W, CARD_H)
}

/// The writing pen first, then the tools. The middle of each pen in the tray.
fn tray_pen_x(i: usize) -> i32 {
    352 + i as i32 * 126
}

fn draw_undo_arrow(canvas: &mut Canvas, face: Rect, forward: bool, color: u8) {
    let (cx, cy) = (face.x + face.w / 2, face.y + face.h / 2);
    let x = |v: i32| if forward { cx - v } else { cx + v };
    for (a, b) in [((-21, -7), (-9, -19)), ((-21, -7), (-9, 5)), ((-20, -7), (7, -7)), ((7, 17), (-6, 17))] {
        canvas.draw_thick_line(x(a.0), cy + a.1, x(b.0), cy + b.1, 5, color);
    }
    let bow: Vec<_> = (0..=10)
        .map(|i| {
            let t = (i as f32 / 10.0 - 0.5) * std::f32::consts::PI;
            (x(7 + (12.0 * t.cos()) as i32), cy + 5 + (12.0 * t.sin()) as i32)
        })
        .collect();
    for p in bow.windows(2) {
        canvas.draw_thick_line(p[0].0, p[0].1, p[1].0, p[1].1, 5, color);
    }
}

fn outlined(canvas: &mut Canvas, points: &[(i32, i32)], fill: u8) {
    canvas.fill_poly(points, fill);
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        canvas.draw_thick_line(a.0, a.1, b.0, b.1, 4, BLACK);
    }
}

/// A pen standing in the tray, its tip at `y`.
fn draw_tray_pen(canvas: &mut Canvas, tool: Option<Tool>, x: i32, y: i32) {
    let low = 2452;
    let at = |points: &[(i32, i32)]| -> Vec<(i32, i32)> { points.iter().map(|p| (x + p.0, if p.1 == 999 { low } else { y + p.1 })).collect() };
    let mut shape = |points: &[(i32, i32)], fill: u8| outlined(canvas, &at(points), fill);
    match tool {
        None => {
            shape(&[(-30, 86), (30, 86), (30, 999), (-30, 999)], 0x1A);
            shape(&[(0, 0), (22, 86), (-22, 86)], WHITE);
            canvas.draw_thick_line(x, y + 6, x, y + 62, 3, BLACK);
            canvas.fill_circle(x, y + 62, 7, BLACK);
        }
        Some(Tool::Pencil) => {
            shape(&[(-35, 104), (35, 104), (35, 999), (-35, 999)], 0xB4);
            shape(&[(0, 0), (35, 104), (-35, 104)], WHITE);
            shape(&[(0, 0), (13, 38), (-13, 38)], 0x1A);
            for dx in [-12, 12] {
                canvas.draw_thick_line(x + dx, y + 106, x + dx, low, 3, BLACK);
            }
        }
        Some(Tool::Ink) => {
            shape(&[(-26, 74), (26, 74), (26, 999), (-26, 999)], WHITE);
            shape(&[(-10, 34), (10, 34), (18, 74), (-18, 74)], 0xB4);
            shape(&[(-3, 0), (3, 0), (4, 34), (-4, 34)], 0x1A);
        }
        Some(Tool::Brush) => {
            shape(&[(-32, 124), (32, 124), (32, 999), (-32, 999)], PANEL);
            shape(&[(0, 0), (9, 44), (26, 84), (30, 124), (-30, 124), (-26, 84), (-9, 44)], 0x1A);
        }
        Some(Tool::Marker) => {
            shape(&[(-43, 88), (43, 88), (43, 999), (-43, 999)], WHITE);
            shape(&[(-20, 24), (22, 2), (27, 88), (-25, 88)], 0x86);
        }
        Some(Tool::Shade) => {
            shape(&[(-32, 76), (32, 76), (32, 999), (-32, 999)], 0xF0);
            shape(&[(0, 10), (15, 17), (27, 38), (32, 76), (-32, 76), (-27, 38), (-15, 17)], 0x98);
            canvas.draw_thick_line(x - 30, y + 116, x + 30, y + 98, 3, BLACK);
        }
        _ => {
            let body = Rect::new(x - 46, y + 12, 92, low - y);
            canvas.fill_rounded_rect(body, 14, WHITE, Some((4, BLACK)));
            canvas.fill_rect(Rect::new(x - 44, y + 100, 88, low - y - 100), 0x78);
            canvas.fill_rect(Rect::new(x - 44, y + 98, 88, 4), BLACK);
        }
    }
}

impl App {
    fn art_ready(&self) -> bool {
        self.art.loaded
    }

    /// Brings back the sketch and the page as they were left.
    fn art_load(&mut self) {
        if self.art_ready() {
            return;
        }
        let art = &mut self.art;
        art.loaded = true;
        let saved = self.store.load_text(SKETCH_FILE).and_then(|s| serde_json::from_str::<SavedSketch>(&s).ok());
        match saved {
            Some(saved) => {
                let png = self.store.load_blob(SKETCH_PICTURE).filter(|b| fingerprint(b) == saved.picture);
                let picture = png.and_then(|b| Canvas::decode_image(&b).ok());
                let marks = saved.marks;
                if !picture.is_some_and(|p| art.sketch.restore(&p, marks.clone())) {
                    art.sketch.redraw(marks);
                }
                art.said = saved.said;
                art.title = saved.title;
                art.style = saved.style;
                art.tool = saved.tool.filter(|t| TOOLS.contains(t)).unwrap_or(Tool::Pencil);
                for (size, old) in art.sizes.iter_mut().zip(saved.sizes) {
                    *size = old.min(2);
                }
                art.under = self.store.load_blob(UNDER_PICTURE).and_then(|b| Canvas::decode_image(&b).ok()).filter(|c| c.width as i32 == SHEET_W && c.height as i32 == SHEET_H);
            }
            None => art.sketch.redraw(from_old_strokes(&self.store.load_strokes("art"))),
        }
        if let (meta, Some(picture)) = self.store.load_cached_art() {
            let over = self.store.load_text(OVER_FILE).and_then(|s| serde_json::from_str::<Vec<Mark>>(&s).ok());
            let (title, id) = meta.map(|m| (m.title, m.id)).unwrap_or_default();
            art.set_page(picture.fitted(SHEET_W as usize, SHEET_H as usize), title, id);
            art.over.redraw(over.unwrap_or_default());
            art.page = ArtPage::Sketch;
        }
        // A sketch from last time has no proofs yet.
        art.changed = !art.sketch.is_blank();
        art.rested = Some(Instant::now());
    }

    pub fn show_art(&mut self, display: &mut Display) {
        self.art_load();
        self.screen = Screen::Art;
        self.render(display, Waveform::Gc16Full);
    }

    /// Whether nothing is under way or about to start on the Art screen.
    pub fn art_idle(&self) -> bool {
        let art = &self.art;
        let asking = !art.wish_seen && art.card == Card::None;
        let proofs = art.alive.load(Ordering::Relaxed) || (art.changed && !art.paused && self.screen == Screen::Art && art.page == ArtPage::Sketch && !self.cfg.air_gap);
        let gallery = self.screen == Screen::Gallery && (art.gallery_loading || art.gallery.iter().take(GALLERY_COLUMNS * GALLERY_ROWS).any(|m| !art.thumbs.contains_key(&m.id)));
        art.pen_on.is_none() && art.dotted.is_none() && !asking && !proofs && !gallery && !matches!(art.card, Card::Working | Card::Reading { .. })
    }

    pub fn has_art_page(&self) -> bool {
        self.art.has_page()
    }

    /// Keeps the drawing on the device. Writing happens beside the pen unless `wait` is set.
    pub(super) fn art_store(&mut self, wait: bool) {
        if !self.art_ready() || !std::mem::take(&mut self.art.dirty) {
            if wait {
                // Lets a write that is under way finish before the program ends.
                drop(self.art.saving.lock());
            }
            return;
        }
        let art = &mut self.art;
        art.save_no += 1;
        let no = art.save_no;
        let saved = SavedSketch {
            said: art.said.clone(),
            title: art.title.clone(),
            style: art.style.clone(),
            tool: Some(art.tool),
            sizes: art.sizes.to_vec(),
            marks: art.sketch.marks.clone(),
            picture: 0,
        };
        let sketch = art.sketch.picture(None);
        let over = art.over.marks.clone();
        let store = self.store.clone();
        let saving = art.saving.clone();
        let work = move || {
            let mut saved = saved;
            let Ok(mut newest) = saving.lock() else { return };
            if *newest > no {
                return;
            }
            *newest = no;
            if let Ok(png) = sketch.encode_png() {
                saved.picture = fingerprint(&png);
                store.save_blob(SKETCH_PICTURE, &png);
            }
            if let Ok(text) = serde_json::to_string(&saved) {
                store.save_text(SKETCH_FILE, &text);
            }
            if let Ok(text) = serde_json::to_string(&over) {
                store.save_text(OVER_FILE, &text);
            }
        };
        if wait {
            work();
        } else {
            std::thread::spawn(work);
        }
    }

    /// Keeps the picture of the full page on the device.
    fn art_store_page(&self) {
        let Some(art) = self.art.full.art.clone() else { return };
        let meta = ArtworkMeta { id: self.art.full.id.clone(), title: self.art.full.title.clone(), has_image: true };
        let store = self.store.clone();
        std::thread::spawn(move || {
            if let Ok(png) = art.encode_png() {
                store.save_cached_art(Some(&meta), Some(&png));
            }
        });
    }

    /// Runs `work` beside the drawing. It gets a bridge client of its own.
    fn art_beside(&self, work: impl FnOnce(&mut BridgeClient, &ShellConfig, &Sender<ArtMsg>) + Send + 'static) {
        let (cfg, base, tx) = (self.cfg.clone(), self.bridge.cached_base(), self.art.tx.clone());
        std::thread::spawn(move || work(&mut BridgeClient::with_cached_base(base), &cfg, &tx));
    }

    // ---- Drawing the screen ----

    pub(super) fn draw_art(&mut self, canvas: &mut Canvas, w: i32, _h: i32) {
        self.art_load();
        if self.art.swatches.is_empty() {
            self.art.swatches = TOOLS.iter().take(5).map(|&t| swatch(t)).collect();
        }
        match self.art.page {
            ArtPage::Sketch => self.draw_art_sketch(canvas, w),
            ArtPage::Full => self.draw_art_page(canvas, w),
        }
    }

    fn art_key(&mut self, canvas: &mut Canvas, rect: Rect, label: &str, size: f32, dark: bool, key: ArtKey) {
        self.draw_key(canvas, rect, label, size, dark);
        self.buttons.push(HitButton { rect, action: BtnAction::Art(key) });
    }

    fn art_undo_keys(&mut self, canvas: &mut Canvas, undo: Rect, redo: Rect) {
        for (rect, forward, key) in [(undo, false, ArtKey::Undo), (redo, true, ArtKey::Redo)] {
            let face = self.draw_key_blank(canvas, rect, false);
            draw_undo_arrow(canvas, face, forward, BLACK);
            self.buttons.push(HitButton { rect, action: BtnAction::Art(key) });
        }
    }

    fn draw_art_sketch(&mut self, canvas: &mut Canvas, w: i32) {
        self.draw_panel(canvas, Rect::new(0, 0, w, HEAD_H));
        self.draw_button(canvas, Rect::new(28, 22, 210, 82), "< Home", false, BtnAction::GoHome);
        let title = if !self.art.title.is_empty() { self.art.title.clone() } else { "New drawing".to_string() };
        self.draw_strip_text(canvas, STRIP_TEXT_LEFT, UNDO_AT.x - 20, &title, "Four proofs, redrawn when you rest the pen");
        self.art_undo_keys(canvas, UNDO_AT, REDO_AT);
        self.art_key(canvas, NEW_AT, "New", 30.0, false, ArtKey::New);
        self.art_key(canvas, GALLERY_AT, "Gallery", 30.0, false, ArtKey::Gallery);

        for (i, tool) in TOOLS.into_iter().enumerate() {
            let rect = tool_at(i);
            let on = self.art.tool == tool;
            let face = self.draw_key_blank(canvas, rect, on);
            let color = if on { WHITE } else { BLACK };
            if tool == Tool::Eraser {
                draw_eraser(canvas, face.x + face.w / 2, face.y + 50, color);
            } else {
                let sample = &self.art.swatches[i];
                let (left, top) = (face.x + (face.w - sample.width as i32) / 2, face.y + 24);
                for (n, &v) in sample.pixels.iter().enumerate() {
                    canvas.blend_pixel(left + (n % sample.width) as i32, top + (n / sample.width) as i32, color, 255 - v);
                }
            }
            self.fonts.draw_centered(canvas, face.x + face.w / 2, face.y + face.h - 38, tool.label(), 27.0, true, color, Some(face.w - 8));
            self.buttons.push(HitButton { rect, action: BtnAction::Art(ArtKey::Tool(tool)) });
        }
        let size = self.art.size(self.art.tool) as usize;
        for (i, r) in [5, 10, 19].into_iter().enumerate() {
            let rect = size_at(i);
            let face = self.draw_key_blank(canvas, rect, size == i);
            canvas.fill_circle(face.x + face.w / 2, face.y + face.h / 2, r, if size == i { WHITE } else { BLACK });
            self.buttons.push(HitButton { rect, action: BtnAction::Art(ArtKey::Size(i as u8)) });
        }
        self.draw_art_say(canvas);

        canvas.fill_rect(Rect::new(0, SKETCH_TOP - 3, w, 3), KEY_EDGE);
        self.canvas_rect = Rect::new(0, SKETCH_TOP, SHEET_W, SHEET_H);
        let art = &self.art;
        art.sketch.paint(canvas, 0, SKETCH_TOP, art.sketch.whole(), art.under.as_ref());
        if art.sketch.is_blank() && art.under.is_none() {
            self.fonts.draw_centered(canvas, w / 2, hint_at().y + hint_at().h / 2, "Draw here. Press harder for darker lines.", 32.0, false, MID_GRAY, Some(w - 200));
        }
        self.draw_art_strip(canvas, w);
    }

    /// The box that says what the drawing shows, in the owner's words or in the bridge's guess.
    fn draw_art_say(&mut self, canvas: &mut Canvas) {
        let mut rect = SAY_AT;
        if self.art.under.is_some() {
            rect.h = 68;
            self.art_key(canvas, Rect::new(rect.x, rect.y + 79, rect.w, 68), "Hide the picture below", 25.0, false, ArtKey::HideTrace);
        }
        let face = self.draw_key_blank(canvas, rect, false);
        let (cx, cy) = (face.x + face.w / 2, face.y + face.h / 2);
        let known = if self.art.said.is_empty() { self.art.title.clone() } else { self.art.said.clone() };
        if known.is_empty() {
            self.fonts.draw_centered(canvas, cx, cy, "Say what it is…", 32.0, false, DARK_GRAY, Some(face.w - 30));
        } else if rect.h < 100 {
            self.fonts.draw_centered(canvas, cx, cy, &known, 28.0, true, BLACK, Some(face.w - 30));
        } else {
            let mut lines = self.fonts.wrap_lines(&known, 30.0, true, face.w - 40);
            if lines.len() > 2 {
                lines.truncate(2);
                lines[1].push('…');
            }
            let top = cy - 22 - (lines.len() as i32 - 1) * 18;
            for (i, line) in lines.iter().enumerate() {
                self.fonts.draw_centered(canvas, cx, top + i as i32 * 36, line, 30.0, true, BLACK, Some(face.w - 30));
            }
            let note = if self.art.said.is_empty() { "NOT RIGHT? TAP TO SAY IT" } else { "TAP TO CHANGE" };
            self.fonts.draw_mono_text(canvas, cx - self.fonts.measure_mono_width(note, 20.0) / 2, face.y + face.h - 40, note, 20.0, DARK_GRAY, None);
        }
        self.buttons.push(HitButton { rect, action: BtnAction::Art(ArtKey::Say) });
    }

    fn art_status(&self) -> String {
        let art = &self.art;
        if let Some((word, _)) = &art.word {
            return word.clone();
        }
        if self.cfg.air_gap {
            return "Offline. The sketch is kept on this tablet".to_string();
        }
        if !art.trouble.is_empty() {
            return art.trouble.clone();
        }
        if art.proofs.iter().any(|p| !p.state.is_empty() && p.state != "ready" && p.state != "failed") {
            let done = art.proofs.iter().filter(|p| p.state == "ready").count();
            return match art.painting() {
                Some(i) => format!("Drawing the {} proof, {} of 4", STYLES[i].1.to_lowercase(), done + 1),
                None => "Looking at your sketch".to_string(),
            };
        }
        if art.paused {
            return "Paused. Tap Redraw for new proofs".to_string();
        }
        if art.proofs.iter().any(|p| p.thumb.is_some()) {
            return "Tap one to make it the full page".to_string();
        }
        "Your proofs show up here".to_string()
    }

    fn draw_art_strip(&mut self, canvas: &mut Canvas, w: i32) {
        self.draw_panel(canvas, Rect::new(0, STRIP_TOP, w, DEFAULT_H - STRIP_TOP));
        canvas.fill_rect(Rect::new(0, STRIP_TOP, w, 3), KEY_EDGE);
        let mut x = w - 26;
        let mut keys = vec![(if self.art.paused { "Go on" } else { "Pause" }, 150, ArtKey::Pause), ("Redraw", 170, ArtKey::Redraw)];
        if self.art.has_page() {
            keys.push(("Back to the page", 290, ArtKey::ToPage));
        }
        for (label, kw, key) in keys {
            x -= kw;
            self.art_key(canvas, Rect::new(x, STRIP_TOP + 14, kw, 64), label, 26.0, false, key);
            x -= 14;
        }
        let status = self.art_status().to_uppercase();
        self.fonts.draw_mono_text(canvas, 28, STRIP_TOP + 35, &status, 23.0, 0x33, Some(x - 40));

        for (i, (id, label)) in STYLES.into_iter().enumerate() {
            let rect = proof_at(i);
            let proof = &self.art.proofs[i];
            let last = self.art.style == id && proof.thumb.is_some();
            let face = self.draw_key_blank(canvas, rect, false);
            let frame = if last { 7 } else { 0 };
            let picture = Rect::new(face.x + 7, face.y + 7, THUMB.0 as i32, THUMB.1 as i32);
            let (cx, cy) = (picture.x + picture.w / 2, picture.y + picture.h / 2);
            let now = match proof.state.as_str() {
                "painting" => "Drawing…",
                "waiting" => "Waiting",
                "failed" if proof.thumb.is_none() => "No picture",
                _ => "",
            };
            if let Some(thumb) = &proof.thumb {
                canvas.put(thumb, picture.x, picture.y);
                self.buttons.push(HitButton { rect, action: BtnAction::Art(ArtKey::Open(i)) });
            } else {
                self.fonts.draw_centered(canvas, cx, cy, now, 28.0, false, DARK_GRAY, Some(picture.w - 20));
            }
            let line = picture.y + picture.h;
            canvas.fill_rect(Rect::new(face.x + 2, line, face.w - 4, 2), KEY_EDGE);
            let label = if proof.thumb.is_some() && proof.state == "painting" { format!("{label}, new one coming") } else { label.to_string() };
            self.fonts.draw_centered(canvas, cx, (line + face.y + face.h) / 2, &label, 31.0, true, BLACK, Some(face.w - 20));
            if frame > 0 {
                canvas.stroke_rect(Rect::new(face.x, face.y, face.w, face.h), frame, BLACK);
            }
        }
    }

    fn draw_art_page(&mut self, canvas: &mut Canvas, w: i32) {
        self.canvas_rect = Rect::new(0, HEAD_H, w, PAGE_BOTTOM - HEAD_H);
        self.draw_button(canvas, Rect::new(26, 24, 170, 84), "< Home", false, BtnAction::GoHome);
        self.art_key(canvas, Rect::new(210, 24, 170, 84), "Sketch", 30.0, false, ArtKey::ToSketch);
        self.art_key(canvas, Rect::new(w - 210, 24, 184, 84), "Gallery", 30.0, false, ArtKey::Gallery);
        let title = self.art.full.title.clone();
        self.fonts.draw_text(canvas, 412, 26, &title, 36.0, true, BLACK, Some(w - 640));
        let hint = if self.art.change_pen { "Circle a spot and write what should change there" } else { "Draw into the picture, then tap Make art" };
        self.fonts.draw_mono_text(canvas, 412, 76, hint, 22.0, DARK_GRAY, Some(w - 640));

        self.paint_art_page(canvas, Rect::new(0, HEAD_H, w, PAGE_BOTTOM - HEAD_H));
        self.draw_art_tray(canvas, w);
        self.draw_art_card(canvas);
    }

    /// The picture, the drawing in it and the writing over it, inside `area` of the screen.
    fn paint_art_page(&self, canvas: &mut Canvas, area: Rect) {
        let art = &self.art;
        canvas.fill_rect(area, WHITE);
        art.over.paint(canvas, 0, PAGE_TOP, Rect::new(area.x, area.y - PAGE_TOP, area.w, area.h), art.full.shown.as_ref());
        for note in art.working.iter().chain(&art.notes) {
            let thick = if is_ring(note) { RING_PEN } else { WORD_PEN };
            if overlap(grown(bounds_of(note), thick + 8), area).w > 0 {
                paint_note(canvas, note, thick);
            }
        }
        let say = match (&art.word, &art.card) {
            (Some((word, _)), _) => word.clone(),
            (_, Card::Working) => "Changing the picture, a few seconds…".to_string(),
            (_, Card::Reading { .. }) => "Reading your note…".to_string(),
            _ => return,
        };
        let pill = pill_at();
        canvas.fill_rounded_rect(pill, 16, BLACK, Some((3, WHITE)));
        self.fonts.draw_centered(canvas, pill.x + pill.w / 2, pill.y + pill.h / 2, &say, 28.0, true, WHITE, Some(pill.w - 40));
    }

    fn draw_art_tray(&mut self, canvas: &mut Canvas, w: i32) {
        canvas.fill_rect(Rect::new(0, PAGE_BOTTOM, w, TRAY_TOP - PAGE_BOTTOM), WHITE);
        self.draw_panel(canvas, Rect::new(0, TRAY_TOP, w, DEFAULT_H - TRAY_TOP));
        canvas.fill_rect(Rect::new(0, TRAY_TOP, w, 3), KEY_EDGE);
        self.art_undo_keys(canvas, Rect::new(26, TRAY_TOP + 26, 112, 90), Rect::new(150, TRAY_TOP + 26, 112, 90));
        let pens = std::iter::once(None).chain(TOOLS.into_iter().map(Some));
        for (i, tool) in pens.enumerate() {
            let x = tray_pen_x(i);
            let on = match tool {
                None => self.art.change_pen,
                Some(t) => !self.art.change_pen && self.art.tool == t,
            };
            draw_tray_pen(canvas, tool, x, if on { 2226 } else { 2282 });
            if let Some(t) = tool.filter(|_| on) {
                canvas.fill_circle(x + 50, 2262, [5, 9, 15][self.art.size(t) as usize], BLACK);
            }
            let key = tool.map_or(ArtKey::ChangePen, ArtKey::Tool);
            self.buttons.push(HitButton { rect: Rect::new(x - 62, PAGE_BOTTOM + 6, 124, DEFAULT_H - PAGE_BOTTOM - 6), action: BtnAction::Art(key) });
        }
        canvas.fill_rect(Rect::new(270, 2440, 916, 37), PANEL);
        canvas.fill_rect(Rect::new(270, 2440, 916, 3), KEY_EDGE);
        for (i, label) in std::iter::once("CHANGE").chain(TOOLS.into_iter().map(|t| t.label())).enumerate() {
            let label = label.to_uppercase();
            let on = if i == 0 { self.art.change_pen } else { !self.art.change_pen && self.art.tool == TOOLS[i - 1] };
            let tw = self.fonts.measure_mono_width(&label, 21.0);
            let x = tray_pen_x(i) - tw / 2;
            if on {
                canvas.fill_rounded_rect(Rect::new(x - 8, 2445, tw + 16, 30), 6, BLACK, None);
            }
            self.fonts.draw_mono_text(canvas, x, 2449, &label, 21.0, if on { WHITE } else { 0x33 }, None);
        }
        self.art_key(canvas, Rect::new(1200, TRAY_TOP + 26, 140, 90), "Trace", 29.0, false, ArtKey::Trace);
        self.draw_button(canvas, Rect::new(1352, TRAY_TOP + 26, 250, 90), "Set as Home", false, BtnAction::ArtSetHome);
        self.art_key(canvas, Rect::new(1614, TRAY_TOP + 26, 220, 90), "Make art", 32.0, true, ArtKey::Make);
    }

    fn draw_art_card(&mut self, canvas: &mut Canvas) {
        let (title, line, go) = match &self.art.card {
            Card::Ask { text } => {
                let spot = !sort_notes(&self.art.notes).0.is_empty();
                (if spot { "Change only this spot?" } else { "Change the whole picture?" }, format!("I read: “{text}”"), true)
            }
            Card::What => ("What should change here?", "Write it next to the circle, or type it.".to_string(), false),
            _ => return,
        };
        let (w, h) = (820, 296);
        let (rings, words) = sort_notes(&self.art.notes);
        let free: Vec<Rect> = [bounds_of_all(&rings), bounds_of_all(&words)].into_iter().flatten().collect();
        let near = free.first().copied().unwrap_or(Rect::new(SHEET_W / 2, PAGE_TOP + SHEET_H / 2, 1, 1));
        let r = card_place(w, h, near, &free, Some(canvas));
        self.art.card_rect = r;
        canvas.fill_rect(grown(r, 5), WHITE);
        canvas.fill_rounded_rect(Rect::new(r.x, r.y + 8, r.w, r.h - 8), 18, 0x8A, None);
        canvas.fill_rounded_rect(Rect::new(r.x, r.y, r.w, r.h - 8), 18, WHITE, Some((3, BLACK)));
        self.buttons.push(HitButton { rect: r, action: BtnAction::Art(ArtKey::Nothing) });
        self.fonts.draw_text(canvas, r.x + 34, r.y + 30, title, 42.0, true, BLACK, Some(r.w - 68));
        self.fonts.draw_text(canvas, r.x + 34, r.y + 100, &line, 34.0, false, 0x22, Some(r.w - 68));
        let y = r.y + 172;
        let mut x = r.x + 32;
        let keys = if go {
            vec![("Change it", 320, true, ArtKey::CardGo), ("Type", 170, false, ArtKey::CardType), ("Not now", 234, false, ArtKey::CardLater)]
        } else {
            vec![("Type it", 370, true, ArtKey::CardType), ("Not now", 370, false, ArtKey::CardLater)]
        };
        // The keys lie over the card, so they have to be found before it.
        let under = self.buttons.pop();
        for (label, kw, dark, key) in keys {
            self.art_key(canvas, Rect::new(x, y, kw, 92), label, 32.0, dark, key);
            x += kw + 16;
        }
        let card_keys = self.buttons.split_off(self.buttons.len() - if go { 3 } else { 2 });
        self.buttons.splice(0..0, card_keys.into_iter().chain(under));
    }

    pub(super) fn draw_gallery(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        self.art_load();
        let per_page = GALLERY_COLUMNS * GALLERY_ROWS;
        let total = self.art.gallery.len();
        let pages = total.div_ceil(per_page).max(1);
        self.art.gallery_page = self.art.gallery_page.min(pages - 1);
        let page = self.art.gallery_page;
        let sub = match total {
            0 => String::new(),
            1 => "1 picture".to_string(),
            n if pages > 1 => format!("{n} pictures, page {} of {pages}", page + 1),
            n => format!("{n} pictures"),
        };
        self.draw_header(canvas, w, Some(("< Back", BtnAction::OpenArtStudio)), "Gallery", &sub, None);
        if pages > 1 {
            self.art_key(canvas, Rect::new(w - 408, 22, 180, 82), "< Newer", 28.0, false, ArtKey::GalleryPage(-1));
            self.art_key(canvas, Rect::new(w - 212, 22, 184, 82), "Older >", 28.0, false, ArtKey::GalleryPage(1));
        }
        if total == 0 {
            let say = if self.art.gallery_loading { "Looking for your pictures…" } else { "No pictures yet. Open a proof and it is kept here." };
            self.fonts.draw_centered(canvas, w / 2, h / 2, say, 36.0, false, DARK_GRAY, Some(w - 120));
        }
        let shown: Vec<ArtworkMeta> = self.art.gallery.iter().skip(page * per_page).take(per_page).cloned().collect();
        for (i, meta) in shown.into_iter().enumerate() {
            let rect = gallery_at(i);
            let face = self.draw_key_blank(canvas, rect, false);
            let picture = Rect::new(face.x + 7, face.y + 7, GALLERY_THUMB.0 as i32, GALLERY_THUMB.1 as i32);
            match self.art.thumbs.get(&meta.id) {
                Some(thumb) => canvas.put(thumb, picture.x, picture.y),
                None => self.fonts.draw_centered(canvas, picture.x + picture.w / 2, picture.y + picture.h / 2, "Loading…", 26.0, false, MID_GRAY, None),
            }
            let line = picture.y + picture.h;
            canvas.fill_rect(Rect::new(face.x + 2, line, face.w - 4, 2), KEY_EDGE);
            let title = if meta.title.is_empty() { "Untitled" } else { &meta.title };
            self.fonts.draw_centered(canvas, face.x + face.w / 2, (line + face.y + face.h) / 2, title, 28.0, true, BLACK, Some(face.w - 28));
            self.buttons.push(HitButton { rect, action: BtnAction::SelectArtwork(meta.id) });
        }
        if let Some((word, _)) = &self.art.word {
            let pill = Rect::new(430, h - 96, 1000, 76);
            canvas.fill_rounded_rect(pill, 16, BLACK, Some((3, WHITE)));
            self.fonts.draw_centered(canvas, pill.x + pill.w / 2, pill.y + pill.h / 2, word, 28.0, true, WHITE, Some(pill.w - 40));
        }
    }

    // ---- The pen ----

    pub(super) fn art_pen_down(&mut self, x: i32, y: i32, pressure: f32, end: PenTool, display: &mut Display) {
        let press = feel(pressure);
        let rubber = matches!(end, PenTool::Eraser);
        self.art.rested = None;
        self.art.pen_on = Some(self.art.page);
        if self.art.page == ArtPage::Sketch {
            self.art.end_round();
            let tool = if rubber { Tool::Eraser } else { self.art.tool };
            if self.art.sketch.is_blank() && self.art.under.is_none() {
                display.canvas.fill_rect(hint_at(), WHITE);
                display.flush(hint_at(), Waveform::Du);
            }
            let size = self.art.size(tool);
            let area = self.art.pen.down(tool, size, x, y - SKETCH_TOP, press);
            self.art_show_stroke(area, display);
            return;
        }
        if self.art.card == Card::Working {
            self.art.pen_on = None;
            return;
        }
        if self.art.card != Card::None {
            // The owner goes on writing: the question comes back once the pen rests again.
            let area = grown(self.art.card_rect, 6);
            self.art.card = Card::None;
            self.art.asked += 1;
            self.paint_art_page(&mut display.canvas, area);
            display.flush(area, Waveform::Gl16);
            self.paint_art_page(&mut display.canvas, pill_at());
            display.flush(pill_at(), Waveform::Gl16);
        }
        if self.art.change_pen {
            self.art.rubbed = false;
            if rubber {
                self.art_rub_notes(x, y, display);
                self.art.live_note = Some(Vec::new());
            } else {
                self.art.live_note = Some(vec![(x, y)]);
                self.art_show_note(display);
            }
            return;
        }
        let tool = if rubber { Tool::Eraser } else { self.art.tool };
        let size = self.art.size(tool);
        let area = self.art.pen.down(tool, size, x, y - PAGE_TOP, press);
        self.art_show_stroke(area, display);
    }

    pub(super) fn art_pen_move(&mut self, x: i32, y: i32, pressure: f32, end: PenTool, display: &mut Display) {
        let Some(page) = self.art.pen_on else { return };
        if let Some(note) = self.art.live_note.as_mut() {
            if matches!(end, PenTool::Eraser) {
                self.art_rub_notes(x, y, display);
            } else if note.last().is_none_or(|p| (p.0 - x).abs() + (p.1 - y).abs() >= 3) && !note.is_empty() {
                note.push((x, y));
                self.art_show_note(display);
            }
            return;
        }
        let top = if page == ArtPage::Sketch { SKETCH_TOP } else { PAGE_TOP };
        let area = self.art.pen.go(x, y - top, feel(pressure));
        self.art_show_stroke(area, display);
    }

    pub(super) fn art_pen_up(&mut self, display: &mut Display) {
        let Some(page) = self.art.pen_on.take() else { return };
        self.art.rested = Some(Instant::now());
        self.art.dirty = true;
        if let Some(note) = self.art.live_note.take() {
            self.flush_pending_pen(display);
            if !note.is_empty() {
                let before = self.art.notes.clone();
                self.art.dotted = Some(join(self.art.dotted, grown(bounds_of(&note), 20)));
                self.art.notes.push(note);
                self.art.remember(Step::Notes(before));
            } else if !self.art.rubbed {
                return;
            }
            self.art.wish_seen = self.art.notes.is_empty();
            return;
        }
        let tail = self.art.pen.tail();
        self.art_show_stroke(tail, display);
        self.flush_pending_pen(display);
        let art = &mut self.art;
        let sheet = if page == ArtPage::Sketch { &mut art.sketch } else { &mut art.over };
        if art.pen.up(sheet).is_none() {
            return;
        }
        if page == ArtPage::Sketch {
            art.changed = true;
            art.before_new = None;
            art.trouble.clear();
        } else {
            art.remember(Step::Ink);
            art.unsaved = true;
        }
    }

    /// Shows the newest bit of the stroke being drawn, as fast as the screen can.
    fn art_show_stroke(&mut self, area: Option<Rect>, display: &mut Display) {
        let Some(area) = area else { return };
        let art = &self.art;
        let (sheet, base, top) = match art.pen_on {
            Some(ArtPage::Full) => (&art.over, art.full.shown.as_ref(), PAGE_TOP),
            _ => (&art.sketch, art.under.as_ref(), SKETCH_TOP),
        };
        art.pen.paint_live(&mut display.canvas, 0, top, area, sheet, base);
        let area = Rect::new(area.x, area.y + top, area.w, area.h);
        self.pending_pen_dirty = Some(join(self.pending_pen_dirty, area));
        self.art.dotted = Some(join(self.art.dotted, area));
    }

    fn art_show_note(&mut self, display: &mut Display) {
        let Some(note) = self.art.live_note.as_ref() else { return };
        let end = &note[note.len().saturating_sub(4)..];
        // The light edge of the new bit must not cut into the line before it.
        if let [.., a, b] = end {
            display.canvas.draw_thick_line(a.0, a.1, b.0, b.1, WORD_PEN + 10, WHITE);
        }
        if let [(x, y)] = end {
            display.canvas.fill_circle(*x, *y, WORD_PEN / 2 + 1, BLACK);
        }
        for p in end.windows(2) {
            display.canvas.draw_thick_line(p[0].0, p[0].1, p[1].0, p[1].1, WORD_PEN, BLACK);
        }
        let area = grown(bounds_of(end), WORD_PEN + 8);
        self.pending_pen_dirty = Some(join(self.pending_pen_dirty, area));
    }

    /// The other end of the pen takes away the notes it touches.
    fn art_rub_notes(&mut self, x: i32, y: i32, display: &mut Display) {
        let hit = |n: &Note| {
            n.windows(2).any(|p| dist_sq_point_to_segment(x, y, p[0].0, p[0].1, p[1].0, p[1].1) < 30 * 30)
                || matches!(n[..], [(a, b)] if (a - x).pow(2) + (b - y).pow(2) < 30 * 30)
        };
        let gone = bounds_of_all(self.art.notes.iter().filter(|n| hit(n)));
        if let Some(area) = gone {
            let before = self.art.notes.clone();
            self.art.notes.retain(|n| !hit(n));
            self.art.remember(Step::Notes(before));
            self.art.rubbed = true;
            let area = overlap(grown(area, 20), self.canvas_rect);
            self.paint_art_page(&mut display.canvas, area);
            display.flush(area, Waveform::Gl16);
        }
    }

    // ---- Keys ----

    fn art_repaint(&mut self, area: Rect, display: &mut Display) {
        self.render_part(display, area, Waveform::Gl16);
    }

    /// A few words that go away by themselves.
    fn art_word(&mut self, word: impl Into<String>, display: &mut Display) {
        self.art.word = Some((word.into(), Instant::now()));
        let area = self.art_word_at();
        self.art_repaint(area, display);
    }

    fn art_word_at(&self) -> Rect {
        match (self.screen, self.art.page) {
            (Screen::Gallery, _) => Rect::new(426, DEFAULT_H - 100, 1008, 84),
            (_, ArtPage::Sketch) => Rect::new(0, STRIP_TOP, SHEET_W, 90),
            _ => pill_at(),
        }
    }

    pub(super) fn art_key_pressed(&mut self, key: ArtKey, display: &mut Display) {
        let tools = Rect::new(0, HEAD_H, SHEET_W, SKETCH_TOP - HEAD_H);
        let tray = Rect::new(0, PAGE_BOTTOM, SHEET_W, DEFAULT_H - PAGE_BOTTOM);
        let bar = if self.art.page == ArtPage::Sketch { tools } else { tray };
        match key {
            ArtKey::Nothing => {}
            ArtKey::Tool(tool) => {
                let again = self.art.tool == tool && (self.art.page == ArtPage::Sketch || !self.art.change_pen);
                if again && self.art.page == ArtPage::Full {
                    let next = (self.art.size(tool) + 1) % 3;
                    self.art.set_size(tool, next);
                }
                let was_change = std::mem::take(&mut self.art.change_pen);
                self.art.change_pen = was_change && self.art.page == ArtPage::Sketch;
                self.art.tool = tool;
                self.art.dirty = true;
                self.art_repaint(bar, display);
                if was_change && self.art.page == ArtPage::Full {
                    self.art_repaint(Rect::new(400, 60, 1240, 60), display);
                }
            }
            ArtKey::ChangePen => {
                if !std::mem::replace(&mut self.art.change_pen, true) {
                    self.art_repaint(bar, display);
                    self.art_repaint(Rect::new(400, 60, 1240, 60), display);
                }
            }
            ArtKey::Size(size) => {
                let tool = self.art.tool;
                self.art.set_size(tool, size);
                self.art.dirty = true;
                self.art_repaint(bar, display);
            }
            ArtKey::Undo => self.art_step(false, display),
            ArtKey::Redo => self.art_step(true, display),
            ArtKey::New => {
                let art = &mut self.art;
                art.end_round();
                if art.pen.wipe(&mut art.sketch).is_some() || art.under.is_some() || !art.said.is_empty() {
                    art.before_new = Some((std::mem::take(&mut art.said), std::mem::take(&mut art.title), art.under.take()));
                }
                art.title.clear();
                art.proofs = Default::default();
                art.trouble.clear();
                art.changed = false;
                art.dotted = None;
                art.dirty = true;
                self.store.save_blob(UNDER_PICTURE, &[]);
                self.render(display, Waveform::Gc16Full);
            }
            ArtKey::Say => {
                self.keyboard = Some((
                    OnScreenKeyboard::new("What is it?", "For example: a cat at a window at night", "Draw it", &self.art.said),
                    KeyboardTarget::ArtSay,
                ));
                self.render(display, Waveform::Du);
            }
            ArtKey::Pause => {
                self.art.paused = !self.art.paused;
                if self.art.paused {
                    self.art.end_round();
                }
                self.art_repaint(strip_at(), display);
            }
            ArtKey::Redraw => {
                self.art.trouble.clear();
                if self.cfg.air_gap {
                    self.art_word("Proofs need the connection", display);
                } else if self.art.sketch.is_blank() && self.art.said.is_empty() {
                    self.art_word("Draw something first, or say what it is", display);
                } else {
                    self.art_start_proofs();
                    self.art_repaint(strip_at(), display);
                }
            }
            ArtKey::Open(i) => self.art_open_proof(i, display),
            ArtKey::ToSketch => {
                self.art_save_page();
                self.art_close_card();
                self.art.page = ArtPage::Sketch;
                self.art.dotted = None;
                self.render(display, Waveform::Gc16Full);
            }
            ArtKey::ToPage => {
                self.art.page = ArtPage::Full;
                self.art.dotted = None;
                self.render(display, Waveform::Gc16Full);
            }
            ArtKey::Trace => {
                let Some(page) = self.art.finished() else { return };
                self.art_save_page();
                let light = lightened(&page);
                if let Ok(png) = light.encode_png() {
                    self.store.save_blob(UNDER_PICTURE, &png);
                }
                let art = &mut self.art;
                let old = (std::mem::take(&mut art.said), std::mem::take(&mut art.title), art.under.replace(light));
                art.end_round();
                if art.pen.wipe(&mut art.sketch).is_some() {
                    art.before_new = Some(old);
                }
                art.proofs = Default::default();
                art.changed = false;
                art.dirty = true;
                art.dotted = None;
                art.page = ArtPage::Sketch;
                self.art.word = Some(("Draw over the picture. It is not part of your sketch".to_string(), Instant::now()));
                self.render(display, Waveform::Gc16Full);
            }
            ArtKey::HideTrace => {
                self.art.under = None;
                self.store.save_blob(UNDER_PICTURE, &[]);
                self.render(display, Waveform::Gc16Full);
            }
            ArtKey::Make => self.art_make(display),
            ArtKey::CardGo => {
                if let Card::Ask { text } = self.art.card.clone() {
                    self.art_change(text, display);
                }
            }
            ArtKey::CardType => {
                let text = if let Card::Ask { text } = &self.art.card { text.clone() } else { String::new() };
                self.keyboard = Some((
                    OnScreenKeyboard::new("What should change?", "For example: turn the moon into a hot-air balloon", "Change it", &text),
                    KeyboardTarget::ArtWish,
                ));
                self.render(display, Waveform::Du);
            }
            ArtKey::CardLater => {
                let before = std::mem::take(&mut self.art.notes);
                self.art.remember(Step::Notes(before));
                self.art.card = Card::None;
                self.art.wish_seen = true;
                self.art_repaint(self.canvas_rect, display);
            }
            ArtKey::Gallery => self.art_open_gallery(display),
            ArtKey::GalleryPage(by) => {
                let last = self.art.gallery.len().saturating_sub(1) / (GALLERY_COLUMNS * GALLERY_ROWS);
                let page = (self.art.gallery_page as i32 + by).clamp(0, last as i32) as usize;
                if page != self.art.gallery_page {
                    self.art.gallery_page = page;
                    self.art_load_thumbs();
                    self.render(display, Waveform::Gc16Full);
                }
            }
        }
    }

    fn art_close_card(&mut self) {
        if self.art.card != Card::Working {
            self.art.card = Card::None;
            self.art.asked += 1;
        }
    }

    pub(super) fn art_said(&mut self, text: &str, display: &mut Display) {
        self.art.said = text.trim().to_string();
        self.art.title.clear();
        self.art.dirty = true;
        self.art.trouble.clear();
        let something = !self.art.said.is_empty() || !self.art.sketch.is_blank();
        if something && !self.cfg.air_gap && !self.art.paused {
            self.art_start_proofs();
        }
        self.render(display, Waveform::Gl16);
    }

    pub(super) fn art_wished(&mut self, text: &str, display: &mut Display) {
        if text.trim().is_empty() {
            self.render(display, Waveform::Gl16);
        } else {
            self.art_change(text.trim().to_string(), display);
            self.render(display, Waveform::Gl16);
        }
    }

    fn art_step(&mut self, forward: bool, display: &mut Display) {
        self.art.dirty = true;
        if self.art.page == ArtPage::Sketch {
            let art = &mut self.art;
            let new_page = !forward && art.sketch.marks.last().is_some_and(|m| m.tool == Tool::Wipe);
            let area = if forward { art.sketch.redo(&mut art.pen) } else { art.sketch.undo() };
            let old = if new_page || (!forward && area.is_none()) { art.before_new.take() } else { None };
            if let Some((said, title, under)) = old {
                art.end_round();
                (art.said, art.title, art.under) = (said, title, under);
                if let Some(png) = art.under.as_ref().and_then(|u| u.encode_png().ok()) {
                    self.store.save_blob(UNDER_PICTURE, &png);
                }
                self.render(display, Waveform::Gc16Full);
            } else if let Some(area) = area {
                art.end_round();
                self.art_repaint(Rect::new(area.x, area.y + SKETCH_TOP, area.w, area.h), display);
            } else {
                return;
            }
            self.art.changed = true;
            self.art.rested = Some(Instant::now());
            return;
        }
        if self.art.card == Card::Working {
            self.art_word("One moment, the picture is changing", display);
            return;
        }
        let art = &mut self.art;
        let from = if forward { &mut art.future } else { &mut art.past };
        let Some(step) = from.pop() else { return };
        art.card = Card::None;
        art.asked += 1;
        art.wish_seen = true;
        let mut turn = false;
        let back = match step {
            Step::Notes(old) => Step::Notes(std::mem::replace(&mut art.notes, old)),
            Step::Ink => {
                if forward {
                    art.over.redo(&mut art.pen);
                } else {
                    art.over.undo();
                }
                art.unsaved = true;
                Step::Ink
            }
            Step::Page(mut old) => {
                turn = true;
                if let Some(now) = art.full.art.as_mut() {
                    std::mem::swap(now, &mut old.0);
                    art.full.shown = Some(on_screen(now));
                }
                std::mem::swap(&mut art.notes, &mut old.1);
                std::mem::swap(&mut art.over, &mut old.2);
                art.unsaved = true;
                Step::Page(old)
            }
        };
        if forward {
            art.past.push(back);
        } else {
            art.future.push(back);
        }
        art.dotted = None;
        if turn {
            self.art_store_page();
            self.render(display, Waveform::Gc16Full);
        } else {
            self.art_repaint(self.canvas_rect, display);
        }
    }

    // ---- Proofs ----

    fn art_start_proofs(&mut self) {
        let art = &mut self.art;
        art.end_round();
        art.changed = false;
        art.trouble.clear();
        art.word = None;
        for proof in &mut art.proofs {
            proof.state = "waiting".to_string();
        }
        let alive = Arc::new(AtomicBool::new(true));
        art.alive = alive.clone();
        let ticket = art.ticket;
        let sketch = (!art.sketch.is_blank()).then(|| art.sketch.picture(None));
        let (say, first) = (art.said.clone(), art.style.clone());
        self.art_beside(move |client, cfg, tx| {
            let on = || alive.load(Ordering::Relaxed);
            let png = sketch.and_then(|s| s.resized(SENT.0, SENT.1).encode_png().ok());
            if !on() {
                return;
            }
            let mut round = match client.art_proofs_start(cfg, png.as_deref(), &say, &first) {
                Ok(round) => round,
                Err(e) => {
                    let _ = tx.send(ArtMsg::Round(ticket, Err(e)));
                    return;
                }
            };
            let id = round.round.clone();
            let mut seen: Option<ArtRound> = None;
            let mut fetched = [false; 4];
            let mut misses = 0;
            loop {
                for proof in round.proofs.iter().filter(|p| p.state == "ready") {
                    let Some(style) = STYLES.iter().position(|s| s.0 == proof.style) else { continue };
                    if fetched[style] || !on() {
                        continue;
                    }
                    fetched[style] = true;
                    if let Ok(picture) = client.art_proof(cfg, &id, &proof.style).and_then(|b| Canvas::decode_image(&b)) {
                        let thumb = on_screen(&picture.fitted(THUMB.0, THUMB.1));
                        let _ = tx.send(ArtMsg::Proof { ticket, round: id.clone(), style, thumb, picture });
                    }
                }
                if seen.as_ref() != Some(&round) {
                    let _ = tx.send(ArtMsg::Round(ticket, Ok(round.clone())));
                    seen = Some(round.clone());
                }
                if round.done {
                    return;
                }
                for _ in 0..7 {
                    std::thread::sleep(Duration::from_millis(100));
                    if !on() {
                        client.art_proofs_stop(cfg, &id);
                        return;
                    }
                }
                match client.art_proofs(cfg, &id) {
                    Ok(next) => (round, misses) = (next, 0),
                    Err(e) => {
                        misses += 1;
                        if misses > 4 {
                            let _ = tx.send(ArtMsg::Round(ticket, Err(e)));
                            return;
                        }
                    }
                }
            }
        });
    }

    fn art_open_proof(&mut self, i: usize, display: &mut Display) {
        let Some(picture) = self.art.proofs[i].picture.as_ref() else { return };
        let picture = picture.resized(SHEET_W as usize, SHEET_H as usize);
        self.art_save_page();
        let art = &mut self.art;
        let (id, label) = STYLES[i];
        let round = art.proofs[i].round.clone();
        let title = format!("{}, {}", if art.proofs[i].title.is_empty() { "Sketch" } else { &art.proofs[i].title }, label.to_lowercase());
        art.style = id.to_string();
        art.set_page(picture, title, String::new());
        art.dirty = true;
        let page = art.page_no;
        self.art_store_page();
        self.render(display, Waveform::Gc16Full);
        self.art_beside(move |client, cfg, tx| {
            let _ = tx.send(ArtMsg::Kept(page, client.art_keep(cfg, &round, id)));
        });
    }

    // ---- Changes on the full page ----

    fn art_make(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.art_word("Changing a picture needs the connection", display);
            return;
        }
        let (rings, words) = sort_notes(&self.art.notes);
        match &self.art.card {
            Card::Working => {}
            Card::Ask { text } => self.art_change(text.clone(), display),
            Card::Reading { .. } => self.art.card = Card::Reading { then_go: true },
            _ if !words.is_empty() => self.art_read(words, true, display),
            _ if !self.art.over.is_blank() => self.art_change(String::new(), display),
            _ if !rings.is_empty() => {
                self.art.card = Card::What;
                self.art_repaint(self.canvas_rect, display);
            }
            _ => self.art_word("Circle a spot and write, or draw into the picture first", display),
        }
    }

    /// Has the writing read. Then the card asks, unless the owner already said to go.
    fn art_read(&mut self, words: Vec<Note>, then_go: bool, display: &mut Display) {
        self.art.wish_seen = true;
        self.art.asked += 1;
        let asked = self.art.asked;
        self.art.card = Card::Reading { then_go };
        self.art_repaint(pill_at(), display);
        self.art_beside(move |client, cfg, tx| {
            let read = writing(&words).ok_or("There is nothing to read".to_string()).and_then(|w| w.encode_png()).and_then(|png| client.art_read(cfg, &png));
            let _ = tx.send(ArtMsg::Read(asked, read));
        });
    }

    fn art_change(&mut self, want: String, display: &mut Display) {
        if self.cfg.air_gap {
            self.art_word("Changing a picture needs the connection", display);
            return;
        }
        let Some(art) = self.art.finished() else { return };
        let (rings, _) = sort_notes(&self.art.notes);
        let rings = rings.iter().map(|r| r.iter().map(|&(x, y)| (x, y - PAGE_TOP)).collect()).collect();
        self.art.end_round();
        let drawn = (!self.art.over.is_blank()).then(|| drawn_area(&self.art.over));
        let pale = drawn.is_some().then(|| marks_on_pale(&art, &self.art.over));
        self.art.asked += 1;
        let asked = self.art.asked;
        self.art.working = std::mem::take(&mut self.art.notes);
        self.art.card = Card::Working;
        self.art.wish_seen = true;
        self.art.word = None;
        self.art_repaint(self.canvas_rect, display);
        let job = ChangeJob { art, rings, drawn, pale, want, title: self.art.full.title.clone() };
        self.art_beside(move |client, cfg, tx| {
            let _ = tx.send(ArtMsg::Changed(asked, job.run(client, cfg)));
        });
    }

    /// Puts the page as it is now into the gallery, if it changed since it was last kept there.
    fn art_save_page(&mut self) {
        if !self.art.unsaved || self.cfg.air_gap {
            return;
        }
        let Some(page) = self.art.finished() else { return };
        self.art.unsaved = false;
        self.art.save_after = None;
        let (title, page_no) = (self.art.full.title.clone(), self.art.page_no);
        self.art_beside(move |client, cfg, tx| {
            let saved = page.encode_png().and_then(|png| client.art_page(cfg, &png, &title));
            let _ = tx.send(ArtMsg::Saved(page_no, saved));
        });
    }

    // ---- Gallery ----

    fn art_open_gallery(&mut self, display: &mut Display) {
        self.art_save_page();
        if self.cfg.air_gap && self.art.gallery.is_empty() {
            self.art_word("The gallery needs the connection", display);
            return;
        }
        self.art_close_card();
        self.art.word = None;
        self.art.gallery_page = 0;
        self.art.gallery_loading = !self.cfg.air_gap;
        self.screen = Screen::Gallery;
        self.render(display, Waveform::Gc16Full);
        if !self.cfg.air_gap {
            self.art_beside(|client, cfg, tx| {
                let _ = tx.send(ArtMsg::List(client.art_state(cfg).map(|s| s.history)));
            });
        }
    }

    /// Fetches the small pictures of this gallery page, one after another.
    fn art_load_thumbs(&mut self) {
        let per_page = GALLERY_COLUMNS * GALLERY_ROWS;
        let art = &self.art;
        let missing: Vec<String> =
            art.gallery.iter().skip(art.gallery_page * per_page).take(per_page).map(|m| m.id.clone()).filter(|id| !art.thumbs.contains_key(id)).collect();
        if missing.is_empty() || self.cfg.air_gap {
            return;
        }
        self.art_beside(move |client, cfg, tx| {
            for id in missing {
                if let Ok(picture) = client.art_download(cfg, Some(&id)).and_then(|b| Canvas::decode_image(&b)) {
                    let _ = tx.send(ArtMsg::Thumb(id, on_screen(&picture.fitted(GALLERY_THUMB.0, GALLERY_THUMB.1))));
                }
            }
        });
    }

    pub(super) fn art_pick(&mut self, id: String, display: &mut Display) {
        self.art_word("Getting the picture…", display);
        self.art_beside(move |client, cfg, tx| {
            let picture = client.art_select(cfg, &id).and_then(|meta| {
                let bytes = client.art_download(cfg, Some(&meta.id))?;
                Ok((meta, Canvas::decode_image(&bytes)?.fitted(SHEET_W as usize, SHEET_H as usize)))
            });
            let _ = tx.send(ArtMsg::Picture(picture));
        });
    }

    // ---- What happens by itself ----

    /// Takes finished work and does what a resting pen asks for. Returns true when it repainted.
    pub(super) fn poll_art(&mut self, display: &mut Display) -> bool {
        if !self.art_ready() || self.art.pen_on.is_some() {
            return false;
        }
        let here = self.screen == Screen::Art && !self.sleeping;
        let mut painted = false;
        while let Ok(msg) = self.art.rx.try_recv() {
            painted |= self.art_take(msg, display);
        }
        let rest = self.art.rested.map(|t| t.elapsed());
        let rested = |d: Duration| rest.is_some_and(|r| r >= d);

        if self.art.dirty && rested(REST_FOR_SAVING) {
            self.art_store(false);
        }
        if self.art.unsaved && !(here && self.art.page == ArtPage::Full) && self.art.save_after.is_none_or(|t| Instant::now() >= t) {
            self.art_save_page();
        }
        if !here || self.keyboard.is_some() || self.quick_shade_open || self.host_dropdown_open {
            return painted;
        }
        if self.art.dotted.is_some() && rested(REST_FOR_GRAYS) {
            let area = self.art.dotted.take().map(|r| overlap(r, self.canvas_rect)).unwrap_or(self.canvas_rect);
            match self.art.page {
                ArtPage::Sketch => {
                    let art = &self.art;
                    art.sketch.paint(&mut display.canvas, 0, SKETCH_TOP, Rect::new(area.x, area.y - SKETCH_TOP, area.w, area.h), art.under.as_ref());
                }
                ArtPage::Full => self.paint_art_page(&mut display.canvas, area),
            }
            // The fast black and white update has to be through before the grays follow.
            display.wait_for_last_update();
            display.flush(area, Waveform::Gl16);
            painted = true;
        }
        if self.art.word.as_ref().is_some_and(|w| w.1.elapsed() >= Duration::from_secs(5)) {
            self.art.word = None;
            let area = self.art_word_at();
            self.art_repaint(area, display);
            painted = true;
        }
        if self.cfg.air_gap {
            return painted;
        }
        match self.art.page {
            ArtPage::Sketch => {
                let ready = self.art.changed && !self.art.paused && rested(REST_FOR_PROOFS);
                if ready && self.art.sketch.is_blank() {
                    self.art.changed = false;
                } else if ready {
                    self.art_start_proofs();
                    self.art_repaint(strip_at(), display);
                    painted = true;
                }
            }
            ArtPage::Full => {
                if self.art.wish_seen || self.art.card != Card::None {
                    return painted;
                }
                let (rings, words) = sort_notes(&self.art.notes);
                if !words.is_empty() && rested(REST_FOR_READING) {
                    self.art_read(words, false, display);
                    painted = true;
                } else if words.is_empty() && !rings.is_empty() && rested(REST_FOR_QUESTION) {
                    self.art.card = Card::What;
                    self.art.wish_seen = true;
                    self.art_repaint(self.canvas_rect, display);
                    painted = true;
                }
            }
        }
        painted
    }

    fn art_take(&mut self, msg: ArtMsg, display: &mut Display) -> bool {
        let on_sketch = self.screen == Screen::Art && self.art.page == ArtPage::Sketch && !self.sleeping;
        let on_page = self.screen == Screen::Art && self.art.page == ArtPage::Full && !self.sleeping;
        match msg {
            ArtMsg::Round(ticket, result) => {
                if ticket != self.art.ticket {
                    return false;
                }
                let art = &mut self.art;
                let mut renamed = false;
                match result {
                    Ok(round) => {
                        if round.done {
                            art.alive.store(false, Ordering::Relaxed);
                        }
                        art.trouble = round.message;
                        // The guess, not the placeholder the bridge uses while it is still looking.
                        if !round.subject.is_empty() && art.title != round.title {
                            art.title = round.title;
                            renamed = true;
                        }
                        for proof in &round.proofs {
                            if let Some(i) = STYLES.iter().position(|s| s.0 == proof.style) {
                                art.proofs[i].state = proof.state.clone();
                            }
                        }
                    }
                    Err(e) => {
                        art.end_round();
                        art.changed = false;
                        art.trouble = format!("No proofs: {e}");
                    }
                }
                if !on_sketch {
                    return false;
                }
                if renamed {
                    self.art.dirty = true;
                    self.art_repaint(Rect::new(0, 0, UNDO_AT.x - 10, HEAD_H), display);
                    self.art_repaint(grown(SAY_AT, 8), display);
                }
                self.art_repaint(strip_at(), display);
                true
            }
            ArtMsg::Proof { ticket, round, style, thumb, picture } => {
                if ticket != self.art.ticket {
                    return false;
                }
                let title = self.art.title.clone();
                self.art.proofs[style] = Proof { state: "ready".to_string(), round, title, thumb: Some(thumb), picture: Some(picture) };
                if on_sketch {
                    self.art_repaint(grown(proof_at(style), 8), display);
                }
                on_sketch
            }
            ArtMsg::Kept(page, result) => {
                if page == self.art.page_no {
                    match result {
                        Ok(meta) => {
                            self.art.full.id = meta.id;
                            if !meta.title.is_empty() && meta.title != self.art.full.title {
                                self.art.full.title = meta.title;
                                if on_page {
                                    self.art_repaint(Rect::new(400, 10, 1240, 110), display);
                                }
                            }
                            self.art_store_page();
                        }
                        // The bridge forgot this proof: the page itself goes into the gallery later.
                        Err(_) => self.art.unsaved = true,
                    }
                }
                false
            }
            ArtMsg::Read(asked, result) => {
                if asked != self.art.asked {
                    return false;
                }
                let then_go = self.art.card == Card::Reading { then_go: true };
                self.art.card = Card::None;
                match result {
                    Ok(text) if !text.is_empty() && then_go => self.art_change(text, display),
                    Ok(text) if !text.is_empty() => self.art.card = Card::Ask { text },
                    Ok(_) => self.art.word = Some(("I could not read that. Write it larger, or tap Type it".to_string(), Instant::now())),
                    Err(e) => self.art.word = Some((format!("Not read: {e}"), Instant::now())),
                }
                if self.art.card == Card::None {
                    self.art.card = Card::What;
                }
                if on_page && self.art.card != Card::Working {
                    self.art_repaint(self.canvas_rect, display);
                }
                on_page
            }
            ArtMsg::Changed(asked, result) => {
                if asked != self.art.asked {
                    return false;
                }
                let art = &mut self.art;
                art.card = Card::None;
                let notes = std::mem::take(&mut art.working);
                match result {
                    Ok(new) => {
                        art.full.shown = Some(on_screen(&new));
                        if let Some(old) = art.full.art.replace(new) {
                            let over = std::mem::replace(&mut art.over, Sheet::new(SHEET_W, SHEET_H));
                            art.remember(Step::Page(Box::new((old, notes, over))));
                        }
                        art.unsaved = true;
                        art.dirty = true;
                        self.art_store_page();
                    }
                    Err(e) => {
                        art.notes = notes;
                        art.word = Some((format!("Not changed: {e}"), Instant::now()));
                    }
                }
                if on_page {
                    self.art.dotted = None;
                    self.render(display, Waveform::Gc16Full);
                }
                on_page
            }
            ArtMsg::Saved(page, result) => {
                match result {
                    Ok(meta) if page == self.art.page_no => self.art.full.id = meta.id,
                    Ok(_) => {}
                    Err(_) if page == self.art.page_no => {
                        self.art.unsaved = true;
                        self.art.save_after = Some(Instant::now() + Duration::from_secs(60));
                    }
                    Err(e) => self.set_toast(format!("Picture not kept: {e}")),
                }
                false
            }
            ArtMsg::List(result) => {
                self.art.gallery_loading = false;
                match result {
                    Ok(list) => self.art.gallery = list.into_iter().filter(|m| m.has_image).collect(),
                    Err(e) => self.art.word = Some((format!("No gallery: {e}"), Instant::now())),
                }
                self.art_load_thumbs();
                let here = self.screen == Screen::Gallery && !self.sleeping;
                if here {
                    self.render(display, Waveform::Gl16);
                }
                here
            }
            ArtMsg::Thumb(id, thumb) => {
                let per_page = GALLERY_COLUMNS * GALLERY_ROWS;
                let at = self.art.gallery.iter().position(|m| m.id == id);
                self.art.thumbs.insert(id, thumb);
                let place = at.filter(|i| i / per_page == self.art.gallery_page).map(|i| gallery_at(i % per_page));
                match place {
                    Some(rect) if self.screen == Screen::Gallery && !self.sleeping => {
                        self.art_repaint(rect, display);
                        true
                    }
                    _ => false,
                }
            }
            ArtMsg::Picture(result) => {
                if self.screen != Screen::Gallery || self.sleeping {
                    return false;
                }
                self.art.word = None;
                match result {
                    Ok((meta, picture)) => {
                        self.art_save_page();
                        self.art.set_page(picture, meta.title, meta.id);
                        self.art.dirty = true;
                        self.art_store_page();
                        self.screen = Screen::Art;
                        self.render(display, Waveform::Gc16Full);
                    }
                    Err(e) => self.art_word(format!("Not opened: {e}"), display),
                }
                true
            }
        }
    }

    /// Makes the page the wallpaper of the Home screen.
    pub(super) fn art_set_home(&mut self, display: &mut Display) {
        let Some(page) = self.art.finished().map(|p| on_white(&p)) else { return };
        let dest = home_art_path(&self.cfg_path);
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match page.save_png(&dest) {
            Ok(()) => {
                self.home_art = Some(page);
                self.art_word("This picture is on Home now", display);
            }
            Err(e) => self.art_word(format!("Not set as Home: {e}"), display),
        }
    }
}

const DEFAULT_H: i32 = crate::fb::DEFAULT_HEIGHT as i32;

fn strip_at() -> Rect {
    Rect::new(0, STRIP_TOP, SHEET_W, DEFAULT_H - STRIP_TOP)
}

fn hint_at() -> Rect {
    Rect::new(400, SKETCH_TOP + 40, 1060, 60)
}

fn pill_at() -> Rect {
    Rect::new(410, PAGE_BOTTOM - 92, 1040, 80)
}

fn gallery_at(i: usize) -> Rect {
    let (w, h) = (GALLERY_THUMB.0 as i32 + 14, GALLERY_THUMB.1 as i32 + 78);
    let left = (SHEET_W - w * GALLERY_COLUMNS as i32 - 28 * (GALLERY_COLUMNS as i32 - 1)) / 2;
    Rect::new(left + (i % GALLERY_COLUMNS) as i32 * (w + 28), HEAD_H + 26 + (i / GALLERY_COLUMNS) as i32 * (h + 52), w, h)
}

/// A short wave drawn with the tool itself, for its key.
fn swatch(tool: Tool) -> Canvas {
    let (w, h) = (348, 150);
    let size = if matches!(tool, Tool::Shade) { 0 } else { 1 + matches!(tool, Tool::Pencil | Tool::Ink) as u8 };
    let points: Vec<_> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            let y = 75.0 + 26.0 * (t * std::f32::consts::TAU).sin();
            let press = 380.0 + 480.0 * (t * std::f32::consts::PI).sin();
            (36 + (t * 276.0) as i32, y as i32, press as i32)
        })
        .collect();
    let (mut sheet, mut pen) = (Sheet::new(w, h), Pen::new(w, h));
    for _ in 0..if tool == Tool::Shade { 3 } else { 1 } {
        pen.draw(&mut sheet, &Mark::from_points(tool, size, &points));
    }
    sheet.picture(None).resized(w as usize / 3, h as usize / 3)
}

fn draw_eraser(canvas: &mut Canvas, cx: i32, cy: i32, color: u8) {
    let corners = [(-31, 8), (2, -27), (31, -2), (-2, 33), (-14, 33)];
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        canvas.draw_thick_line(cx + a.0, cy + a.1, cx + b.0, cy + b.1, 5, color);
    }
    canvas.draw_thick_line(cx - 16, cy - 8, cx + 14, cy + 17, 5, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(cx: i32, cy: i32, r: i32, turns: f32) -> Note {
        (0..=40)
            .map(|i| {
                let a = i as f32 / 40.0 * turns * std::f32::consts::TAU;
                (cx + (r as f32 * a.cos()) as i32, cy + (r as f32 * 0.8 * a.sin()) as i32)
            })
            .collect()
    }

    #[test]
    fn a_circle_is_a_spot_and_letters_are_words() {
        assert!(is_ring(&circle(900, 700, 200, 1.0)));
        assert!(is_ring(&circle(900, 700, 200, 0.93)), "not quite closed");
        assert!(is_ring(&circle(900, 700, 200, 1.12)), "a little too far around");
        assert!(!is_ring(&circle(900, 700, 200, 0.6)), "half a circle");
        assert!(!is_ring(&circle(900, 700, 40, 1.0)), "the letter o");
        let line: Note = (0..30).map(|i| (300 + i * 20, 900 + (i % 5) * 30)).collect();
        assert!(!is_ring(&line), "a word written in one go");
        let back: Note = (0..30).map(|i| (300 + i * 20, 900)).chain((0..30).rev().map(|i| (300 + i * 20, 1020))).collect();
        assert!(is_ring(&back), "a box around a line of the picture");
        let below = circle(900, PAGE_TOP + SHEET_H + 200, 180, 1.0);
        let (rings, words) = sort_notes(&[circle(900, 700, 200, 1.0), line, below]);
        assert_eq!((rings.len(), words.len()), (1, 2), "a circle under the picture marks nothing in it");
    }

    #[test]
    fn the_cut_out_holds_the_spot_and_stays_in_the_picture() {
        for spot in [Rect::new(0, 0, 120, 120), Rect::new(1700, 1500, 160, 100), Rect::new(600, 500, 500, 300), Rect::new(10, 10, 1800, 200)] {
            let r = window_around(spot);
            assert_eq!(overlap(r, spot), spot, "{spot:?} in {r:?}");
            assert_eq!(overlap(r, Rect::new(0, 0, SHEET_W, SHEET_H)), r);
            assert!(r.w >= 560 && (r.w == SHEET_W || r.w % 16 == 0));
        }
    }

    #[test]
    fn the_spot_is_named_by_where_it_is_in_the_cut_out() {
        let place = |x, y, w, h| {
            let spot = Rect::new(x, y, w, h);
            place_in(window_around(spot), spot)
        };
        assert_eq!(place(800, 700, 200, 200), "the middle");
        assert_eq!(place(20, 20, 100, 100), "the top left");
        assert_eq!(place(1720, 700, 120, 120), "the right side");
        assert_eq!(place(380, 40, 840, 260), "the top");
        assert_eq!(place(900, 1480, 100, 100), "the bottom");
    }

    #[test]
    fn a_spot_circled_twice_is_filled_like_one_circled_once() {
        let turns = |n: i32, wobble: f32| -> Note {
            (0..n * 60)
                .map(|i| {
                    let (a, r) = (i as f32 * std::f32::consts::TAU / 60.0, 1.0 + wobble * (i as f32 / 60.0));
                    (300 + (200.0 * r * a.cos()) as i32, 250 + (120.0 * r * a.sin()) as i32)
                })
                .collect()
        };
        let filled = |ring: &Note| {
            let mut m = Canvas::new(700, 500);
            m.clear(BLACK);
            m.fill_poly(ring, WHITE);
            m.pixels.iter().filter(|&&v| v == WHITE).count() as i64
        };
        let once = filled(&turns(1, 0.0));
        for ring in [turns(2, 0.04), turns(3, -0.03), turns(2, 0.04).into_iter().rev().collect()] {
            assert!(is_ring(&ring));
            assert!(filled(&ring) >= once * 9 / 10, "{} of {once} inside", filled(&ring));
        }
    }

    #[test]
    fn the_card_moves_off_the_drawing_when_there_is_free_paper() {
        let spot = Rect::new(1200, 500, 200, 200);
        let mut page = Canvas::new(SHEET_W as usize, 2480);
        let close = card_place(820, 296, spot, &[spot], Some(&page));
        assert_eq!(close, card_place(820, 296, spot, &[spot], None), "on white paper only the way counts");
        // A drawing all around the spot, white paper from 1300 down.
        page.fill_rect(Rect::new(0, PAGE_TOP, SHEET_W, 1300 - PAGE_TOP), BLACK);
        let r = card_place(820, 296, spot, &[spot], Some(&page));
        assert!(r.y >= 1300 && r.y < 1400, "the card sits at {}", r.y);
    }

    #[test]
    fn gray_paper_turns_white_and_a_dark_picture_stays_as_it_is() {
        let mut art = Canvas::new(300, 200);
        // Paper that gets darker to the right, with a gray and a black shape on it.
        for (i, v) in art.pixels.iter_mut().enumerate() {
            *v = 248 - (i % 300 * 14 / 300) as u8;
        }
        art.fill_rect(Rect::new(100, 60, 40, 40), 0x88);
        art.fill_rect(Rect::new(160, 60, 40, 40), BLACK);
        let shown = on_screen(&art);
        assert!(shown.pixels.iter().enumerate().all(|(i, &v)| v == WHITE || (60..100).contains(&(i / 300))));
        assert_eq!((shown.pixels[80 * 300 + 120], shown.pixels[80 * 300 + 180]), (0x88, BLACK));
        // Black up to the edge: there is no paper to read.
        let mut night = Canvas::new(300, 200);
        night.fill_rect(Rect::new(0, 0, 300, 200), 0x22);
        night.fill_rect(Rect::new(100, 60, 40, 40), 0xDD);
        let shown = on_screen(&night);
        assert_eq!((shown.pixels[0], shown.pixels[80 * 300 + 120]), (0x22, 0xDD));
    }

    #[test]
    fn the_card_covers_neither_the_spot_nor_the_writing() {
        let spot = Rect::new(1140, 460, 440, 410);
        let words = Rect::new(1060, 220, 730, 100);
        let r = card_place(820, 296, spot, &[spot, words], None);
        assert_eq!((overlap(r, spot).w * overlap(r, spot).h, overlap(r, words).w * overlap(r, words).h), (0, 0));
        assert!(r.x >= 0 && r.x + r.w <= SHEET_W && r.y >= PAGE_TOP && r.y + r.h <= PAGE_BOTTOM);
        // A circle around everything still leaves a card on the page.
        let all = Rect::new(20, PAGE_TOP, 1800, 1900);
        let r = card_place(820, 296, all, &[all], None);
        assert!(r.y + r.h <= PAGE_BOTTOM && r.x >= 0);
    }

    #[test]
    fn a_drawn_outline_counts_with_its_inside() {
        let (mut over, mut pen) = (Sheet::new(SHEET_W, SHEET_H), Pen::new(SHEET_W, SHEET_H));
        let ring: Vec<_> = circle(900, 800, 260, 0.96).iter().map(|p| (p.0, p.1, 600)).collect();
        pen.draw(&mut over, &Mark::from_points(Tool::Ink, 1, &ring));
        let mask = drawn_area(&over);
        let at = |x: usize, y: usize| mask.pixels[y * mask.width + x];
        assert_eq!((at(900, 800), at(900 + 270, 800), at(900 + 380, 800), at(10, 10)), (WHITE, WHITE, BLACK, BLACK));
        let b = white_bounds(&mask).unwrap();
        assert!(b.w > 540 && b.w < 660, "{b:?}");
        let mut art = Canvas::new(SHEET_W as usize, SHEET_H as usize);
        art.clear(BLACK);
        let pale = marks_on_pale(&art, &over);
        assert!(pale.pixels[800 * pale.width + 900] > 180, "the picture is faded");
        assert!((620..660).any(|x| pale.pixels[800 * pale.width + x] < 80), "the pen is not");
    }

    #[test]
    fn a_change_only_touches_the_cut_out() {
        let mut art = Canvas::new(SHEET_W as usize, SHEET_H as usize);
        art.pixels.iter_mut().enumerate().for_each(|(i, v)| *v = (i % 241) as u8);
        let before = art.clone();
        let area = window_around(Rect::new(700, 600, 200, 200));
        let mut new = art.crop(area);
        new.fill_rect(Rect::new(200, 200, 100, 100), 0);
        art.put(&new, area.x, area.y);
        let changed = art.pixels.iter().zip(&before.pixels).filter(|(a, b)| a != b).count();
        assert!(changed > 9_000 && changed <= 10_000, "{changed}");
    }

    #[test]
    fn the_keys_of_both_pages_do_not_overlap() {
        for page in [ArtPage::Sketch, ArtPage::Full] {
            let dir = std::env::temp_dir().join(format!("hermes-art-keys-{}-{page:?}", std::process::id()));
            let mut display = Display::open_headless(SHEET_W as usize, DEFAULT_H as usize);
            let mut app = App::new(ShellConfig { air_gap: true, ..Default::default() }, dir.join("config.json"));
            app.screen = Screen::Art;
            app.art_load();
            app.art.set_page(Canvas::new(SHEET_W as usize, SHEET_H as usize), "Cat".into(), "a1".into());
            app.art.page = page;
            for proof in &mut app.art.proofs {
                proof.thumb = Some(Canvas::new(THUMB.0, THUMB.1));
            }
            app.render(&mut display, Waveform::Gl16);
            for (i, a) in app.buttons.iter().enumerate() {
                assert!(a.rect.x >= 0 && a.rect.x + a.rect.w <= SHEET_W && a.rect.y + a.rect.h <= DEFAULT_H, "{page:?}: {:?} leaves the screen", a.rect);
                let on_paper = overlap(a.rect, app.canvas_rect);
                assert_eq!(on_paper.w * on_paper.h, 0, "{page:?}: {:?} lies on the paper", a.rect);
                for b in &app.buttons[i + 1..] {
                    let o = overlap(a.rect, b.rect);
                    assert_eq!(o.w * o.h, 0, "{page:?}: {:?} and {:?}", a.rect, b.rect);
                }
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
