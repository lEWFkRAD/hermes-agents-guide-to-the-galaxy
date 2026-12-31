//! Word Search, Hangman and Spelling Bee.
use super::table_games::{draw_say, hit};
use super::{xorshift64, Act, GameAction, GameCommand, GameKind, GamesState};
use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, RULE_GRAY, WHITE};
use crate::font::Fonts;

/// "Topic: WORD WORD …" on every line.
static TOPICS: &str = include_str!("topics.txt");
/// Words of 4 to 12 letters.
static WORDS: &str = include_str!("words.txt");
/// "letters everyday words | rare words" on every line; the first letter is the one in the middle.
static BEES: &str = include_str!("bees.txt");

pub fn topics() -> Vec<(&'static str, Vec<&'static str>)> {
    TOPICS.lines().filter_map(|l| l.split_once(": ")).map(|(name, words)| (name, words.split(' ').collect())).collect()
}

fn any(rng: &mut u64, below: usize) -> usize {
    (xorshift64(rng) % below.max(1) as u64) as usize
}

fn shuffle<T>(list: &mut [T], rng: &mut u64) {
    for i in (1..list.len()).rev() {
        list.swap(i, any(rng, i + 1));
    }
}

/// Words in columns, the way they read: down, then across. Says how far down they reach.
fn draw_columns(canvas: &mut Canvas, fonts: &Fonts, area: Rect, columns: i32, size: f32, words: &[(String, bool)], struck: bool) {
    let step = (size * 1.42) as i32;
    let rows = ((words.len() as i32 + columns - 1) / columns).max(1).min((area.h / step).max(1));
    let wide = area.w / columns;
    for (i, (word, marked)) in words.iter().enumerate() {
        let (c, r) = (i as i32 / rows, i as i32 % rows);
        if c >= columns {
            break;
        }
        let (x, y) = (area.x + c * wide, area.y + r * step);
        let gone = struck && *marked;
        fonts.draw_text(canvas, x, y, word, size, *marked != struck, if gone { MID_GRAY } else { BLACK }, Some(wide - 16));
        if gone {
            let long = fonts.measure_width(word, size, false).min(wide - 16);
            canvas.fill_rect(Rect::new(x - 4, y + (size * 0.62) as i32, long + 8, 4), DARK_GRAY);
        }
    }
}

// ---- Word Search ---------------------------------------------------------------------------------

/// Squares along a side, words, and in how many directions they run.
const SEARCHES: [(usize, usize, usize); 3] = [(10, 8, 2), (13, 12, 4), (15, 16, 8)];
const WAYS: [(i32, i32); 8] = [(0, 1), (1, 0), (1, 1), (-1, 1), (0, -1), (-1, 0), (-1, -1), (1, -1)];

#[derive(Debug, Clone)]
pub struct Hidden {
    pub word: String,
    /// Row and column of the first letter, and the step to the next one.
    pub at: (i32, i32),
    pub way: (i32, i32),
    pub found: bool,
}

impl Hidden {
    fn end(&self) -> (i32, i32) {
        let k = self.word.len() as i32 - 1;
        (self.at.0 + self.way.0 * k, self.at.1 + self.way.1 * k)
    }
}

#[derive(Debug, Clone)]
pub struct WordSearch {
    pub n: usize,
    pub letters: Vec<u8>,
    pub words: Vec<Hidden>,
    pub topic: String,
    /// The words the board was made of, for another one on the same topic.
    pool: Vec<String>,
    pub level: u8,
    pub won: bool,
    first: Option<usize>,
    hinted: Option<usize>,
    say: String,
    /// Where the letters lie on the screen, and how large a square is.
    pub grid: Rect,
}

impl WordSearch {
    pub fn on_topic(at: usize, level: u8, rng: &mut u64) -> Self {
        let all = topics();
        let (name, words) = &all[at % all.len()];
        Self::new(name, words.iter().map(|w| w.to_string()).collect(), level, rng)
    }

