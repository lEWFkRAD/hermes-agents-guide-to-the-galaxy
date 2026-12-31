//! Checkers, Reversi, Dots and Boxes, and Battleship: against Modesty, or for two at one table.
use super::{xorshift64, Act, GameAction, GameCommand, GameHit, GamesState};
use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, RULE_GRAY, WHITE};
use crate::font::Fonts;

pub const LEVELS: [&str; 3] = ["Easy", "Medium", "Hard"];
/// The player at the bottom is 1, Modesty (or the second player) is -1.
const YOU: i8 = 1;
const OTHER: i8 = -1;

fn level_key(level: u8) -> String {
    format!("Level: {}", LEVELS[level.min(2) as usize])
}

fn other_key(friend: bool) -> &'static str {
    if friend { "Two players" } else { "Against Modesty" }
}

pub(super) fn hit(g: &mut GamesState, rect: Rect, act: Act) {
    g.hits.push(GameHit { rect, action: GameAction::Play(act) });
}

/// The line that says what is going on, under the keys.
pub(super) fn draw_say(canvas: &mut Canvas, fonts: &Fonts, w: i32, y: i32, text: &str) {
    fonts.draw_centered(canvas, w / 2, y, text, 40.0, true, BLACK, Some(w - 120));
}

fn disc(canvas: &mut Canvas, x: i32, y: i32, r: i32, side: i8) {
    canvas.fill_circle(x, y, r, BLACK);
    if side == OTHER {
        canvas.fill_circle(x, y, r - 5, WHITE);
        canvas.fill_circle(x, y, r - 18, BLACK);
        canvas.fill_circle(x, y, r - 21, WHITE);
    } else {
        canvas.fill_circle(x, y, r - 16, WHITE);
        canvas.fill_circle(x, y, r - 19, BLACK);
    }
}

/// A square board of eight by eight. Returns the top left corner and the size of a square.
fn draw_squares(canvas: &mut Canvas, w: i32, top: i32, chequered: bool) -> (i32, i32, i32) {
    let s = 208;
    let x = (w - 8 * s) / 2;
    canvas.fill_rect(Rect::new(x - 10, top - 10, 8 * s + 20, 8 * s + 20), BLACK);
    for i in 0..64 {
        let (r, c) = (i / 8, i % 8);
        let at = Rect::new(x + c * s, top + r * s, s, s);
        canvas.fill_rect(at, if chequered && (r + c) % 2 == 1 { RULE_GRAY } else { WHITE });
        if !chequered {
            canvas.stroke_rect(at, 2, DARK_GRAY);
        }
    }
    (x, top, s)
}

// ---- Checkers ------------------------------------------------------------------------------------

type Squares = [i8; 64];
/// The squares a piece stands on, one after the other. More than two when it jumps on.
type Path = Vec<usize>;

#[derive(Debug, Clone)]
pub struct Checkers {
    /// 1 and 2 are your men and kings, -1 and -2 the others.
    pub board: Squares,
    pub turn: i8,
    pub level: u8,
    pub friend: bool,
    pub picked: Path,
    pub last: Path,
    pub over: bool,
    /// Moves without a capture or a man going forward.
    quiet: u32,
    history: Vec<(Squares, i8, u32)>,
    say: String,
}

impl Checkers {
    pub fn new(level: u8, friend: bool) -> Self {
        let mut board = [0; 64];
        for (i, square) in board.iter_mut().enumerate() {
            if (i / 8 + i % 8) % 2 == 1 {
                *square = if i / 8 < 3 { OTHER } else if i / 8 > 4 { YOU } else { 0 };
            }
        }
        Self { board, turn: YOU, level, friend, picked: vec![], last: vec![], over: false, quiet: 0, history: vec![], say: "You are black and begin. Tap a piece, then where it goes.".to_string() }
    }
}

fn jumps_from(b: &Squares, path: &mut Path, side: i8, piece: i8, out: &mut Vec<Path>) {
    let at = path[path.len() - 1] as i32;
    let mut on = false;
    for dr in [-1, 1] {
        if piece.abs() == 1 && dr != -(side as i32) {
            continue;
        }
        for dc in [-1, 1] {
            let (r, c) = (at / 8 + 2 * dr, at % 8 + 2 * dc);
            if !(0..8).contains(&r) || !(0..8).contains(&c) {
                continue;
            }
            let (over, to) = (((at / 8 + dr) * 8 + at % 8 + dc) as usize, (r * 8 + c) as usize);
            if b[over].signum() != -side || b[to] != 0 {
                continue;
            }
            on = true;
            let mut next = *b;
            next[at as usize] = 0;
            next[over] = 0;
            next[to] = piece;
            path.push(to);
            // A man that reaches the far row becomes a king and stops there.
            if piece.abs() == 1 && (r == 0 || r == 7) {
                out.push(path.clone());
            } else {
                jumps_from(&next, path, side, piece, out);
            }
            path.pop();
        }
    }
    if !on && path.len() > 1 {
        out.push(path.clone());
    }
}

/// All moves. Whoever can capture has to.
pub fn checkers_moves(b: &Squares, side: i8) -> Vec<Path> {
    let mut out = Vec::new();
    for i in (0..64).filter(|&i| b[i].signum() == side) {
        jumps_from(b, &mut vec![i], side, b[i], &mut out);
    }
    if !out.is_empty() {
        return out;
    }
    for i in (0..64).filter(|&i| b[i].signum() == side) {
        for dr in [-1i32, 1] {
            if b[i].abs() == 1 && dr != -(side as i32) {
                continue;
            }
            for dc in [-1i32, 1] {
                let (r, c) = (i as i32 / 8 + dr, i as i32 % 8 + dc);
                if (0..8).contains(&r) && (0..8).contains(&c) && b[(r * 8 + c) as usize] == 0 {
                    out.push(vec![i, (r * 8 + c) as usize]);
                }
            }
        }
    }
    out
}

/// Makes a move and says how many pieces it took.
pub fn checkers_play(b: &mut Squares, path: &[usize]) -> usize {
    let mut taken = 0;
    for step in path.windows(2) {
        let (a, z) = (step[0], step[1]);
        b[z] = b[a];
        b[a] = 0;
        if (a / 8).abs_diff(z / 8) == 2 {
            b[(a + z) / 2] = 0;
            taken += 1;
        }
    }
    let end = path[path.len() - 1];
    if (b[end] == 1 && end < 8) || (b[end] == -1 && end >= 56) {
        b[end] *= 2;
    }
    taken
}

fn checkers_worth(b: &Squares, side: i8) -> i32 {
    let mut sum = 0;
    for (i, &p) in b.iter().enumerate().filter(|(_, p)| **p != 0) {
        let (r, c) = ((i / 8) as i32, (i % 8) as i32);
        let forward = if p > 0 { 7 - r } else { r };
        let middle = 3 - (c - 3).abs().min((c - 4).abs());
        // The back row keeps the others from getting kings.
        let v = if p.abs() == 2 { 170 + middle * 3 + (3 - (r - 3).abs().min((r - 4).abs())) * 3 } else { 100 + forward * 3 + middle * 2 + if forward == 0 { 8 } else { 0 } };
        sum += v * (p.signum() * side) as i32;
    }
    sum
}

fn checkers_search(b: &Squares, side: i8, depth: i32, mut alpha: i32, beta: i32) -> i32 {
    let moves = checkers_moves(b, side);
    if moves.is_empty() {
        return -10_000 - depth;
    }
    let capture = (moves[0][0] / 8).abs_diff(moves[0][1] / 8) == 2;
    if depth <= 0 && (!capture || depth < -8) {
        return checkers_worth(b, side);
    }
    for path in moves {
        let mut next = *b;
        checkers_play(&mut next, &path);
        let v = -checkers_search(&next, -side, depth - 1, -beta, -alpha);
        alpha = alpha.max(v);
        if alpha >= beta {
            break;
        }
    }
    alpha
}

/// The best of the moves by their worth; moves that are as good take turns.
fn best<M: Clone>(moves: &[M], rng: &mut u64, spread: i32, mut worth: impl FnMut(&M) -> i32) -> Option<M> {
    let mut found: Option<(i32, M)> = None;
    for m in moves {
        let v = worth(m) + if spread > 0 { (xorshift64(rng) % spread as u64) as i32 } else { 0 };
        if found.as_ref().is_none_or(|(b, _)| v > *b) {
            found = Some((v, m.clone()));
        }
    }
    found.map(|(_, m)| m)
}

fn checkers_after(g: &mut GamesState, path: Path) -> GameCommand {
    let t = &mut g.checkers;
    let man = t.board[path[0]].abs() == 1;
    t.history.push((t.board, t.turn, t.quiet));
    let taken = checkers_play(&mut t.board, &path);
    t.quiet = if taken > 0 || man { 0 } else { t.quiet + 1 };
    (t.last, t.picked, t.turn) = (path, vec![], -t.turn);
    let stuck = checkers_moves(&t.board, t.turn).is_empty();
    if stuck {
        t.over = true;
        let you = t.turn == OTHER;
        t.say = match (you, t.friend) {
            (true, false) => "You win!".to_string(),
            (false, false) => "Modesty wins this one.".to_string(),
            (true, true) => "Black wins!".to_string(),
            (false, true) => "White wins!".to_string(),
        };
        if you && !t.friend {
            g.stats.checkers_won += 1;
            return GameCommand::StatsChanged;
        }
        return GameCommand::Redraw;
    }
    if t.quiet >= 60 {
        t.over = true;
        t.say = "Nobody gets anywhere: a draw.".to_string();
        return GameCommand::Redraw;
    }
    if t.turn == OTHER && !t.friend {
        t.say = "Modesty is thinking…".to_string();
        return GameCommand::Reply;
    }
    let must = checkers_moves(&t.board, t.turn).first().is_some_and(|p| (p[0] / 8).abs_diff(p[1] / 8) == 2);
    let who = if t.friend { if t.turn == YOU { "Black" } else { "White" } } else { "You" };
    let said = if t.friend || taken == 0 { String::new() } else { format!("Modesty took {taken}. ") };
    t.say = if must { format!("{said}{who} can capture, so {} must.", if who == "You" { "you" } else { "it" }) } else { format!("{said}{} turn.", if who == "You" { "Your".to_string() } else { format!("{who}'s") }) };
    GameCommand::Redraw
}

fn checkers_reply(g: &mut GamesState) -> GameCommand {
    let t = &g.checkers;
    let (board, level) = (t.board, t.level);
    let moves = checkers_moves(&board, OTHER);
    // Hard looks as far ahead as a moment allows: further on a fast machine, and when few pieces are left.
    let (depths, spread) = [(1..=1, 60), (4..=4, 8), (4..=11, 3)][level.min(2) as usize].clone();
    let mut rng = g.rng_state;
    let begun = std::time::Instant::now();
    let mut chosen = None;
    for depth in depths {
        chosen = best(&moves, &mut rng, spread, |path| {
            let mut next = board;
            checkers_play(&mut next, path);
            -checkers_search(&next, YOU, depth, -20_000, 20_000)
        });
        if moves.len() < 2 || begun.elapsed().as_millis() > 220 {
            break;
        }
    }
    g.rng_state = rng;
    chosen.map_or(GameCommand::Redraw, |path| checkers_after(g, path))
}

fn checkers_tap(g: &mut GamesState, square: usize) -> GameCommand {
    let t = &mut g.checkers;
    if t.over || (t.turn == OTHER && !t.friend) {
        return GameCommand::None;
    }
    let moves = checkers_moves(&t.board, t.turn);
    if t.board[square].signum() == t.turn && t.picked.first() != Some(&square) {
        if !moves.iter().any(|m| m[0] == square) {
            t.say = if moves[0].len() > 2 || (moves[0][0] / 8).abs_diff(moves[0][1] / 8) == 2 { "Another piece can capture, so it must." } else { "This one cannot move." }.to_string();
            t.picked = vec![];
        } else {
            t.picked = vec![square];
        }
        return GameCommand::Redraw;
    }
    if t.picked.is_empty() {
        return GameCommand::None;
    }
    let fits: Vec<&Path> = moves.iter().filter(|m| m.starts_with(&t.picked)).collect();
    // Straight to the end of a row of jumps, when only one way leads there.
    let ends: Vec<&&Path> = fits.iter().filter(|m| m[m.len() - 1] == square).collect();
    if ends.len() == 1 {
        let path = (*ends[0]).clone();
        return checkers_after(g, path);
    }
    let mut next = t.picked.clone();
    next.push(square);
    if fits.iter().any(|m| m.starts_with(&next)) {
        if let Some(whole) = fits.iter().find(|m| ***m == next) {
            let path = (*whole).clone();
            return checkers_after(g, path);
        }
        t.picked = next;
    } else {
        t.picked = vec![];
    }
    GameCommand::Redraw
}