    pub fn new(topic: &str, pool: Vec<String>, level: u8, rng: &mut u64) -> Self {
        let level = level.min(2);
        let (n, count, ways) = SEARCHES[level as usize];
        let mut words = pool.clone();
        shuffle(&mut words, rng);
        let mut chosen: Vec<String> = Vec::new();
        for w in words.into_iter().filter(|w| (3..=n).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_uppercase())) {
            let back: String = w.chars().rev().collect();
            // No word inside another, and none that reads the same from both ends.
            if chosen.len() < count && w != back && !chosen.iter().any(|c| c.contains(&w) || w.contains(c.as_str()) || c.contains(&back)) {
                chosen.push(w);
            }
        }
        chosen.sort_by_key(|w| std::cmp::Reverse(w.len()));
        let (mut letters, mut hidden) = (vec![0u8; n * n], Vec::new());
        for word in chosen {
            for _ in 0..400 {
                let (at, way) = ((any(rng, n) as i32, any(rng, n) as i32), WAYS[any(rng, ways)]);
                let put = Hidden { word: word.clone(), at, way, found: false };
                let end = put.end();
                if !(0..n as i32).contains(&end.0) || !(0..n as i32).contains(&end.1) {
                    continue;
                }
                let cells: Vec<usize> = (0..word.len() as i32).map(|k| ((at.0 + way.0 * k) * n as i32 + at.1 + way.1 * k) as usize).collect();
                if cells.iter().zip(word.bytes()).all(|(&c, b)| letters[c] == 0 || letters[c] == b) {
                    cells.iter().zip(word.bytes()).for_each(|(&c, b)| letters[c] = b);
                    hidden.push(put);
                    break;
                }
            }
        }
        hidden.sort_by(|a, b| a.word.cmp(&b.word));
        let used: Vec<u8> = hidden.iter().flat_map(|h| h.word.bytes()).collect();
        let bare = letters.clone();
        let mut t = Self { n, letters, words: hidden, topic: topic.to_string(), pool, level, won: false, first: None, hinted: None, say: "Circle a word with the pen, or tap its first and last letter.".to_string(), grid: Rect::new(0, 0, 0, 0) };
        // Letters of the words themselves make the best filling. No word may appear twice by chance.
        for _ in 0..50 {
            for (letter, &was) in t.letters.iter_mut().zip(&bare) {
                *letter = if was != 0 { was } else if !used.is_empty() && any(rng, 2) == 0 { used[any(rng, used.len())] } else { b'A' + any(rng, 26) as u8 };
            }
            if t.words.iter().all(|h| t.count(&h.word) == 1) {
                break;
            }
        }
        t
    }

    /// How often a word stands on the board.
    pub fn count(&self, word: &str) -> usize {
        let n = self.n as i32;
        let reads = |r: i32, c: i32, way: (i32, i32)| {
            word.bytes().enumerate().all(|(k, b)| {
                let (r, c) = (r + way.0 * k as i32, c + way.1 * k as i32);
                (0..n).contains(&r) && (0..n).contains(&c) && self.letters[(r * n + c) as usize] == b
            })
        };
        (0..n * n).map(|i| WAYS.iter().filter(|&&w| reads(i / n, i % n, w)).count()).sum()
    }

    fn left(&self) -> usize {
        self.words.iter().filter(|h| !h.found).count()
    }
}

fn search_found(g: &mut GamesState, i: usize) -> GameCommand {
    let t = &mut g.search;
    t.words[i].found = true;
    (t.first, t.hinted) = (None, None);
    t.say = match t.left() {
        0 => "All found. Well done!".to_string(),
        1 => format!("{}. One more to find.", t.words[i].word),
        n => format!("{}. {n} more to find.", t.words[i].word),
    };
    if t.left() == 0 {
        t.won = true;
        g.stats.wordsearch_won += 1;
        return GameCommand::StatsChanged;
    }
    GameCommand::Redraw
}

fn search_tap(g: &mut GamesState, cell: usize) -> GameCommand {
    let t = &mut g.search;
    if t.won || cell >= t.n * t.n {
        return GameCommand::None;
    }
    let Some(first) = t.first else {
        (t.first, t.say) = (Some(cell), "Now its last letter.".to_string());
        return GameCommand::Redraw;
    };
    let n = t.n as i32;
    let (a, b) = ((first as i32 / n, first as i32 % n), (cell as i32 / n, cell as i32 % n));
    if let Some(i) = t.words.iter().position(|h| !h.found && ((h.at, h.end()) == (a, b) || (h.at, h.end()) == (b, a))) {
        return search_found(g, i);
    }
    t.first = None;
    t.say = if first == cell { String::new() } else { "That is not one of the words.".to_string() };
    GameCommand::Redraw
}

/// A line of the pen over the letters: along a word, or around it.
pub fn search_stroke(g: &mut GamesState, points: &[(i32, i32)]) -> GameCommand {
    let t = &mut g.search;
    let s = t.grid.w as f32 / t.n as f32;
    if points.is_empty() || s <= 0.0 {
        return GameCommand::None;
    }
    // In squares from the middle of the first letter; enough points are kept to find the ends.
    let step = points.len().div_ceil(120);
    let path: Vec<(f32, f32)> = points.iter().step_by(step).chain(points.last()).map(|&(x, y)| ((x - t.grid.x) as f32 / s - 0.5, (y - t.grid.y) as f32 / s - 0.5)).collect();
    let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    let (mut p, mut q, mut long) = (path[0], path[0], 0.0);
    for (i, &a) in path.iter().enumerate() {
        for &b in &path[i + 1..] {
            if far(a, b) > long {
                (p, q, long) = (a, b, far(a, b));
            }
        }
    }
    if long < 0.45 {
        let at = |v: f32| v.round().clamp(0.0, t.n as f32 - 1.0) as usize;
        let cell = at(path[0].1) * t.n + at(path[0].0);
        return search_tap(g, cell);
    }
    t.first = None;
    if t.won {
        return GameCommand::Redraw;
    }
    // A closed line runs around the word, so its ends lie outside the letters.
    if far(path[0], path[path.len() - 1]) < long * 0.45 {
        let cut = (0.55 / long).min(0.4);
        (p, q) = ((p.0 + (q.0 - p.0) * cut, p.1 + (q.1 - p.1) * cut), (q.0 + (p.0 - q.0) * cut, q.1 + (p.1 - q.1) * cut));
    }
    let off = |h: &Hidden| {
        let (a, b) = ((h.at.1 as f32, h.at.0 as f32), (h.end().1 as f32, h.end().0 as f32));
        far(p, a).max(far(q, b)).min(far(p, b).max(far(q, a)))
    };
    let near = (0..t.words.len()).filter(|&i| !t.words[i].found).map(|i| (off(&t.words[i]), i)).min_by(|a, b| a.0.total_cmp(&b.0));
    match near {
        Some((d, i)) if d < 1.05 => search_found(g, i),
        _ => {
            t.say = "That is not one of the words.".to_string();
            GameCommand::Redraw
        }
    }
}