pub fn draw_checkers(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let count = |s: i8| g.checkers.board.iter().filter(|p| p.signum() == s).count();
    let sub = format!("Black {}  ·  White {}  ·  Won: {}", count(YOU), count(OTHER), g.stats.checkers_won);
    let top = g.draw_header(canvas, fonts, w, "CHECKERS", &sub, Some(("New game", GameAction::Play(Act::New))));
    let t = g.checkers.clone();
    g.draw_keys(canvas, fonts, w, top + 26, &[(&level_key(t.level), false, Act::Level), (other_key(t.friend), false, Act::Mode), ("Take back", false, Act::Undo)]);
    draw_say(canvas, fonts, w, top + 160, &t.say);
    let (x, y, s) = draw_squares(canvas, w, top + 230, true);
    let moves = if t.over || (t.turn == OTHER && !t.friend) { vec![] } else { checkers_moves(&t.board, t.turn) };
    let next: Vec<usize> = moves.iter().filter(|m| !t.picked.is_empty() && m.starts_with(&t.picked)).flat_map(|m| [m[t.picked.len()], m[m.len() - 1]]).collect();
    for i in 0..64 {
        let at = Rect::new(x + (i % 8) as i32 * s, y + (i / 8) as i32 * s, s, s);
        let (cx, cy) = (at.x + s / 2, at.y + s / 2);
        if t.last.contains(&i) {
            canvas.stroke_rect(at, 6, MID_GRAY);
        }
        let p = t.board[i];
        if p != 0 {
            disc(canvas, cx, cy, 82, p.signum());
            if p.abs() == 2 {
                fonts.draw_centered(canvas, cx, cy + 4, "♛", 92.0, false, if p > 0 { WHITE } else { BLACK }, None);
            }
        }
        if t.picked.contains(&i) {
            canvas.stroke_rect(at, 12, BLACK);
        } else if next.contains(&i) {
            canvas.fill_circle(cx, cy, 24, BLACK);
        } else if t.picked.is_empty() && moves.iter().any(|m| m[0] == i) && moves.first().is_some_and(|m| (m[0] / 8).abs_diff(m[1] / 8) == 2) {
            canvas.stroke_rect(at, 6, BLACK);
        }
        if (i / 8 + i % 8) % 2 == 1 {
            hit(g, at, Act::Cell(i));
        }
    }
}

// ---- Reversi -------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Reversi {
    pub board: Squares,
    pub turn: i8,
    pub level: u8,
    pub friend: bool,
    pub over: bool,
    last: Option<usize>,
    turned: Vec<usize>,
    history: Vec<(Squares, i8)>,
    say: String,
}

impl Reversi {
    pub fn new(level: u8, friend: bool) -> Self {
        let mut board = [0; 64];
        (board[27], board[36], board[28], board[35]) = (OTHER, OTHER, YOU, YOU);
        Self { board, turn: YOU, level, friend, over: false, last: None, turned: vec![], history: vec![], say: "You are black and begin. Enclose white discs to turn them.".to_string() }
    }
}

/// The discs that turn when `side` plays on `at`.
pub fn reversi_turns(b: &Squares, side: i8, at: usize) -> Vec<usize> {
    let mut all = Vec::new();
    if b[at] != 0 {
        return all;
    }
    for (dr, dc) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
        let (mut r, mut c) = (at as i32 / 8 + dr, at as i32 % 8 + dc);
        let start = all.len();
        while (0..8).contains(&r) && (0..8).contains(&c) && b[(r * 8 + c) as usize] == -side {
            all.push((r * 8 + c) as usize);
            (r, c) = (r + dr, c + dc);
        }
        if !((0..8).contains(&r) && (0..8).contains(&c) && b[(r * 8 + c) as usize] == side) {
            all.truncate(start);
        }
    }
    all
}

pub fn reversi_moves(b: &Squares, side: i8) -> Vec<usize> {
    (0..64).filter(|&i| !reversi_turns(b, side, i).is_empty()).collect()
}

pub fn reversi_play(b: &Squares, side: i8, at: usize) -> Squares {
    let mut next = *b;
    for i in reversi_turns(b, side, at) {
        next[i] = side;
    }
    next[at] = side;
    next
}

/// What a square is worth: corners are everything, the squares beside them give them away.
const PLACES: [[i32; 4]; 4] = [[120, -25, 20, 6], [-25, -45, -5, -4], [20, -5, 14, 3], [6, -4, 3, 3]];

fn reversi_worth(b: &Squares, side: i8) -> i32 {
    let mut sum = 0;
    for (i, &p) in b.iter().enumerate().filter(|(_, p)| **p != 0) {
        let (r, c) = ((i / 8).min(7 - i / 8), (i % 8).min(7 - i % 8));
        let corner = (i / 8 / 4 * 7) * 8 + i % 8 / 4 * 7;
        // Beside a corner that is taken already there is nothing to lose.
        let v = if b[corner] != 0 && r < 2 && c < 2 { PLACES[r][c].max(12) } else { PLACES[r][c] };
        sum += v * (p * side) as i32;
    }
    sum + 9 * (reversi_moves(b, side).len() as i32 - reversi_moves(b, -side).len() as i32)
}

fn reversi_count(b: &Squares, side: i8) -> i32 {
    b.iter().map(|&p| (p * side) as i32).sum()
}

fn reversi_search(b: &Squares, side: i8, depth: i32, mut alpha: i32, beta: i32, passed: bool) -> i32 {
    let mut moves = reversi_moves(b, side);
    if moves.is_empty() {
        return if passed { reversi_count(b, side) * 1000 } else { -reversi_search(b, -side, depth, -beta, -alpha, true) };
    }
    if depth <= 0 {
        return reversi_worth(b, side);
    }
    moves.sort_by_key(|&i| -PLACES[(i / 8).min(7 - i / 8)][(i % 8).min(7 - i % 8)]);
    for at in moves {
        let v = -reversi_search(&reversi_play(b, side, at), -side, depth - 1, -beta, -alpha, false);
        alpha = alpha.max(v);
        if alpha >= beta {
            break;
        }
    }
    alpha
}

fn reversi_after(g: &mut GamesState, at: usize) -> GameCommand {
    let t = &mut g.reversi;
    t.history.push((t.board, t.turn));
    t.turned = reversi_turns(&t.board, t.turn, at);
    t.board = reversi_play(&t.board, t.turn, at);
    t.last = Some(at);
    let mover = t.turn;
    let name = |side: i8, friend: bool| if friend { if side == YOU { "Black" } else { "White" } } else if side == YOU { "You" } else { "Modesty" };
    t.turn = -mover;
    if reversi_moves(&t.board, t.turn).is_empty() {
        if reversi_moves(&t.board, mover).is_empty() {
            t.over = true;
            let lead = reversi_count(&t.board, YOU);
            t.say = match lead.signum() {
                0 => "The same number of discs: a draw.".to_string(),
                s => format!("{} {} by {}.", name(s as i8, t.friend), if s == 1 && !t.friend { "win" } else { "wins" }, lead.abs()),
            };
            if lead > 0 && !t.friend {
                g.stats.reversi_won += 1;
                return GameCommand::StatsChanged;
            }
            return GameCommand::Redraw;
        }
        t.turn = mover;
        t.say = format!("{} cannot move, so {} again.", name(-mover, t.friend), if mover == YOU && !t.friend { "it is your turn".to_string() } else { format!("{} plays", name(mover, t.friend)) });
    } else {
        t.say = if t.friend { format!("{}'s turn.", name(t.turn, true)) } else if t.turn == YOU { format!("Modesty turned {}. Your turn.", t.turned.len()) } else { "Modesty is thinking…".to_string() };
    }
    if t.turn == OTHER && !t.friend { GameCommand::Reply } else { GameCommand::Redraw }
}

fn reversi_reply(g: &mut GamesState) -> GameCommand {
    let (board, level) = (g.reversi.board, g.reversi.level);
    let moves = reversi_moves(&board, OTHER);
    let empty = board.iter().filter(|&&p| p == 0).count() as i32;
    let (mut depth, spread) = [(0, 90), (2, 6), (4, 2)][level.min(2) as usize];
    if level == 2 && empty <= 9 {
        // Near the end every move can be thought through.
        depth = 12;
    }
    let mut rng = g.rng_state;
    let chosen = best(&moves, &mut rng, spread, |&at| -reversi_search(&reversi_play(&board, OTHER, at), YOU, depth, -100_000, 100_000, false));
    g.rng_state = rng;
    chosen.map_or(GameCommand::Redraw, |at| reversi_after(g, at))
}

fn reversi_tap(g: &mut GamesState, at: usize) -> GameCommand {
    let t = &mut g.reversi;
    if t.over || (t.turn == OTHER && !t.friend) || t.board[at] != 0 {
        return GameCommand::None;
    }
    if reversi_turns(&t.board, t.turn, at).is_empty() {
        t.say = "Nothing would turn there. The small rings show where you can play.".to_string();
        return GameCommand::Redraw;
    }
    reversi_after(g, at)
}

pub fn draw_reversi(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let count = |s: i8| g.reversi.board.iter().filter(|&&p| p == s).count();
    let sub = format!("Black {}  ·  White {}  ·  Won: {}", count(YOU), count(OTHER), g.stats.reversi_won);
    let top = g.draw_header(canvas, fonts, w, "REVERSI", &sub, Some(("New game", GameAction::Play(Act::New))));
    let t = g.reversi.clone();
    g.draw_keys(canvas, fonts, w, top + 26, &[(&level_key(t.level), false, Act::Level), (other_key(t.friend), false, Act::Mode), ("Take back", false, Act::Undo)]);
    draw_say(canvas, fonts, w, top + 160, &t.say);
    let (x, y, s) = draw_squares(canvas, w, top + 230, false);
    let open = if t.over || (t.turn == OTHER && !t.friend) { vec![] } else { reversi_moves(&t.board, t.turn) };
    for i in 0..64 {
        let at = Rect::new(x + (i % 8) as i32 * s, y + (i / 8) as i32 * s, s, s);
        let (cx, cy) = (at.x + s / 2, at.y + s / 2);
        if t.last == Some(i) {
            canvas.fill_rect(Rect::new(at.x + 6, at.y + 6, s - 12, s - 12), RULE_GRAY);
        }
        match t.board[i] {
            0 if open.contains(&i) => {
                canvas.fill_circle(cx, cy, 22, BLACK);
                canvas.fill_circle(cx, cy, 17, WHITE);
            }
            0 => {}
            p => {
                canvas.fill_circle(cx, cy, 86, BLACK);
                if p == OTHER {
                    canvas.fill_circle(cx, cy, 80, WHITE);
                }
                if t.turned.contains(&i) {
                    canvas.fill_circle(cx, cy, 10, if p == OTHER { BLACK } else { WHITE });
                }
            }
        }
        hit(g, at, Act::Cell(i));
    }
}

// ---- Dots and Boxes ------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Dots {
    /// Boxes along one side.
    pub n: usize,
    /// All lines: first the level ones, row by row, then the upright ones.
    pub lines: Vec<bool>,
    pub owner: Vec<i8>,
    pub turn: i8,
    pub level: u8,
    pub friend: bool,
    pub over: bool,
    last: Vec<usize>,
    history: Vec<(Vec<bool>, Vec<i8>, i8)>,
    say: String,
}