/// The outline around a found word.
fn draw_capsule(canvas: &mut Canvas, a: (i32, i32), b: (i32, i32), r: f32) {
    let turn = ((b.1 - a.1) as f32).atan2((b.0 - a.0) as f32);
    let mut points = Vec::new();
    for k in 0..=24 {
        let (end, from) = if k <= 12 { (b, turn - std::f32::consts::FRAC_PI_2) } else { (a, turn + std::f32::consts::FRAC_PI_2) };
        let angle = from + (k % 13) as f32 * std::f32::consts::PI / 12.0;
        points.push((end.0 + (angle.cos() * r) as i32, end.1 + (angle.sin() * r) as i32));
    }
    let last = a.0 + ((turn + 1.5 * std::f32::consts::PI).cos() * r) as i32;
    points.push((last, a.1 + ((turn + 1.5 * std::f32::consts::PI).sin() * r) as i32));
    points.push(points[0]);
    for w in points.windows(2) {
        canvas.draw_thick_line(w[0].0, w[0].1, w[1].0, w[1].1, 6, BLACK);
    }
}

pub fn draw_search(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, h: i32) {
    let sub = format!("{}  ·  Found {} of {}  ·  Solved: {}", g.search.topic, g.search.words.len() - g.search.left(), g.search.words.len(), g.stats.wordsearch_won);
    let top = g.draw_header(canvas, fonts, w, "WORD SEARCH", &sub, Some(("Next topic", GameAction::Play(Act::New))));
    let level = format!("Level: {}", super::table_games::LEVELS[g.search.level as usize]);
    g.draw_keys(canvas, fonts, w, top + 22, &[(&level, false, Act::Level), ("Your own topic", false, Act::Topic), ("Hint", false, Act::Hint)]);
    let t = g.search.clone();
    draw_say(canvas, fonts, w, top + 146, &t.say);
    let n = t.n as i32;
    let s = 1600 / n;
    let grid = Rect::new((w - n * s) / 2, top + 196, n * s, n * s);
    g.search.grid = grid;
    canvas.stroke_rect(Rect::new(grid.x - 16, grid.y - 16, grid.w + 32, grid.h + 32), 5, BLACK);
    let middle = |r: i32, c: i32| (grid.x + c * s + s / 2, grid.y + r * s + s / 2);
    for word in t.words.iter().filter(|h| h.found) {
        let ((r, c), (r2, c2)) = (word.at, word.end());
        draw_capsule(canvas, middle(r, c), middle(r2, c2), s as f32 * 0.41);
    }
    for (i, &letter) in t.letters.iter().enumerate() {
        let (x, y) = middle(i as i32 / n, i as i32 % n);
        if t.first == Some(i) {
            canvas.fill_circle(x, y, s * 42 / 100, BLACK);
        } else if t.hinted == Some(i) {
            canvas.fill_circle(x, y, s * 42 / 100, RULE_GRAY);
        }
        fonts.draw_centered(canvas, x, y, &(letter as char).to_string(), s as f32 * 0.56, true, if t.first == Some(i) { WHITE } else { BLACK }, None);
        hit(g, Rect::new(x - s / 2, y - s / 2, s, s), Act::Cell(i));
    }
    let y = grid.y + grid.h + 62;
    let words: Vec<(String, bool)> = t.words.iter().map(|h| (h.word.clone(), h.found)).collect();
    draw_columns(canvas, fonts, Rect::new(grid.x, y, grid.w + 30, h - y - 20), 4, 42.0, &words, true);
}

fn search_act(g: &mut GamesState, act: Act) -> GameCommand {
    match act {
        Act::Cell(i) => return search_tap(g, i),
        Act::Topic => return GameCommand::AskTopic,
        Act::New => {
            g.stats.search_next += 1;
            g.search = WordSearch::on_topic(g.stats.search_next, g.search.level, &mut g.rng_state);
            return GameCommand::StatsChanged;
        }
        Act::Level => g.search = WordSearch::new(&g.search.topic.clone(), g.search.pool.clone(), (g.search.level + 1) % 3, &mut g.rng_state),
        Act::Hint => {
            let t = &mut g.search;
            let Some(h) = t.words.iter().find(|h| !h.found) else { return GameCommand::None };
            t.hinted = Some(h.at.0 as usize * t.n + h.at.1 as usize);
            t.say = format!("{} begins at the gray letter.", h.word);
            return GameCommand::Redraw;
        }
        _ => return GameCommand::None,
    }
    GameCommand::RedrawFull
}

// ---- Hangman -------------------------------------------------------------------------------------

pub const LIVES: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    Letter(u8),
    Word(String),
}

#[derive(Debug, Clone)]
pub struct Hangman {
    /// You think of a word and Modesty guesses.
    pub turned: bool,
    /// Words of a topic, or any word.
    any_word: bool,
    topic: String,
    pub word: String,
    pub tried: Vec<u8>,
    pub over: bool,
    /// Your own word: what is known of it, what Modesty asks, and the squares you marked for it.
    pub known: Vec<Option<u8>>,
    pub asked: Option<Asked>,
    pub marks: Vec<usize>,
    refused: Vec<String>,
    pub misses: usize,
    say: String,
}

impl Hangman {
    pub fn new(any_word: bool, rng: &mut u64) -> Self {
        let (topic, word) = if any_word {
            let long: Vec<&str> = WORDS.lines().filter(|w| (6..=10).contains(&w.len())).collect();
            (String::new(), long[any(rng, long.len())].to_uppercase())
        } else {
            let all = topics();
            let (name, words) = &all[any(rng, all.len())];
            (name.to_string(), words[any(rng, words.len())].to_string())
        };
        let say = if any_word { "It can be any word at all.".to_string() } else { format!("Topic: {topic}") };
        Self { turned: false, any_word, topic, word, tried: vec![], over: false, known: vec![], asked: None, marks: vec![], refused: vec![], misses: 0, say }
    }

    pub fn guessing(any_word: bool) -> Self {
        Self { turned: true, any_word, topic: String::new(), word: String::new(), tried: vec![], over: false, known: vec![], asked: None, marks: vec![], refused: vec![], misses: 0, say: "Think of an English word. How many letters has it?".to_string() }
    }

    fn wrong(&self) -> usize {
        if self.turned { self.misses } else { self.tried.iter().filter(|&&b| !self.word.as_bytes().contains(&b)).count() }
    }

    fn fits(&self, word: &str) -> bool {
        word.len() == self.known.len()
            && !self.refused.iter().any(|r| r == word)
            && word.bytes().zip(&self.known).all(|(b, k)| match k {
                Some(k) => *k == b,
                None => !self.tried.contains(&b),
            })
    }

    /// The next question. Modesty knows only what you marked.
    fn think(&mut self, rng: &mut u64) {
        let fits: Vec<String> = topics().into_iter().flat_map(|t| t.1).map(str::to_string).chain(WORDS.lines().map(str::to_uppercase)).filter(|w| self.fits(w)).collect();
        if fits.iter().all(|w| *w == fits[0]) && !fits.is_empty() || self.known.iter().all(Option::is_some) {
            let word = fits.first().cloned().unwrap_or_else(|| self.known.iter().map(|k| k.unwrap_or(b'?') as char).collect());
            self.say = format!("Is it {word}?");
            self.asked = Some(Asked::Word(word));
            return;
        }
        let mut best = (0, b'E');
        for b in b'A'..=b'Z' {
            let n = fits.iter().filter(|w| w.as_bytes().contains(&b)).count();
            if !self.tried.contains(&b) && (n, any(rng, 2)) > (best.0, 0) {
                best = (n, b);
            }
        }
        if best.0 == 0 {
            // Not in the word list: go on with the letters used most.
            best.1 = b"EAIOTNSRLUDCHMPGBYFWKVXJZQ".iter().copied().find(|b| !self.tried.contains(b)).unwrap_or(b'E');
        }
        let letter = best.1 as char;
        let one = if "AEFHILMNORSX".contains(letter) { "an" } else { "a" };
        self.say = format!("{}Is there {one} {letter}? Tap every square where it goes.", if best.0 == 0 { "I do not know this word. " } else { "" });
        self.asked = Some(Asked::Letter(best.1));
    }
}

fn hang_key(g: &mut GamesState, ch: char) -> GameCommand {
    let t = &mut g.hangman;
    let b = ch.to_ascii_uppercase() as u8;
    if t.turned || t.over || t.tried.contains(&b) || !b.is_ascii_uppercase() {
        return GameCommand::None;
    }
    t.tried.push(b);
    let times = t.word.bytes().filter(|&w| w == b).count();
    let left = LIVES - t.wrong();
    if t.word.bytes().all(|w| t.tried.contains(&w)) {
        (t.over, t.say) = (true, format!("{}! You got it.", t.word));
        g.stats.hangman_won += 1;
        return GameCommand::StatsChanged;
    }
    if left == 0 {
        (t.over, t.say) = (true, format!("It was {}.", t.word));
        return GameCommand::Redraw;
    }
    let topic = if t.any_word { String::new() } else { format!("  ·  Topic: {}", t.topic) };
    t.say = match times {
        0 if left == 1 => format!("No {}. Only one try left!{topic}", b as char),
        0 => format!("No {}. {left} tries left{topic}", b as char),
        1 => format!("One {}{topic}", b as char),
        n => format!("{n} times {}{topic}", b as char),
    };
    GameCommand::Redraw
}