impl Dots {
    pub fn new(n: usize, level: u8, friend: bool) -> Self {
        Self { n, lines: vec![false; 2 * n * (n + 1)], owner: vec![0; n * n], turn: YOU, level, friend, over: false, last: vec![], history: vec![], say: "Draw a line between two dots. Close a box and go again.".to_string() }
    }
    /// Top, bottom, left and right line of a box.
    fn around(&self, b: usize) -> [usize; 4] {
        let (n, r, c) = (self.n, b / self.n, b % self.n);
        let upright = n * (n + 1);
        [r * n + c, (r + 1) * n + c, upright + r * (n + 1) + c, upright + r * (n + 1) + c + 1]
    }
    fn beside(&self, line: usize) -> Vec<usize> {
        (0..self.n * self.n).filter(|&b| self.around(b).contains(&line)).collect()
    }
    fn sides(&self, b: usize) -> usize {
        self.around(b).iter().filter(|&&l| self.lines[l]).count()
    }
    /// Draws a line and gives the boxes it closed to whoever drew it.
    pub fn draw(&mut self, line: usize) -> usize {
        self.lines[line] = true;
        let closed: Vec<usize> = self.beside(line).into_iter().filter(|&b| self.sides(b) == 4 && self.owner[b] == 0).collect();
        for &b in &closed {
            self.owner[b] = self.turn;
        }
        if closed.is_empty() {
            self.turn = -self.turn;
        }
        closed.len()
    }
    fn free(&self) -> Vec<usize> {
        (0..self.lines.len()).filter(|&l| !self.lines[l]).collect()
    }
    /// A line that closes a box right now.
    fn closing(&self) -> Option<usize> {
        (0..self.owner.len()).filter(|&b| self.sides(b) == 3).find_map(|b| self.around(b).into_iter().find(|&l| !self.lines[l]))
    }
    /// How many boxes can be taken in a row from here.
    fn harvest(&self) -> usize {
        let mut t = self.clone_board();
        let mut got = 0;
        while let Some(l) = t.closing() {
            got += t.draw(l);
        }
        got
    }
    fn clone_board(&self) -> Dots {
        Dots { history: vec![], say: String::new(), last: vec![], ..self.clone() }
    }
    fn safe(&self) -> Vec<usize> {
        self.free().into_iter().filter(|&l| self.beside(l).iter().all(|&b| self.sides(b) < 2)).collect()
    }
    /// What opening `line` would hand over.
    fn gift(&self, line: usize) -> usize {
        let mut t = self.clone_board();
        t.draw(line);
        t.harvest()
    }
}

/// The two last boxes of a chain can be left lying, so that the other side has to open the next one.
fn leave_two(t: &Dots) -> Option<usize> {
    if t.harvest() != 2 || !t.safe().is_empty() {
        return None;
    }
    let first = (0..t.owner.len()).find(|&b| t.sides(b) == 3)?;
    let between = t.around(first).into_iter().find(|&l| !t.lines[l])?;
    let second = t.beside(between).into_iter().find(|&b| b != first && t.sides(b) == 2)?;
    let far = t.around(second).into_iter().find(|&l| !t.lines[l] && l != between)?;
    // Only worth it when the rest is made of long chains.
    let mut rest = t.clone_board();
    while let Some(l) = rest.closing() {
        rest.draw(l);
    }
    let least = rest.free().into_iter().map(|l| rest.gift(l)).min()?;
    let left = rest.owner.iter().filter(|&&o| o == 0).count();
    (least >= 3 && left > 4).then_some(far)
}

fn dots_choose(t: &Dots, rng: &mut u64) -> Option<usize> {
    let pick = |lines: &[usize], rng: &mut u64| (!lines.is_empty()).then(|| lines[(xorshift64(rng) % lines.len() as u64) as usize]);
    if t.level == 2 {
        if let Some(line) = leave_two(t) {
            return Some(line);
        }
    }
    if let Some(line) = t.closing() {
        return Some(line);
    }
    // On the easy level Modesty does not always look.
    if t.level == 0 && xorshift64(rng) % 3 == 0 {
        return pick(&t.free(), rng);
    }
    pick(&t.safe(), rng).or_else(|| {
        let free = t.free();
        best(&free, rng, 0, |&l| -(t.gift(l) as i32))
    })
}

fn dots_after(g: &mut GamesState) -> GameCommand {
    let t = &mut g.dots;
    let count = |s: i8| t.owner.iter().filter(|&&o| o == s).count();
    let (you, she) = (count(YOU), count(OTHER));
    if t.free().is_empty() {
        t.over = true;
        let names = if t.friend { ["Black wins", "White wins"] } else { ["You win", "Modesty wins"] };
        t.say = match you.cmp(&she) {
            std::cmp::Ordering::Equal => format!("{you} each: a draw."),
            o => format!("{}, {} to {}.", names[usize::from(o.is_lt())], you.max(she), you.min(she)),
        };
        if you > she && !t.friend {
            g.stats.dots_won += 1;
            return GameCommand::StatsChanged;
        }
    }
    GameCommand::Redraw
}

fn dots_tap(g: &mut GamesState, line: usize) -> GameCommand {
    let t = &mut g.dots;
    if t.over || (t.turn == OTHER && !t.friend) || t.lines[line] {
        return GameCommand::None;
    }
    t.history.push((t.lines.clone(), t.owner.clone(), t.turn));
    let who = if t.friend { if t.turn == YOU { "Black" } else { "White" } } else { "You" };
    let got = t.draw(line);
    t.last = vec![line];
    t.say = match got {
        0 if t.friend => format!("{}'s turn.", if t.turn == YOU { "Black" } else { "White" }),
        0 => "Modesty is thinking…".to_string(),
        n => format!("{who} closed {}. Go again.", if n == 1 { "a box".to_string() } else { format!("{n} boxes") }),
    };
    let next = dots_after(g);
    if next == GameCommand::Redraw && g.dots.turn == OTHER && !g.dots.friend && !g.dots.over { GameCommand::Reply } else { next }
}

fn dots_reply(g: &mut GamesState) -> GameCommand {
    let mut rng = g.rng_state;
    let t = &mut g.dots;
    (t.last, t.turn) = (vec![], OTHER);
    let mut got = 0;
    while t.turn == OTHER {
        let Some(line) = dots_choose(t, &mut rng) else { break };
        got += t.draw(line);
        t.last.push(line);
    }
    t.say = match got {
        0 => "Your turn.".to_string(),
        1 => "Modesty closed a box. Your turn.".to_string(),
        n => format!("Modesty closed {n} boxes. Your turn."),
    };
    g.rng_state = rng;
    dots_after(g)
}