/// Your answer to what Modesty asked.
fn hang_answer(g: &mut GamesState, yes: bool) -> GameCommand {
    let mut rng = g.rng_state;
    let t = &mut g.hangman;
    let Some(asked) = t.asked.take().filter(|_| !t.over) else { return GameCommand::None };
    let right = match asked {
        Asked::Letter(b) => {
            t.tried.push(b);
            for &i in &t.marks {
                t.known[i] = Some(b);
            }
            !std::mem::take(&mut t.marks).is_empty()
        }
        Asked::Word(word) if yes => {
            t.known = word.bytes().map(Some).collect();
            (t.over, t.say) = (true, format!("{word}! That was fun. Think of another one."));
            return GameCommand::Redraw;
        }
        Asked::Word(word) => {
            t.refused.push(word);
            false
        }
    };
    t.misses += usize::from(!right);
    if t.misses >= LIVES || (t.known.iter().all(Option::is_some) && !right) {
        (t.over, t.say) = (true, "I give up. You win!".to_string());
        g.stats.hangman_won += 1;
        return GameCommand::StatsChanged;
    }
    t.think(&mut rng);
    g.rng_state = rng;
    GameCommand::Redraw
}

fn hang_act(g: &mut GamesState, act: Act) -> GameCommand {
    let t = &mut g.hangman;
    match act {
        Act::Letter(c) => return hang_key(g, c),
        Act::Yes => return hang_answer(g, true),
        Act::No => {
            t.marks.clear();
            return hang_answer(g, false);
        }
        Act::Cell(i) => {
            if !matches!(t.asked, Some(Asked::Letter(_))) || t.known.get(i).is_none_or(Option::is_some) {
                return GameCommand::None;
            }
            match t.marks.iter().position(|&m| m == i) {
                Some(at) => {
                    t.marks.remove(at);
                }
                None => t.marks.push(i),
            }
            return GameCommand::Redraw;
        }
        Act::Length(n) => {
            if t.turned && t.known.is_empty() {
                t.known = vec![None; n];
                let mut rng = g.rng_state;
                g.hangman.think(&mut rng);
                g.rng_state = rng;
                return GameCommand::Redraw;
            }
            return GameCommand::None;
        }
        Act::New if t.turned => *t = Hangman::guessing(t.any_word),
        Act::New => *t = Hangman::new(t.any_word, &mut g.rng_state),
        Act::Mode if t.turned => *t = Hangman::new(t.any_word, &mut g.rng_state),
        Act::Mode => *t = Hangman::guessing(t.any_word),
        Act::Level => *t = Hangman::new(!t.any_word, &mut g.rng_state),
        _ => return GameCommand::None,
    }
    GameCommand::RedrawFull
}

fn draw_gallows(canvas: &mut Canvas, x: i32, y: i32, wrong: usize) {
    // The frame stands from the start in gray, and is drawn over in black as tries go.
    let bars = [
        (1, (0, 700), (430, 700), 22), (2, (110, 700), (110, 0), 22), (3, (110, 0), (460, 0), 22), (3, (110, 130), (230, 0), 16), (4, (450, 0), (450, 110), 10),
        (6, (450, 236), (450, 450), 14), (7, (450, 280), (360, 370), 14), (7, (450, 280), (540, 370), 14), (8, (450, 450), (375, 590), 14), (8, (450, 450), (525, 590), 14),
    ];
    for (ink, from, to) in [(RULE_GRAY, 1, 3), (BLACK, 1, wrong)] {
        for (_, a, b, thick) in bars.iter().filter(|b| (from..=to).contains(&b.0)) {
            canvas.draw_thick_line(x + a.0, y + a.1, x + b.0, y + b.1, *thick, ink);
        }
    }
    if wrong >= 5 {
        canvas.fill_circle(x + 450, y + 172, 66, BLACK);
        canvas.fill_circle(x + 450, y + 172, 54, WHITE);
        for dx in [-22, 22] {
            canvas.fill_circle(x + 450 + dx, y + 160, 7, BLACK);
        }
        canvas.draw_thick_line(x + 430, y + 200, x + 470, y + 200, 6, BLACK);
    }
}

pub fn draw_hangman(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let t = g.hangman.clone();
    let sub = format!("{} of {LIVES} tries used  ·  Won: {}", t.wrong(), g.stats.hangman_won);
    let top = g.draw_header(canvas, fonts, w, "HANGMAN", &sub, Some(("New word", GameAction::Play(Act::New))));
    let mode = if t.turned { "Modesty guesses" } else { "You guess" };
    let mut keys = vec![(mode, false, Act::Mode)];
    if !t.turned {
        keys.push((if t.any_word { "Any word" } else { "With a topic" }, false, Act::Level));
    }
    g.draw_keys(canvas, fonts, w, top + 22, &keys);
    draw_gallows(canvas, w / 2 - 270, top + 200, t.wrong());
    let y = top + 1010;
    draw_say(canvas, fonts, w, y, &t.say);
    // The word, a square for each letter.
    let shown: Vec<(Option<u8>, bool)> = if t.turned {
        let asked = if let Some(Asked::Letter(b)) = t.asked { b } else { 0 };
        t.known.iter().enumerate().map(|(i, k)| if t.marks.contains(&i) { (Some(asked), true) } else { (*k, false) }).collect()
    } else {
        t.word.bytes().map(|b| (Some(b).filter(|b| t.over || t.tried.contains(b)), t.over && !t.tried.contains(&b))).collect()
    };
    let n = shown.len() as i32;
    if n > 0 {
        let s = (1640 / n).min(170);
        let x = (w - n * s) / 2;
        for (i, (letter, marked)) in shown.iter().enumerate() {
            let at = Rect::new(x + i as i32 * s + 8, y + 70, s - 16, s - 4);
            canvas.fill_rounded_rect(at, 12, if *marked { RULE_GRAY } else { WHITE }, Some((if letter.is_some() { 5 } else { 3 }, BLACK)));
            if let Some(b) = letter {
                fonts.draw_centered(canvas, at.x + at.w / 2, at.y + at.h / 2, &(*b as char).to_string(), s as f32 * 0.6, true, BLACK, None);
            }
            if t.turned {
                hit(g, at, Act::Cell(i));
            }
        }
    }
    let y = y + 320;
    if !t.turned {
        draw_letters(g, canvas, fonts, w, y, &t);
    } else if t.known.is_empty() {
        for k in 0..9 {
            let at = Rect::new((w - 5 * 250) / 2 + (k % 5) * 250 + 12 + if k > 4 { 125 } else { 0 }, y - 120 + (k / 5) * 220, 226, 190);
            canvas.fill_rounded_rect(at, 24, WHITE, Some((4, BLACK)));
            fonts.draw_centered(canvas, at.x + at.w / 2, at.y + at.h / 2, &(k + 4).to_string(), 84.0, true, BLACK, None);
            hit(g, at, Act::Length(k as usize + 4));
        }
    } else if !t.over {
        let keys: [(&str, bool, Act); 2] = match (&t.asked, t.marks.is_empty()) {
            (Some(Asked::Word(_)), _) => [("Yes, that is it", true, Act::Yes), ("No", false, Act::No)],
            (_, true) => [("It is not in there", true, Act::No), ("", false, Act::No)],
            _ => [("That is all of them", true, Act::Yes), ("", false, Act::No)],
        };
        let keys: Vec<_> = keys.into_iter().filter(|k| !k.0.is_empty()).collect();
        let wide = 620;
        for (i, (label, filled, act)) in keys.iter().enumerate() {
            let x = (w - keys.len() as i32 * (wide + 40) + 40) / 2 + i as i32 * (wide + 40);
            let at = Rect::new(x, y + 10, wide, 150);
            canvas.fill_rounded_rect(at, 24, if *filled { BLACK } else { WHITE }, Some((4, BLACK)));
            fonts.draw_centered(canvas, at.x + wide / 2, at.y + 75, label, 46.0, true, if *filled { WHITE } else { BLACK }, None);
            hit(g, at, *act);
        }
        let gone: String = t.tried.iter().filter(|b| !t.known.contains(&Some(**b))).map(|b| format!("{}  ", *b as char)).collect();
        if !gone.is_empty() {
            fonts.draw_centered(canvas, w / 2, y + 280, &format!("Not in it:  {gone}"), 44.0, false, DARK_GRAY, Some(w - 160));
        }
    }
}

fn draw_letters(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, y: i32, t: &Hangman) {
    let (kw, kh, gap) = (160, 176, 12);
    for (r, row) in ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"].iter().enumerate() {
        let x = (w - row.len() as i32 * (kw + gap) + gap) / 2;
        for (i, b) in row.bytes().enumerate() {
            let at = Rect::new(x + i as i32 * (kw + gap), y + r as i32 * (kh + gap), kw, kh);
            let (used, there) = (t.tried.contains(&b), t.word.as_bytes().contains(&b));
            let (fill, ink) = if used && there { (BLACK, WHITE) } else if used { (LIGHT_BG, MID_GRAY) } else { (WHITE, BLACK) };
            canvas.fill_rounded_rect(at, 18, fill, Some((if used && !there { 2 } else { 4 }, if used && !there { MID_GRAY } else { BLACK })));
            fonts.draw_centered(canvas, at.x + kw / 2, at.y + kh / 2, &(b as char).to_string(), 68.0, true, ink, None);
            hit(g, at, Act::Letter(b as char));
        }
    }
}

// ---- Spelling Bee --------------------------------------------------------------------------------