pub fn draw_dots(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let count = |s: i8| g.dots.owner.iter().filter(|&&o| o == s).count();
    let sub = format!("{} {}  ·  {} {}  ·  Won: {}", if g.dots.friend { "Black" } else { "You" }, count(YOU), if g.dots.friend { "White" } else { "Modesty" }, count(OTHER), g.stats.dots_won);
    let top = g.draw_header(canvas, fonts, w, "DOTS AND BOXES", &sub, Some(("New game", GameAction::Play(Act::New))));
    let t = g.dots.clone();
    g.draw_keys(canvas, fonts, w, top + 26, &[(&level_key(t.level), false, Act::Level), (other_key(t.friend), false, Act::Mode), (&format!("{} by {}", t.n, t.n), false, Act::Size), ("Take back", false, Act::Undo)]);
    draw_say(canvas, fonts, w, top + 160, &t.say);
    let n = t.n as i32;
    let s = 1560 / n;
    let (x, y) = ((w - n * s) / 2, top + 300);
    for (b, &owner) in t.owner.iter().enumerate().filter(|(_, o)| **o != 0) {
        let at = Rect::new(x + (b as i32 % n) * s + 18, y + (b as i32 / n) * s + 18, s - 36, s - 36);
        canvas.fill_rounded_rect(at, 16, if owner == YOU { DARK_GRAY } else { LIGHT_BG }, None);
        let name = if t.friend { ["B", "W"] } else { ["You", "M"] }[usize::from(owner == OTHER)];
        fonts.draw_centered(canvas, at.x + at.w / 2, at.y + at.h / 2, name, s as f32 * 0.26, true, if owner == YOU { WHITE } else { BLACK }, None);
    }
    let upright = (t.n * (t.n + 1)) as i32;
    for l in 0..t.lines.len() {
        let i = l as i32;
        let (r, c, level) = if i < upright { (i / n, i % n, true) } else { ((i - upright) / (n + 1), (i - upright) % (n + 1), false) };
        let (ax, ay) = (x + c * s, y + r * s);
        let (bx, by) = if level { (ax + s, ay) } else { (ax, ay + s) };
        if t.lines[l] {
            canvas.draw_thick_line(ax, ay, bx, by, if t.last.contains(&l) { 22 } else { 14 }, BLACK);
        } else {
            canvas.draw_thick_line(ax, ay, bx, by, 3, RULE_GRAY);
            let half = s * 3 / 10;
            hit(g, if level { Rect::new(ax + half / 2, ay - half, s - half, 2 * half) } else { Rect::new(ax - half, ay + half / 2, 2 * half, s - half) }, Act::Cell(l));
        }
    }
    for i in 0..(n + 1) * (n + 1) {
        canvas.fill_circle(x + (i % (n + 1)) * s, y + (i / (n + 1)) * s, 20, BLACK);
    }
}

// ---- Battleship ----------------------------------------------------------------------------------

pub const SHIPS: [usize; 5] = [5, 4, 3, 3, 2];
const SHIP_NAMES: [&str; 5] = ["carrier", "battleship", "cruiser", "submarine", "destroyer"];

/// One side's water: which ship lies where (0 is water) and where shots fell.
#[derive(Debug, Clone)]
pub struct Sea {
    pub ship: [u8; 100],
    pub shot: [bool; 100],
}

impl Sea {
    pub fn new(rng: &mut u64) -> Self {
        let mut sea = Self { ship: [0; 100], shot: [false; 100] };
        for id in 0..SHIPS.len() {
            while !sea.put(id, (xorshift64(rng) % 100) as usize, xorshift64(rng) % 2 == 0) {}
        }
        sea
    }
    fn cells(len: usize, at: usize, down: bool) -> Option<Vec<usize>> {
        let fits = if down { at / 10 + len <= 10 } else { at % 10 + len <= 10 };
        fits.then(|| (0..len).map(|k| at + k * if down { 10 } else { 1 }).collect())
    }
    /// Moves a ship there, if the water is free.
    pub fn put(&mut self, id: usize, at: usize, down: bool) -> bool {
        let mine = id as u8 + 1;
        let Some(cells) = Self::cells(SHIPS[id], at, down).filter(|cs| cs.iter().all(|&c| self.ship[c] == 0 || self.ship[c] == mine)) else { return false };
        self.ship.iter_mut().filter(|s| **s == mine).for_each(|s| *s = 0);
        cells.into_iter().for_each(|c| self.ship[c] = mine);
        true
    }
    fn place(&self, id: usize) -> (usize, bool) {
        let mut cells = (0..100).filter(|&c| self.ship[c] == id as u8 + 1);
        let first = cells.next().unwrap_or(0);
        (first, cells.next().is_some_and(|c| c == first + 10))
    }
    pub fn sunk(&self, id: usize) -> bool {
        (0..100).all(|c| self.ship[c] != id as u8 + 1 || self.shot[c])
    }
    pub fn lost(&self) -> bool {
        (0..SHIPS.len()).all(|id| self.sunk(id))
    }
}

#[derive(Debug, Clone)]
pub struct Battleship {
    pub mine: Sea,
    pub theirs: Sea,
    pub level: u8,
    pub begun: bool,
    pub over: bool,
    picked: Option<usize>,
    last: [Option<usize>; 2],
    shots: u32,
    say: String,
}

impl Battleship {
    pub fn new(level: u8, rng: &mut u64) -> Self {
        Self {
            mine: Sea::new(rng), theirs: Sea::new(rng), level, begun: false, over: false, picked: None, last: [None, None], shots: 0,
            say: "Tap the upper water to fire. Before that you can still move your ships.".to_string()
        }
    }
}

fn spot(at: usize) -> String {
    format!("{}{}", (b'A' + (at % 10) as u8) as char, at / 10 + 1)
}

/// Where Modesty fires, knowing only what a player across the table would know.
pub fn aim(sea: &Sea, level: u8, rng: &mut u64) -> usize {
    let sunk: Vec<bool> = (0..SHIPS.len()).map(|id| sea.sunk(id)).collect();
    // A hit on a ship that still swims.
    let burning = |c: usize| sea.shot[c] && sea.ship[c] != 0 && !sunk[sea.ship[c] as usize - 1];
    let closed = |c: usize| sea.shot[c] && !burning(c);
    let open: Vec<usize> = (0..100).filter(|&c| !sea.shot[c]).collect();
    if level == 0 && xorshift64(rng) % 5 < 2 {
        return open[(xorshift64(rng) % open.len() as u64) as usize];
    }
    let mut heat = [0u32; 100];
    for (id, &len) in SHIPS.iter().enumerate().filter(|(id, _)| !sunk[*id]) {
        let _ = id;
        for at in 0..100 {
            for down in [false, true] {
                let Some(cells) = Sea::cells(len, at, down).filter(|cs| !cs.iter().any(|&c| closed(c))) else { continue };
                let hits = cells.iter().filter(|&&c| burning(c)).count() as u32;
                let weight = if hits > 0 { 40 * hits * hits } else { 1 };
                cells.iter().filter(|&&c| !sea.shot[c]).for_each(|&c| heat[c] += weight);
            }
        }
    }
    if level < 2 && heat.iter().all(|&h| h < 40) {
        // Without a trace the shots go anywhere, on every second square.
        let checks: Vec<usize> = open.iter().copied().filter(|c| (c / 10 + c % 10) % 2 == 0).collect();
        let from = if checks.is_empty() { &open } else { &checks };
        return from[(xorshift64(rng) % from.len() as u64) as usize];
    }
    best(&open, rng, 3, |&c| heat[c] as i32 * 4).unwrap_or(open[0])
}