const RANKS: [(usize, &str); 9] = [(0, "Beginner"), (3, "Good start"), (8, "Moving up"), (15, "Good"), (25, "Solid"), (35, "Nice"), (45, "Great"), (55, "Amazing"), (70, "Genius")];

#[derive(Debug, Clone)]
pub struct Bee {
    /// The letter in the middle comes first.
    pub letters: [u8; 7],
    pub words: Vec<&'static str>,
    pub rare: Vec<&'static str>,
    pub found: Vec<String>,
    pub typed: String,
    pub points: usize,
    /// All words are shown, so nothing more can be won.
    pub shown: bool,
    /// "Show all words" was tapped once; it ends the round, so it asks for a second tap.
    sure: bool,
    say: String,
}

/// One point for four letters, else one for each letter; seven more for a word with all seven.
pub fn bee_points(word: &str) -> usize {
    let all = (b'a'..=b'z').filter(|b| word.bytes().any(|w| w.eq_ignore_ascii_case(b))).count() == 7;
    (if word.len() == 4 { 1 } else { word.len() }) + if all { 7 } else { 0 }
}

impl Bee {
    pub fn new(at: usize) -> Self {
        let line = BEES.lines().nth(at % BEES.lines().count()).unwrap_or("");
        let (letters, words) = line.split_once(' ').unwrap_or(("", ""));
        let (common, rare) = words.split_once('|').unwrap_or((words, ""));
        let mut seven = [b'?'; 7];
        letters.bytes().zip(&mut seven).for_each(|(b, to)| *to = b.to_ascii_uppercase());
        Self { letters: seven, words: common.split_whitespace().collect(), rare: rare.split_whitespace().collect(), found: vec![], typed: String::new(), points: 0, shown: false, sure: false, say: "Make words that have the middle letter. Use letters as often as you like.".to_string() }
    }
    pub fn most(&self) -> usize {
        self.words.iter().map(|w| bee_points(w)).sum()
    }
    fn all(&self) -> bool {
        self.words.iter().all(|w| self.found.iter().any(|f| f.eq_ignore_ascii_case(w)))
    }
    pub fn rank(&self) -> usize {
        RANKS.iter().rposition(|(share, _)| self.points * 100 >= share * self.most()).unwrap_or(0)
    }
}

fn bee_enter(g: &mut GamesState) -> GameCommand {
    let t = &mut g.bee;
    let word = std::mem::take(&mut t.typed);
    if word.is_empty() {
        return GameCommand::None;
    }
    let known = |list: &[&str]| list.iter().any(|w| w.eq_ignore_ascii_case(&word));
    let problem = if word.len() < 4 {
        Some("Four letters at least.".to_string())
    } else if !word.as_bytes().contains(&t.letters[0]) {
        Some(format!("{word} has no {} in it.", t.letters[0] as char))
    } else if t.found.contains(&word) {
        Some(format!("You have {word} already."))
    } else if !known(&t.words) && !known(&t.rare) {
        Some(format!("{word} is not in my word list."))
    } else {
        None
    };
    if let Some(why) = problem {
        t.say = why;
        return GameCommand::Redraw;
    }
    let before = t.rank();
    let points = bee_points(&word);
    t.points += points;
    let seven = points > word.len();
    let rare = known(&t.rare);
    t.found.push(word.clone());
    t.found.sort();
    let what = if seven { "all seven letters!" } else if rare { "a rare one!" } else { "good." };
    t.say = format!("{word}, {what} {points} {}", if points == 1 { "point" } else { "points" });
    g.stats.bee_best = g.stats.bee_best.max(t.points as u32);
    if t.all() {
        t.say = "Every single word! You are the Queen Bee.".to_string();
        g.stats.bee_queen += 1;
    } else if t.rank() > before {
        t.say = format!("{} You are now: {}", t.say, RANKS[t.rank()].1);
        if t.rank() == RANKS.len() - 1 {
            g.stats.bee_genius += 1;
        }
    }
    GameCommand::StatsChanged
}

fn bee_act(g: &mut GamesState, act: Act) -> GameCommand {
    if act == Act::New {
        g.stats.bee_next += 1;
        g.bee = Bee::new(g.stats.bee_next);
        return GameCommand::StatsChanged;
    }
    if g.bee.shown {
        return GameCommand::None;
    }
    let t = &mut g.bee;
    let sure = std::mem::take(&mut t.sure);
    match act {
        Act::Auto if !sure && !t.all() => (t.sure, t.say) = (true, "Tap it once more to see all the words. That ends this round.".to_string()),
        Act::Letter(c) if t.typed.len() < 16 => t.typed.push(c),
        Act::Back => {
            if t.typed.pop().is_none() {
                return GameCommand::None;
            }
        }
        Act::Shuffle => {
            shuffle(&mut t.letters[1..], &mut g.rng_state);
        }
        Act::Enter => return bee_enter(g),
        Act::Auto => (t.shown, t.typed, t.say) = (true, String::new(), "These are all the words. Yours are the bold ones.".to_string()),
        _ => return GameCommand::None,
    }
    GameCommand::Redraw
}