fn ships_fire(g: &mut GamesState, at: usize) -> GameCommand {
    let t = &mut g.ships;
    if t.over || t.theirs.shot[at] {
        return GameCommand::None;
    }
    (t.begun, t.picked, t.last[0]) = (true, None, Some(at));
    t.shots += 1;
    t.theirs.shot[at] = true;
    let ship = t.theirs.ship[at] as usize;
    t.say = match ship {
        0 => format!("{}: water.", spot(at)),
        s if t.theirs.sunk(s - 1) => format!("{}: you sank the {}!", spot(at), SHIP_NAMES[s - 1]),
        _ => format!("{}: a hit!", spot(at)),
    };
    if t.theirs.lost() {
        t.over = true;
        t.say = format!("The whole fleet is down after {} shots. You win!", t.shots);
        g.stats.ships_won += 1;
        return GameCommand::StatsChanged;
    }
    GameCommand::Reply
}

fn ships_reply(g: &mut GamesState) -> GameCommand {
    let mut rng = g.rng_state;
    let t = &mut g.ships;
    let at = aim(&t.mine, t.level, &mut rng);
    g.rng_state = rng;
    t.mine.shot[at] = true;
    t.last[1] = Some(at);
    let ship = t.mine.ship[at] as usize;
    let what = match ship {
        0 => "misses".to_string(),
        s if t.mine.sunk(s - 1) => format!("sinks your {}", SHIP_NAMES[s - 1]),
        s => format!("hits your {}", SHIP_NAMES[s - 1]),
    };
    t.say = format!("{} Modesty fires at {} and {what}.", t.say, spot(at));
    if t.mine.lost() {
        t.over = true;
        t.say = "Your last ship is down. Modesty wins this one.".to_string();
    }
    GameCommand::Redraw
}

/// Before the first shot: pick a ship, tap it again to turn it, or tap water to move it there.
fn ships_arrange(g: &mut GamesState, at: usize) -> GameCommand {
    let t = &mut g.ships;
    if t.begun {
        return GameCommand::None;
    }
    let here = t.mine.ship[at] as usize;
    match (here, t.picked) {
        (0, None) => return GameCommand::None,
        (0, Some(id)) => {
            let down = t.mine.place(id).1;
            // The ship may hang over the edge from here: then it lies as close as it can.
            let len = SHIPS[id] - 1;
            let to = if down { (at / 10).min(9 - len) * 10 + at % 10 } else { at / 10 * 10 + (at % 10).min(9 - len) };
            if !t.mine.put(id, to, down) {
                t.say = "There is no room for it there.".to_string();
            }
        }
        (h, Some(id)) if h == id + 1 => {
            let (first, down) = t.mine.place(id);
            let len = SHIPS[id] - 1;
            let to = if down { first / 10 * 10 + (first % 10).min(9 - len) } else { (first / 10).min(9 - len) * 10 + first % 10 };
            if !t.mine.put(id, to, !down) {
                t.say = "It cannot turn there. Move it first.".to_string();
            }
        }
        (h, _) => {
            t.picked = Some(h - 1);
            t.say = format!("Your {}: tap it again to turn it, or tap water to move it.", SHIP_NAMES[h - 1]);
        }
    }
    GameCommand::Redraw
}

pub fn draw_battleship(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let afloat = |s: &Sea| (0..SHIPS.len()).filter(|&id| !s.sunk(id)).count();
    let sub = format!("Your ships {}  ·  Modesty's ships {}  ·  Won: {}", afloat(&g.ships.mine), afloat(&g.ships.theirs), g.stats.ships_won);
    let top = g.draw_header(canvas, fonts, w, "BATTLESHIP", &sub, Some(("New game", GameAction::Play(Act::New))));
    let t = g.ships.clone();
    if t.begun {
        g.draw_keys(canvas, fonts, w, top + 22, &[(&level_key(t.level), false, Act::Level)]);
    } else {
        g.draw_keys(canvas, fonts, w, top + 22, &[(&level_key(t.level), false, Act::Level), ("Shuffle my ships", false, Act::Shuffle)]);
    }
    draw_say(canvas, fonts, w, top + 146, &t.say);
    // Modesty's water, large.
    let s = 114;
    let (x, y) = ((w - 10 * s) / 2 + 24, top + 236);
    draw_water(g, canvas, fonts, (x, y, s), &t.theirs, t.over, t.last[0], None, 0);
    // Yours below, with the ships still to find beside it.
    let small = 76;
    let (mx, my) = (150, y + 10 * s + 100);
    draw_water(g, canvas, fonts, (mx, my, small), &t.mine, true, t.last[1], t.picked, 100);
    fonts.draw_text(canvas, mx, my + 10 * small + 18, "Your water", 34.0, true, BLACK, None);
    let lx = mx + 10 * small + 110;
    fonts.draw_text(canvas, lx, my - 6, "Modesty's ships", 34.0, true, BLACK, None);
    for (id, &len) in SHIPS.iter().enumerate() {
        let ly = my + 62 + id as i32 * 122;
        let sunk = t.theirs.sunk(id);
        for k in 0..len as i32 {
            canvas.fill_rounded_rect(Rect::new(lx + k * 62, ly, 54, 54), 8, if sunk { BLACK } else { WHITE }, Some((4, BLACK)));
        }
        fonts.draw_text(canvas, lx, ly + 62, &format!("{}{}", SHIP_NAMES[id], if sunk { ", sunk" } else { "" }), 28.0, false, if sunk { BLACK } else { DARK_GRAY }, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_water(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, (x, y, s): (i32, i32, i32), sea: &Sea, seen: bool, last: Option<usize>, picked: Option<usize>, code: usize) {
    let size = if s > 100 { 34.0 } else { 26.0 };
    for k in 0..10 {
        fonts.draw_centered(canvas, x + k * s + s / 2, y - 26, &((b'A' + k as u8) as char).to_string(), size, true, DARK_GRAY, None);
        fonts.draw_centered(canvas, x - 34, y + k * s + s / 2, &(k + 1).to_string(), size, true, DARK_GRAY, None);
    }
    for c in 0..100 {
        let at = Rect::new(x + (c as i32 % 10) * s, y + (c as i32 / 10) * s, s, s);
        let (cx, cy) = (at.x + s / 2, at.y + s / 2);
        let ship = sea.ship[c] as usize;
        let sunk = ship > 0 && sea.sunk(ship - 1);
        let shown = ship > 0 && (seen || sunk);
        canvas.fill_rect(at, if sunk { BLACK } else if shown { MID_GRAY } else { WHITE });
        canvas.stroke_rect(at, 2, if sunk { WHITE } else { DARK_GRAY });
        if sea.shot[c] {
            if ship == 0 {
                canvas.fill_circle(cx, cy, s / 9, BLACK);
            } else {
                let d = s / 4;
                let ink = if sunk { WHITE } else { BLACK };
                canvas.draw_thick_line(cx - d, cy - d, cx + d, cy + d, s / 9, ink);
                canvas.draw_thick_line(cx + d, cy - d, cx - d, cy + d, s / 9, ink);
            }
        }
        if picked.is_some_and(|id| ship == id + 1) {
            canvas.stroke_rect(at, 8, BLACK);
        }
        if last == Some(c) {
            canvas.stroke_rect(at, 7, if sunk { MID_GRAY } else { BLACK });
        }
        hit(g, at, Act::Cell(code + c));
    }
    canvas.stroke_rect(Rect::new(x - 4, y - 4, 10 * s + 8, 10 * s + 8), 6, BLACK);
}

// ---- for all four --------------------------------------------------------------------------------

pub fn act(g: &mut GamesState, kind: super::GameKind, act: Act) -> GameCommand {
    use super::GameKind as K;
    match (kind, act) {
        (K::Checkers, Act::Cell(i)) => checkers_tap(g, i),
        (K::Checkers, Act::New) => fresh(|| g.checkers = Checkers::new(g.checkers.level, g.checkers.friend)),
        (K::Checkers, Act::Level) => fresh(|| g.checkers = Checkers::new((g.checkers.level + 1) % 3, false)),
        (K::Checkers, Act::Mode) => fresh(|| g.checkers = Checkers::new(g.checkers.level, !g.checkers.friend)),
        (K::Checkers, Act::Undo) => {
            let t = &mut g.checkers;
            // Back to the last time it was the same player's turn.
            while let Some((board, turn, quiet)) = t.history.pop() {
                (t.board, t.turn, t.quiet) = (board, turn, quiet);
                if t.friend || turn == YOU {
                    break;
                }
            }
            (t.over, t.picked, t.last, t.say) = (false, vec![], vec![], "Your turn again.".to_string());
            GameCommand::Redraw
        }
        (K::Reversi, Act::Cell(i)) => reversi_tap(g, i),
        (K::Reversi, Act::New) => fresh(|| g.reversi = Reversi::new(g.reversi.level, g.reversi.friend)),
        (K::Reversi, Act::Level) => fresh(|| g.reversi = Reversi::new((g.reversi.level + 1) % 3, false)),
        (K::Reversi, Act::Mode) => fresh(|| g.reversi = Reversi::new(g.reversi.level, !g.reversi.friend)),
        (K::Reversi, Act::Undo) => {
            let t = &mut g.reversi;
            while let Some((board, turn)) = t.history.pop() {
                (t.board, t.turn) = (board, turn);
                if t.friend || turn == YOU {
                    break;
                }
            }
            (t.over, t.last, t.turned, t.say) = (false, None, vec![], "Your turn again.".to_string());
            GameCommand::Redraw
        }
        (K::Dots, Act::Cell(l)) => dots_tap(g, l),
        (K::Dots, Act::New) => fresh(|| g.dots = Dots::new(g.dots.n, g.dots.level, g.dots.friend)),
        (K::Dots, Act::Level) => fresh(|| g.dots = Dots::new(g.dots.n, (g.dots.level + 1) % 3, false)),
        (K::Dots, Act::Mode) => fresh(|| g.dots = Dots::new(g.dots.n, g.dots.level, !g.dots.friend)),
        (K::Dots, Act::Size) => fresh(|| g.dots = Dots::new(if g.dots.n >= 7 { 4 } else { g.dots.n + 1 }, g.dots.level, g.dots.friend)),
        (K::Dots, Act::Undo) => {
            let t = &mut g.dots;
            if let Some((lines, owner, turn)) = t.history.pop() {
                (t.lines, t.owner, t.turn) = (lines, owner, turn);
            }
            (t.over, t.last, t.say) = (false, vec![], "Your turn again.".to_string());
            GameCommand::Redraw
        }
        (K::Battleship, Act::Cell(c)) if c < 100 => ships_fire(g, c),
        (K::Battleship, Act::Cell(c)) => ships_arrange(g, c - 100),
        (K::Battleship, Act::New) => fresh(|| g.ships = Battleship::new(g.ships.level, &mut g.rng_state)),
        (K::Battleship, Act::Level) => fresh(|| g.ships = Battleship::new((g.ships.level + 1) % 3, &mut g.rng_state)),
        (K::Battleship, Act::Shuffle) if !g.ships.begun => fresh(|| g.ships.mine = Sea::new(&mut g.rng_state)),
        _ => GameCommand::None,
    }
}

fn fresh(make: impl FnOnce()) -> GameCommand {
    make();
    GameCommand::RedrawFull
}

/// Modesty's move, after the player's own has been shown.
pub fn reply(g: &mut GamesState) -> GameCommand {
    match g.active {
        super::GameKind::Checkers => checkers_reply(g),
        super::GameKind::Reversi => reversi_reply(g),
        super::GameKind::Dots => dots_reply(g),
        super::GameKind::Battleship => ships_reply(g),
        _ => GameCommand::None,
    }
}