pub(super) fn draw_hex(canvas: &mut Canvas, x: i32, y: i32, r: f32, ink: u8) {
    let corners: Vec<(i32, i32)> = (0..6).map(|k| (k as f32 * std::f32::consts::FRAC_PI_3).sin_cos()).map(|(s, c)| (x + (c * r).round() as i32, y + (s * r).round() as i32)).collect();
    canvas.fill_poly(&corners, ink);
}

pub fn draw_bee(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, h: i32) {
    let t = g.bee.clone();
    let sub = format!("{} points  ·  {} of {} words  ·  Genius: {} times", t.points, t.found.iter().filter(|f| t.words.iter().any(|w| w.eq_ignore_ascii_case(f))).count(), t.words.len(), g.stats.bee_genius);
    let top = g.draw_header(canvas, fonts, w, "SPELLING BEE", &sub, Some(("New letters", GameAction::Play(Act::New))));
    // The way to Genius, a dot for every rank.
    let (x, y, long) = (150, top + 118, w - 300);
    let part = (t.points as f32 / (t.most() as f32 * 0.7)).min(1.0);
    canvas.draw_thick_line(x, y, x + long, y, 6, RULE_GRAY);
    canvas.draw_thick_line(x, y, x + (long as f32 * part) as i32, y, 14, BLACK);
    let rank = t.rank();
    for (i, (share, name)) in RANKS.iter().enumerate() {
        let at = x + long * *share as i32 / 70;
        canvas.fill_circle(at, y, if i == rank { 24 } else { 15 }, BLACK);
        if i > rank {
            canvas.fill_circle(at, y, 11, WHITE);
        }
        if i == rank {
            fonts.draw_centered(canvas, at.clamp(150, w - 150), y - 56, name, 38.0, true, BLACK, None);
        } else if i == RANKS.len() - 1 {
            fonts.draw_centered(canvas, at, y - 56, name, 30.0, false, DARK_GRAY, None);
        }
    }
    draw_say(canvas, fonts, w, top + 214, &t.say);
    let typed = if t.typed.is_empty() { "…".to_string() } else { t.typed.clone() };
    fonts.draw_centered(canvas, w / 2, top + 330, &typed, 104.0, true, if t.typed.is_empty() { MID_GRAY } else { BLACK }, Some(w - 160));
    // Seven combs.
    let (cx, cy, r) = (w / 2, top + 840, 164.0f32);
    for (i, &letter) in t.letters.iter().enumerate() {
        let turn = (i as f32 * 60.0 - 90.0).to_radians();
        let far = if i == 0 { 0.0 } else { r * 3f32.sqrt() + 14.0 };
        let (x, y) = (cx + (turn.cos() * far) as i32, cy + (turn.sin() * far) as i32);
        draw_hex(canvas, x, y, r, BLACK);
        if i > 0 {
            draw_hex(canvas, x, y, r - 6.0, WHITE);
        }
        fonts.draw_centered(canvas, x, y, &(letter as char).to_string(), 116.0, true, if i == 0 { WHITE } else { BLACK }, None);
        hit(g, Rect::new(x - 122, y - 122, 244, 244), Act::Letter(letter as char));
    }
    let y = top + 1330;
    for (i, (label, filled, act)) in [("Delete", false, Act::Back), ("Shuffle", false, Act::Shuffle), ("Enter", true, Act::Enter)].into_iter().enumerate() {
        let at = Rect::new(w / 2 - 630 + i as i32 * 430, y, 400, 130);
        canvas.fill_rounded_rect(at, 65, if filled { BLACK } else { WHITE }, Some((4, BLACK)));
        fonts.draw_centered(canvas, at.x + 200, at.y + 65, label, 48.0, true, if filled { WHITE } else { BLACK }, None);
        hit(g, at, act);
    }
    let y = y + 190;
    let list: Vec<(String, bool)> = if t.shown {
        let mut all: Vec<String> = t.words.iter().map(|w| w.to_uppercase()).chain(t.found.iter().cloned()).collect();
        all.sort();
        all.dedup();
        all.into_iter().map(|w| (w.clone(), t.found.contains(&w))).collect()
    } else {
        t.found.iter().map(|w| (w.clone(), false)).collect()
    };
    fonts.draw_text(canvas, 130, y, if t.shown { "All words" } else { "Your words" }, 38.0, true, BLACK, None);
    if !t.shown {
        g.draw_btn(canvas, fonts, Rect::new(w - 130 - 340, y - 16, 340, 78), "Show all words", false, GameAction::Play(Act::Auto));
    }
    draw_columns(canvas, fonts, Rect::new(130, y + 84, w - 240, h - y - 100), 5, 36.0, &list, false);
}

// ---- for all three -------------------------------------------------------------------------------

pub fn act(g: &mut GamesState, kind: GameKind, act: Act) -> GameCommand {
    match kind {
        GameKind::WordSearch => search_act(g, act),
        GameKind::Hangman => hang_act(g, act),
        GameKind::SpellingBee => bee_act(g, act),
        _ => GameCommand::None,
    }
}
