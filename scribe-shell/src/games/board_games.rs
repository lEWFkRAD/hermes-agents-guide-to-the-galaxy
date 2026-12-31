use super::{xorshift64, GameAction, GameCommand, GameHit, GamesState};
use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, RULE_GRAY, WHITE};
use crate::font::Fonts;
use crate::input::PenTool;
use std::collections::VecDeque;

// ============================================================================
// 4. SUDOKU (9x9 Algorithmic Generator + Pencil Marks + Hint)
// ============================================================================

pub struct SudokuState {
    pub solution: [[u8; 9]; 9],
    pub board: [[u8; 9]; 9],
    pub given: [[bool; 9]; 9],
    pub notes: [[u16; 9]; 9],
    pub sel_r: usize,
    pub sel_c: usize,
    pub notes_mode: bool,
    pub difficulty: u8, // 0=Easy, 1=Med, 2=Hard
    pub solved: bool,
    pub status_msg: String,
}

impl SudokuState {
    pub fn new(difficulty: u8, rng: &mut u64) -> Self {
        let solution = generate_solved_sudoku(rng);
        let mut board = solution;
        let mut given = [[true; 9]; 9];
        let mut cells: Vec<usize> = (0..81).collect();
        for i in (1..81).rev() {
            let j = (xorshift64(rng) as usize) % (i + 1);
            cells.swap(i, j);
        }
        let mut blanks = match difficulty {
            0 => 40, // Easy (41 givens)
            2 => 54, // Hard (27 givens)
            _ => 48, // Medium (33 givens)
        };
        for &idx in &cells {
            if blanks == 0 {
                break;
            }
            let (r, c) = (idx / 9, idx % 9);
            board[r][c] = 0;
            // With a second way to fill the board, a hint could contradict a right answer.
            if sudoku_solutions(&board, 2) == 1 {
                given[r][c] = false;
                blanks -= 1;
            } else {
                board[r][c] = solution[r][c];
            }
        }
        let (mut sel_r, mut sel_c) = (0, 0);
        'pick: for r in 0..9 {
            for c in 0..9 {
                if !given[r][c] {
                    sel_r = r;
                    sel_c = c;
                    break 'pick;
                }
            }
        }
        Self {
            solution,
            board,
            given,
            notes: [[0u16; 9]; 9],
            sel_r,
            sel_c,
            notes_mode: false,
            difficulty,
            solved: false,
            status_msg: "Tap a cell, then tap 1-9 below. Toggle Notes for pencil marks.".to_string(),
        }
    }

    pub fn has_conflict(&self, r: usize, c: usize) -> bool {
        let v = self.board[r][c];
        if v == 0 {
            return false;
        }
        for i in 0..9 {
            if i != c && self.board[r][i] == v {
                return true;
            }
            if i != r && self.board[i][c] == v {
                return true;
            }
        }
        let br = (r / 3) * 3;
        let bc = (c / 3) * 3;
        for rr in br..br + 3 {
            for cc in bc..bc + 3 {
                if (rr != r || cc != c) && self.board[rr][cc] == v {
                    return true;
                }
            }
        }
        false
    }

    fn is_complete_valid(&self) -> bool {
        for r in 0..9 {
            for c in 0..9 {
                if self.board[r][c] == 0 || self.has_conflict(r, c) {
                    return false;
                }
            }
        }
        true
    }
}

/// How many ways there are to fill the board, counted up to `most`.
pub(super) fn sudoku_solutions(board: &[[u8; 9]; 9], most: usize) -> usize {
    fn fill(board: &mut [[u8; 9]; 9], used: &mut [[u16; 9]; 3], most: usize) -> usize {
        let mut best: Option<(usize, usize, u16)> = None;
        for r in 0..9 {
            for c in 0..9 {
                if board[r][c] != 0 {
                    continue;
                }
                let free = !(used[0][r] | used[1][c] | used[2][r / 3 * 3 + c / 3]) & 0x3FE;
                if free == 0 {
                    return 0;
                }
                if best.map_or(true, |(_, _, b)| free.count_ones() < b.count_ones()) {
                    best = Some((r, c, free));
                }
            }
        }
        let Some((r, c, free)) = best else { return 1 };
        let mut found = 0;
        for d in (1..=9u8).filter(|d| free & (1 << d) != 0) {
            let bit = 1u16 << d;
            board[r][c] = d;
            used[0][r] |= bit;
            used[1][c] |= bit;
            used[2][r / 3 * 3 + c / 3] |= bit;
            found += fill(board, used, most - found);
            board[r][c] = 0;
            used[0][r] &= !bit;
            used[1][c] &= !bit;
            used[2][r / 3 * 3 + c / 3] &= !bit;
            if found >= most {
                break;
            }
        }
        found
    }
    let mut used = [[0u16; 9]; 3];
    for r in 0..9 {
        for c in 0..9 {
            let bit = (1u16 << board[r][c]) & 0x3FE;
            used[0][r] |= bit;
            used[1][c] |= bit;
            used[2][r / 3 * 3 + c / 3] |= bit;
        }
    }
    fill(&mut board.clone(), &mut used, most)
}

fn generate_solved_sudoku(rng: &mut u64) -> [[u8; 9]; 9] {
    // Start from a valid base grid, then apply random valid band/stack/row/col/digit permutations!
    // Instant (<0.1ms on ARMv7) and mathematically guaranteed 100% valid Latin-box Sudoku!
    let mut digits = [1u8, 2, 3, 4, 5, 6, 7, 8, 9];
    for i in (1..9).rev() {
        let j = (xorshift64(rng) as usize) % (i + 1);
        digits.swap(i, j);
    }
    let mut band_order = [0usize, 1, 2];
    let mut stack_order = [0usize, 1, 2];
    for arr in [&mut band_order, &mut stack_order] {
        for i in (1..3).rev() {
            let j = (xorshift64(rng) as usize) % (i + 1);
            arr.swap(i, j);
        }
    }
    let mut row_map = [0usize; 9];
    let mut col_map = [0usize; 9];
    for b in 0..3 {
        let mut r3 = [0usize, 1, 2];
        let mut c3 = [0usize, 1, 2];
        for i in (1..3).rev() {
            let j = (xorshift64(rng) as usize) % (i + 1);
            r3.swap(i, j);
            let k = (xorshift64(rng) as usize) % (i + 1);
            c3.swap(i, k);
        }
        for i in 0..3 {
            row_map[b * 3 + i] = band_order[b] * 3 + r3[i];
            col_map[b * 3 + i] = stack_order[b] * 3 + c3[i];
        }
    }
    let transpose = (xorshift64(rng) & 1) == 1;
    let mut grid = [[0u8; 9]; 9];
    for r in 0..9 {
        for c in 0..9 {
            let rr = row_map[r];
            let cc = col_map[c];
            let base = (rr * 3 + rr / 3 + cc) % 9;
            if transpose {
                grid[c][r] = digits[base];
            } else {
                grid[r][c] = digits[base];
            }
        }
    }
    grid
}

pub fn sudoku_select(g: &mut GamesState, r: usize, c: usize) -> GameCommand {
    if r < 9 && c < 9 {
        g.sudoku.sel_r = r;
        g.sudoku.sel_c = c;
        return GameCommand::Redraw;
    }
    GameCommand::None
}

pub fn sudoku_digit(g: &mut GamesState, d: u8) -> GameCommand {
    let (r, c) = (g.sudoku.sel_r, g.sudoku.sel_c);
    if g.sudoku.solved || !(1..=9).contains(&d) {
        return GameCommand::None;
    }
    if g.sudoku.given[r][c] {
        g.sudoku.status_msg = "This number is part of the puzzle. Pick an empty square.".to_string();
        return GameCommand::Redraw;
    }
    if g.sudoku.notes_mode {
        if g.sudoku.board[r][c] != 0 {
            g.sudoku.status_msg = "Clear the square first to write notes in it.".to_string();
            return GameCommand::Redraw;
        }
        g.sudoku.notes[r][c] ^= 1u16 << d;
        return GameCommand::Redraw;
    }
    if sudoku_put(g, r, c, d) {
        return GameCommand::StatsChanged;
    }
    if g.sudoku.has_conflict(r, c) {
        g.sudoku.status_msg = format!("Conflict on {} — check row, column, or 3x3 box.", d);
    } else {
        let left = g.sudoku.board.iter().flatten().filter(|&&v| v == 0).count();
        g.sudoku.status_msg = format!("{left} empty squares remaining");
    }
    GameCommand::Redraw
}

/// Writes a number, takes it out of the notes it rules out, and says whether that solved the board.
fn sudoku_put(g: &mut GamesState, r: usize, c: usize, d: u8) -> bool {
    g.sudoku.board[r][c] = d;
    g.sudoku.notes[r][c] = 0;
    for rr in 0..9 {
        for cc in 0..9 {
            if rr == r || cc == c || (rr / 3 == r / 3 && cc / 3 == c / 3) {
                g.sudoku.notes[rr][cc] &= !(1u16 << d);
            }
        }
    }
    if g.sudoku.is_complete_valid() {
        g.sudoku.solved = true;
        g.stats.sudoku_won += 1;
        g.sudoku.status_msg = "Sudoku Solved!! Tap Easy/Med/Hard for a fresh board.".to_string();
    }
    g.sudoku.solved
}

pub fn sudoku_erase(g: &mut GamesState) -> GameCommand {
    let (r, c) = (g.sudoku.sel_r, g.sudoku.sel_c);
    if g.sudoku.solved || g.sudoku.given[r][c] {
        return GameCommand::None;
    }
    g.sudoku.board[r][c] = 0;
    g.sudoku.notes[r][c] = 0;
    GameCommand::Redraw
}

pub fn sudoku_toggle_notes(g: &mut GamesState) -> GameCommand {
    g.sudoku.notes_mode = !g.sudoku.notes_mode;
    g.sudoku.status_msg = if g.sudoku.notes_mode {
        "Pencil Notes ON — tap 1-9 to toggle candidates".to_string()
    } else {
        "Normal Fill Mode — tap 1-9 to place digit".to_string()
    };
    GameCommand::Redraw
}

pub fn sudoku_hint(g: &mut GamesState) -> GameCommand {
    if g.sudoku.solved {
        return GameCommand::None;
    }
    // The chosen square, or else the first one that is still empty or wrong.
    let open = |r: usize, c: usize| g.sudoku.board[r][c] != g.sudoku.solution[r][c];
    let chosen = (g.sudoku.sel_r, g.sudoku.sel_c);
    let next = std::iter::once(chosen).chain((0..81).map(|i| (i / 9, i % 9))).find(|&(r, c)| open(r, c));
    let Some((r, c)) = next else { return GameCommand::None };
    let d = g.sudoku.solution[r][c];
    let what = if g.sudoku.board[r][c] == 0 { "placed" } else { "corrected to" };
    (g.sudoku.sel_r, g.sudoku.sel_c) = (r, c);
    g.sudoku.status_msg = format!("Hint {what} {d} at R{}C{}", r + 1, c + 1);
    if sudoku_put(g, r, c, d) {
        return GameCommand::StatsChanged;
    }
    GameCommand::Redraw
}

pub fn sudoku_new(g: &mut GamesState, diff: u8) -> GameCommand {
    g.sudoku = SudokuState::new(diff, &mut g.rng_state);
    GameCommand::RedrawFull
}

pub fn draw_sudoku(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let diff_name = match g.sudoku.difficulty {
        0 => "Easy",
        2 => "Hard",
        _ => "Medium",
    };
    let sub = format!("{diff_name}  ·  Solved: {} total", g.stats.sudoku_won);
    let cur_diff = g.sudoku.difficulty;
    let top = g.draw_header(canvas, fonts, w, "SUDOKU", &sub, Some(("New Board", GameAction::SudokuNew(cur_diff))));

    // Difficulty & Mode strip
    let by = top + 20;
    let pad = 60;
    g.draw_btn(canvas, fonts, Rect::new(pad, by, 170, 68), "Easy", cur_diff == 0, GameAction::SudokuNew(0));
    g.draw_btn(canvas, fonts, Rect::new(pad + 188, by, 190, 68), "Medium", cur_diff == 1, GameAction::SudokuNew(1));
    g.draw_btn(canvas, fonts, Rect::new(pad + 396, by, 170, 68), "Hard", cur_diff == 2, GameAction::SudokuNew(2));

    let notes_lbl = if g.sudoku.notes_mode { "Notes: ON" } else { "Notes: OFF" };
    g.draw_btn(canvas, fonts, Rect::new(w - pad - 440, by, 230, 68), notes_lbl, g.sudoku.notes_mode, GameAction::SudokuToggleNotes);
    g.draw_btn(canvas, fonts, Rect::new(w - pad - 190, by, 190, 68), "Hint", false, GameAction::SudokuHint);

    // 9x9 Grid (1440 x 1440 -> 160px per square!)
    let cell = 158;
    let grid_sz = cell * 9;
    let gx = (w - grid_sz) / 2;
    let gy = by + 94;
    let sel_val = g.sudoku.board[g.sudoku.sel_r][g.sudoku.sel_c];

    for r in 0..9 {
        for c in 0..9 {
            let rx = gx + c as i32 * cell;
            let ry = gy + r as i32 * cell;
            let rect = Rect::new(rx, ry, cell, cell);

            let is_sel = r == g.sudoku.sel_r && c == g.sudoku.sel_c;
            let same_peer = r == g.sudoku.sel_r
                || c == g.sudoku.sel_c
                || (r / 3 == g.sudoku.sel_r / 3 && c / 3 == g.sudoku.sel_c / 3);
            let same_num = sel_val > 0 && g.sudoku.board[r][c] == sel_val;
            let conflict = g.sudoku.has_conflict(r, c);

            let bg = if is_sel {
                BLACK
            } else if same_num {
                RULE_GRAY
            } else if same_peer {
                LIGHT_BG
            } else {
                WHITE
            };
            canvas.fill_rect(rect, bg);
            canvas.stroke_rect(rect, 2, MID_GRAY);

            let fg = if is_sel { WHITE } else { BLACK };
            let v = g.sudoku.board[r][c];
            if v > 0 {
                let bold = g.sudoku.given[r][c] || is_sel;
                fonts.draw_centered(canvas, rx + cell / 2, ry + cell / 2, &v.to_string(), 76.0, bold, fg, Some(cell));
                if !g.sudoku.given[r][c] && !is_sel {
                    // Subtle dot at bottom to show player-entered vs fixed given
                    canvas.fill_circle(rx + cell / 2, ry + cell - 16, 4, DARK_GRAY);
                }
                if conflict {
                    fonts.draw_text(canvas, rx + cell - 30, ry + 8, "!", 30.0, true, fg, Some(28));
                }
            } else {
                let mask = g.sudoku.notes[r][c];
                if mask != 0 {
                    for d in 1..=9u8 {
                        if (mask & (1u16 << d)) != 0 {
                            let mr = ((d - 1) / 3) as i32;
                            let mc = ((d - 1) % 3) as i32;
                            let nx = rx + 26 + mc * 52;
                            let ny = ry + 26 + mr * 52;
                            fonts.draw_centered(canvas, nx, ny, &d.to_string(), 24.0, false, if is_sel { WHITE } else { DARK_GRAY }, Some(44));
                        }
                    }
                }
            }
            g.hits.push(GameHit {
                rect,
                action: GameAction::SudokuCell(r, c),
            });
        }
    }

    // Thick 3x3 box dividers
    for i in 0..=3 {
        let off = i * cell * 3;
        canvas.fill_rect(Rect::new(gx + off - 3, gy, 7, grid_sz), BLACK);
        canvas.fill_rect(Rect::new(gx, gy + off - 3, grid_sz, 7), BLACK);
    }

    // Status line
    let sy = gy + grid_sz + 24;
    fonts.draw_centered(canvas, w / 2, sy + 24, &g.sudoku.status_msg, 28.0, true, BLACK, Some(w - 120));

    // Tactile 1-9 + Erase numpad dock
    let ny = sy + 68;
    let gap = 16;
    let nw = (w - pad * 2 - gap * 9) / 10;
    let nh = 164;
    for d in 1..=9u8 {
        let nx = pad + (d as i32 - 1) * (nw + gap);
        let nr = Rect::new(nx, ny, nw, nh);
        let count_done = g.sudoku.board.iter().flatten().filter(|&&v| v == d).count() >= 9;
        let bg = if count_done { LIGHT_BG } else { WHITE };
        let fg = if count_done { MID_GRAY } else { BLACK };
        canvas.fill_rounded_rect(nr, 18, bg, Some((3, if count_done { RULE_GRAY } else { BLACK })));
        fonts.draw_centered(canvas, nx + nw / 2, ny + nh / 2, &d.to_string(), 56.0, true, fg, Some(nw));
        g.hits.push(GameHit {
            rect: nr,
            action: GameAction::SudokuDigit(d),
        });
    }
    let ex = pad + 9 * (nw + gap);
    g.draw_btn(canvas, fonts, Rect::new(ex, ny, nw, nh), "CLR", true, GameAction::SudokuErase);
}

// ============================================================================
// 5. CHESS (Full Legal Engine + Castling + En Passant + Alpha-Beta AI / 2P)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChessColor {
    White,
    Black,
}

impl ChessColor {
    fn opp(self) -> Self {
        match self {
            ChessColor::White => ChessColor::Black,
            ChessColor::Black => ChessColor::White,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PieceKind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub color: ChessColor,
    pub kind: PieceKind,
}

impl Piece {
    fn glyph(self) -> &'static str {
        match (self.color, self.kind) {
            (ChessColor::White, PieceKind::King) => "♔",
            (ChessColor::White, PieceKind::Queen) => "♕",
            (ChessColor::White, PieceKind::Rook) => "♖",
            (ChessColor::White, PieceKind::Bishop) => "♗",
            (ChessColor::White, PieceKind::Knight) => "♘",
            (ChessColor::White, PieceKind::Pawn) => "♙",
            (ChessColor::Black, PieceKind::King) => "♚",
            (ChessColor::Black, PieceKind::Queen) => "♛",
            (ChessColor::Black, PieceKind::Rook) => "♜",
            (ChessColor::Black, PieceKind::Bishop) => "♝",
            (ChessColor::Black, PieceKind::Knight) => "♞",
            (ChessColor::Black, PieceKind::Pawn) => "♟",
        }
    }

    fn value(self) -> i32 {
        match self.kind {
            PieceKind::Pawn => 100,
            PieceKind::Knight => 320,
            PieceKind::Bishop => 330,
            PieceKind::Rook => 500,
            PieceKind::Queen => 900,
            PieceKind::King => 20000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChessMove {
    pub fr: usize,
    pub fc: usize,
    pub tr: usize,
    pub tc: usize,
    pub promo: Option<PieceKind>,
    pub castle: bool,
    pub en_passant: bool,
}

#[derive(Debug, Clone)]
pub struct ChessPos {
    pub board: [[Option<Piece>; 8]; 8],
    pub turn: ChessColor,
    pub castle_wk: bool,
    pub castle_wq: bool,
    pub castle_bk: bool,
    pub castle_bq: bool,
    pub ep_target: Option<(usize, usize)>,
}

impl ChessPos {
    pub fn initial() -> Self {
        let mut board = [[None; 8]; 8];
        let back = [
            PieceKind::Rook,
            PieceKind::Knight,
            PieceKind::Bishop,
            PieceKind::Queen,
            PieceKind::King,
            PieceKind::Bishop,
            PieceKind::Knight,
            PieceKind::Rook,
        ];
        for c in 0..8 {
            board[0][c] = Some(Piece { color: ChessColor::Black, kind: back[c] });
            board[1][c] = Some(Piece { color: ChessColor::Black, kind: PieceKind::Pawn });
            board[6][c] = Some(Piece { color: ChessColor::White, kind: PieceKind::Pawn });
            board[7][c] = Some(Piece { color: ChessColor::White, kind: back[c] });
        }
        Self {
            board,
            turn: ChessColor::White,
            castle_wk: true,
            castle_wq: true,
            castle_bk: true,
            castle_bq: true,
            ep_target: None,
        }
    }

    fn king_square(&self, color: ChessColor) -> Option<(usize, usize)> {
        for r in 0..8 {
            for c in 0..8 {
                if let Some(p) = self.board[r][c] {
                    if p.color == color && p.kind == PieceKind::King {
                        return Some((r, c));
                    }
                }
            }
        }
        None
    }

    fn is_attacked_by(&self, r: usize, c: usize, attacker: ChessColor) -> bool {
        let ri = r as i32;
        let ci = c as i32;

        // Pawn attacks
        let p_row = if attacker == ChessColor::White { ri + 1 } else { ri - 1 };
        if (0..8).contains(&p_row) {
            for dc in [-1, 1] {
                let pc = ci + dc;
                if (0..8).contains(&pc) {
                    if let Some(p) = self.board[p_row as usize][pc as usize] {
                        if p.color == attacker && p.kind == PieceKind::Pawn {
                            return true;
                        }
                    }
                }
            }
        }
        // Knight attacks
        for (dr, dc) in [(-2, -1), (-2, 1), (-1, -2), (-1, 2), (1, -2), (1, 2), (2, -1), (2, 1)] {
            let nr = ri + dr;
            let nc = ci + dc;
            if (0..8).contains(&nr) && (0..8).contains(&nc) {
                if let Some(p) = self.board[nr as usize][nc as usize] {
                    if p.color == attacker && p.kind == PieceKind::Knight {
                        return true;
                    }
                }
            }
        }
        // King attacks
        for dr in -1..=1 {
            for dc in -1..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nr = ri + dr;
                let nc = ci + dc;
                if (0..8).contains(&nr) && (0..8).contains(&nc) {
                    if let Some(p) = self.board[nr as usize][nc as usize] {
                        if p.color == attacker && p.kind == PieceKind::King {
                            return true;
                        }
                    }
                }
            }
        }
        // Rook/Queen orth sliders
        for (dr, dc) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let mut nr = ri + dr;
            let mut nc = ci + dc;
            while (0..8).contains(&nr) && (0..8).contains(&nc) {
                if let Some(p) = self.board[nr as usize][nc as usize] {
                    if p.color == attacker && matches!(p.kind, PieceKind::Rook | PieceKind::Queen) {
                        return true;
                    }
                    break;
                }
                nr += dr;
                nc += dc;
            }
        }
        // Bishop/Queen diag sliders
        for (dr, dc) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let mut nr = ri + dr;
            let mut nc = ci + dc;
            while (0..8).contains(&nr) && (0..8).contains(&nc) {
                if let Some(p) = self.board[nr as usize][nc as usize] {
                    if p.color == attacker && matches!(p.kind, PieceKind::Bishop | PieceKind::Queen) {
                        return true;
                    }
                    break;
                }
                nr += dr;
                nc += dc;
            }
        }
        false
    }

    pub fn in_check(&self, color: ChessColor) -> bool {
        if let Some((kr, kc)) = self.king_square(color) {
            self.is_attacked_by(kr, kc, color.opp())
        } else {
            false
        }
    }

    pub fn apply(&self, mv: ChessMove) -> Self {
        let mut next = self.clone();
        let Some(mut piece) = next.board[mv.fr][mv.fc].take() else {
            return next;
        };
        if mv.en_passant {
            next.board[mv.fr][mv.tc] = None;
        }
        if let Some(promo) = mv.promo {
            piece.kind = promo;
        }
        next.board[mv.tr][mv.tc] = Some(piece);

        if mv.castle {
            if mv.tc == 6 {
                let rook = next.board[mv.tr][7].take();
                next.board[mv.tr][5] = rook;
            } else if mv.tc == 2 {
                let rook = next.board[mv.tr][0].take();
                next.board[mv.tr][3] = rook;
            }
        }

        // Update castling rights
        if piece.kind == PieceKind::King {
            if piece.color == ChessColor::White {
                next.castle_wk = false;
                next.castle_wq = false;
            } else {
                next.castle_bk = false;
                next.castle_bq = false;
            }
        }
        if (mv.fr == 7 && mv.fc == 7) || (mv.tr == 7 && mv.tc == 7) {
            next.castle_wk = false;
        }
        if (mv.fr == 7 && mv.fc == 0) || (mv.tr == 7 && mv.tc == 0) {
            next.castle_wq = false;
        }
        if (mv.fr == 0 && mv.fc == 7) || (mv.tr == 0 && mv.tc == 7) {
            next.castle_bk = false;
        }
        if (mv.fr == 0 && mv.fc == 0) || (mv.tr == 0 && mv.tc == 0) {
            next.castle_bq = false;
        }

        next.ep_target = if piece.kind == PieceKind::Pawn && mv.fr.abs_diff(mv.tr) == 2 {
            Some(((mv.fr + mv.tr) / 2, mv.fc))
        } else {
            None
        };
        next.turn = self.turn.opp();
        next
    }

    pub fn legal_moves(&self) -> Vec<ChessMove> {
        let mut pseudo = Vec::with_capacity(48);
        let me = self.turn;
        let opp = me.opp();

        for r in 0..8 {
            for c in 0..8 {
                let Some(p) = self.board[r][c] else {
                    continue;
                };
                if p.color != me {
                    continue;
                }
                let ri = r as i32;
                let ci = c as i32;
                match p.kind {
                    PieceKind::Pawn => {
                        let dir: i32 = if me == ChessColor::White { -1 } else { 1 };
                        let start_r = if me == ChessColor::White { 6 } else { 1 };
                        let promo_r = if me == ChessColor::White { 0 } else { 7 };
                        let nr = ri + dir;
                        if (0..8).contains(&nr) {
                            let nru = nr as usize;
                            if self.board[nru][c].is_none() {
                                let promo = if nru == promo_r { Some(PieceKind::Queen) } else { None };
                                pseudo.push(ChessMove { fr: r, fc: c, tr: nru, tc: c, promo, castle: false, en_passant: false });
                                if r == start_r {
                                    let nr2 = (ri + dir * 2) as usize;
                                    if self.board[nr2][c].is_none() {
                                        pseudo.push(ChessMove { fr: r, fc: c, tr: nr2, tc: c, promo: None, castle: false, en_passant: false });
                                    }
                                }
                            }
                            for dc in [-1, 1] {
                                let nc = ci + dc;
                                if (0..8).contains(&nc) {
                                    let ncu = nc as usize;
                                    if let Some(tp) = self.board[nru][ncu] {
                                        if tp.color == opp {
                                            let promo = if nru == promo_r { Some(PieceKind::Queen) } else { None };
                                            pseudo.push(ChessMove { fr: r, fc: c, tr: nru, tc: ncu, promo, castle: false, en_passant: false });
                                        }
                                    } else if self.ep_target == Some((nru, ncu)) {
                                        pseudo.push(ChessMove { fr: r, fc: c, tr: nru, tc: ncu, promo: None, castle: false, en_passant: true });
                                    }
                                }
                            }
                        }
                    }
                    PieceKind::Knight => {
                        for (dr, dc) in [(-2, -1), (-2, 1), (-1, -2), (-1, 2), (1, -2), (1, 2), (2, -1), (2, 1)] {
                            let nr = ri + dr;
                            let nc = ci + dc;
                            if (0..8).contains(&nr) && (0..8).contains(&nc) {
                                let nru = nr as usize;
                                let ncu = nc as usize;
                                if self.board[nru][ncu].map(|t| t.color != me).unwrap_or(true) {
                                    pseudo.push(ChessMove { fr: r, fc: c, tr: nru, tc: ncu, promo: None, castle: false, en_passant: false });
                                }
                            }
                        }
                    }
                    PieceKind::Bishop | PieceKind::Rook | PieceKind::Queen => {
                        let dirs: &[(i32, i32)] = match p.kind {
                            PieceKind::Bishop => &[(-1, -1), (-1, 1), (1, -1), (1, 1)],
                            PieceKind::Rook => &[(-1, 0), (1, 0), (0, -1), (0, 1)],
                            _ => &[(-1, -1), (-1, 1), (1, -1), (1, 1), (-1, 0), (1, 0), (0, -1), (0, 1)],
                        };
                        for &(dr, dc) in dirs {
                            let mut nr = ri + dr;
                            let mut nc = ci + dc;
                            while (0..8).contains(&nr) && (0..8).contains(&nc) {
                                let nru = nr as usize;
                                let ncu = nc as usize;
                                match self.board[nru][ncu] {
                                    None => {
                                        pseudo.push(ChessMove { fr: r, fc: c, tr: nru, tc: ncu, promo: None, castle: false, en_passant: false });
                                    }
                                    Some(tp) => {
                                        if tp.color == opp {
                                            pseudo.push(ChessMove { fr: r, fc: c, tr: nru, tc: ncu, promo: None, castle: false, en_passant: false });
                                        }
                                        break;
                                    }
                                }
                                nr += dr;
                                nc += dc;
                            }
                        }
                    }
                    PieceKind::King => {
                        for dr in -1..=1 {
                            for dc in -1..=1 {
                                if dr == 0 && dc == 0 {
                                    continue;
                                }
                                let nr = ri + dr;
                                let nc = ci + dc;
                                if (0..8).contains(&nr) && (0..8).contains(&nc) {
                                    let nru = nr as usize;
                                    let ncu = nc as usize;
                                    if self.board[nru][ncu].map(|t| t.color != me).unwrap_or(true) {
                                        pseudo.push(ChessMove { fr: r, fc: c, tr: nru, tc: ncu, promo: None, castle: false, en_passant: false });
                                    }
                                }
                            }
                        }
                        // Castling
                        if !self.is_attacked_by(r, c, opp) {
                            let (can_k, can_q, hr) = if me == ChessColor::White {
                                (self.castle_wk, self.castle_wq, 7)
                            } else {
                                (self.castle_bk, self.castle_bq, 0)
                            };
                            if r == hr && c == 4 {
                                if can_k
                                    && self.board[hr][5].is_none()
                                    && self.board[hr][6].is_none()
                                    && !self.is_attacked_by(hr, 5, opp)
                                    && !self.is_attacked_by(hr, 6, opp)
                                {
                                    pseudo.push(ChessMove { fr: hr, fc: 4, tr: hr, tc: 6, promo: None, castle: true, en_passant: false });
                                }
                                if can_q
                                    && self.board[hr][1].is_none()
                                    && self.board[hr][2].is_none()
                                    && self.board[hr][3].is_none()
                                    && !self.is_attacked_by(hr, 3, opp)
                                    && !self.is_attacked_by(hr, 2, opp)
                                {
                                    pseudo.push(ChessMove { fr: hr, fc: 4, tr: hr, tc: 2, promo: None, castle: true, en_passant: false });
                                }
                            }
                        }
                    }
                }
            }
        }

        pseudo
            .into_iter()
            .filter(|&mv| {
                let nxt = self.apply(mv);
                !nxt.in_check(me)
            })
            .collect()
    }

    fn eval(&self) -> i32 {
        // Positive favors White, negative favors Black
        let mut score = 0i32;
        for r in 0..8 {
            for c in 0..8 {
                let Some(p) = self.board[r][c] else {
                    continue;
                };
                let center_bonus = match (r, c) {
                    (3..=4, 3..=4) => 22,
                    (2..=5, 2..=5) => 10,
                    _ => 0,
                };
                let adv = match p.kind {
                    PieceKind::Pawn => {
                        if p.color == ChessColor::White {
                            (6 - r as i32) * 8
                        } else {
                            (r as i32 - 1) * 8
                        }
                    }
                    PieceKind::Knight | PieceKind::Bishop => center_bonus,
                    _ => center_bonus / 2,
                };
                let val = p.value() + adv;
                if p.color == ChessColor::White {
                    score += val;
                } else {
                    score -= val;
                }
            }
        }
        score
    }
}

/// Captures first: the search can then skip most of the rest.
fn captures_first(pos: &ChessPos, moves: &mut [ChessMove]) {
    moves.sort_by_key(|m| pos.board[m.tr][m.tc].map(|p| -p.value()).unwrap_or(0));
}

fn minimax(pos: &ChessPos, depth: u8, mut alpha: i32, mut beta: i32) -> i32 {
    // Listing all moves is the slow part. At the end of a line it is needed only where the game may be over.
    if depth == 0 && !pos.in_check(pos.turn) {
        let men = pos.board.iter().flatten().flatten().filter(|p| p.color == pos.turn).count();
        if men > 4 {
            return pos.eval();
        }
    }
    let mut moves = pos.legal_moves();
    if moves.is_empty() {
        if pos.in_check(pos.turn) {
            return if pos.turn == ChessColor::White { -99000 - depth as i32 } else { 99000 + depth as i32 };
        }
        return 0;
    }
    if depth == 0 {
        return pos.eval();
    }
    captures_first(pos, &mut moves);
    if pos.turn == ChessColor::White {
        let mut best = i32::MIN + 1;
        for mv in moves {
            let val = minimax(&pos.apply(mv), depth - 1, alpha, beta);
            if val > best {
                best = val;
            }
            if best > alpha {
                alpha = best;
            }
            if beta <= alpha {
                break;
            }
        }
        best
    } else {
        let mut best = i32::MAX - 1;
        for mv in moves {
            let val = minimax(&pos.apply(mv), depth - 1, alpha, beta);
            if val < best {
                best = val;
            }
            if best < beta {
                beta = best;
            }
            if beta <= alpha {
                break;
            }
        }
        best
    }
}

fn choose_ai_move(pos: &ChessPos, depth: u8, rng: &mut u64) -> Option<ChessMove> {
    let mut moves = pos.legal_moves();
    if moves.is_empty() {
        return None;
    }
    captures_first(pos, &mut moves);
    let mut best_move = moves[0];
    let maximizing = pos.turn == ChessColor::White;
    let mut best_score = if maximizing { i32::MIN + 1 } else { i32::MAX - 1 };

    for mv in moves {
        let jitter = ((xorshift64(rng) % 7) as i32) - 3;
        // A move that is worse than the best so far by more than the jitter need not be known exactly.
        let (alpha, beta) = if maximizing { (best_score.max(i32::MIN + 100) - 7, i32::MAX - 100) } else { (i32::MIN + 100, best_score.min(i32::MAX - 100) + 7) };
        let sc = minimax(&pos.apply(mv), depth.saturating_sub(1), alpha, beta) + jitter;
        if (maximizing && sc > best_score) || (!maximizing && sc < best_score) {
            best_score = sc;
            best_move = mv;
        }
    }
    Some(best_move)
}

fn format_move_alg(pos: &ChessPos, mv: ChessMove) -> String {
    if mv.castle {
        return if mv.tc == 6 { "O-O".to_string() } else { "O-O-O".to_string() };
    }
    let files = b"abcdefgh";
    let p_ch = match pos.board[mv.fr][mv.fc].map(|p| p.kind) {
        Some(PieceKind::King) => "K",
        Some(PieceKind::Queen) => "Q",
        Some(PieceKind::Rook) => "R",
        Some(PieceKind::Bishop) => "B",
        Some(PieceKind::Knight) => "N",
        _ => "",
    };
    let cap = if pos.board[mv.tr][mv.tc].is_some() || mv.en_passant { "x" } else { "" };
    format!(
        "{}{}{}{}",
        p_ch,
        cap,
        files[mv.tc] as char,
        8 - mv.tr
    )
}

pub struct ChessState {
    pub pos: ChessPos,
    /// Before each of the player's moves: board, last move, message, length of the move list.
    pub history: Vec<(ChessPos, Option<ChessMove>, String, usize)>,
    pub selected: Option<(usize, usize)>,
    pub last_move: Option<ChessMove>,
    pub ai_mode: u8, // 0=2P, 1=AI Easy(d1), 2=AI Club(d2), 3=AI Strong(d3)
    pub flipped: bool,
    pub finished: bool,
    pub counted: bool,
    pub status_msg: String,
    pub move_log: Vec<String>,
}

impl ChessState {
    pub fn new() -> Self {
        Self {
            pos: ChessPos::initial(),
            history: Vec::new(),
            selected: None,
            last_move: None,
            ai_mode: 2,
            flipped: false,
            finished: false,
            counted: false,
            status_msg: "White to move — tap a piece to see legal moves".to_string(),
            move_log: Vec::new(),
        }
    }

    fn mode_label(&self) -> &'static str {
        match self.ai_mode {
            0 => "Mode: 2-Player",
            1 => "Mode: vs AI (Casual)",
            3 => "Mode: vs AI (Strong)",
            _ => "Mode: vs AI (Club)",
        }
    }
}

pub fn chess_tap(g: &mut GamesState, r: usize, c: usize) -> GameCommand {
    if g.chess.finished || r >= 8 || c >= 8 {
        return GameCommand::None;
    }
    if g.chess.ai_mode > 0 && g.chess.pos.turn == ChessColor::Black {
        // Switched over from two players in the middle of a game.
        g.chess.selected = None;
        g.chess.status_msg = "Thinking…".to_string();
        return GameCommand::ChessReply;
    }
    let legal = g.chess.pos.legal_moves();

    // If a square is already selected, try making a move to (r, c)
    if let Some((sr, sc)) = g.chess.selected {
        if sr == r && sc == c {
            g.chess.selected = None;
            return GameCommand::Redraw;
        }
        if let Some(mv) = legal.iter().copied().find(|m| m.fr == sr && m.fc == sc && m.tr == r && m.tc == c) {
            let alg = format_move_alg(&g.chess.pos, mv);
            g.chess.history.push((g.chess.pos.clone(), g.chess.last_move, g.chess.status_msg.clone(), g.chess.move_log.len()));
            g.chess.pos = g.chess.pos.apply(mv);
            g.chess.last_move = Some(mv);
            g.chess.selected = None;
            g.chess.move_log.push(alg);

            // Check game end after player move
            let next_moves = g.chess.pos.legal_moves();
            if next_moves.is_empty() {
                g.chess.finished = true;
                if g.chess.pos.in_check(g.chess.pos.turn) {
                    let winner = g.chess.pos.turn.opp();
                    g.chess.status_msg = format!(
                        "Checkmate! {} wins!",
                        if winner == ChessColor::White { "White" } else { "Black" }
                    );
                    // Taking the last move back and playing it again is still one win.
                    if winner == ChessColor::White && !std::mem::replace(&mut g.chess.counted, true) {
                        g.stats.chess_won += 1;
                        return GameCommand::StatsChanged;
                    }
                } else {
                    g.chess.status_msg = "Stalemate — Draw!".to_string();
                }
                return GameCommand::RedrawFull;
            }

            if g.chess.ai_mode > 0 && g.chess.pos.turn == ChessColor::Black {
                g.chess.status_msg = "Thinking…".to_string();
                return GameCommand::ChessReply;
            }

            let turn_name = if g.chess.pos.turn == ChessColor::White { "White" } else { "Black" };
            g.chess.status_msg = if g.chess.pos.in_check(g.chess.pos.turn) {
                format!("{turn_name} is in Check!")
            } else {
                format!("{turn_name} to move")
            };
            return GameCommand::Redraw;
        }
    }

    // Otherwise select own piece
    if let Some(p) = g.chess.pos.board[r][c] {
        if p.color == g.chess.pos.turn {
            g.chess.selected = Some((r, c));
            return GameCommand::Redraw;
        }
    }
    g.chess.selected = None;
    GameCommand::Redraw
}

/// The computer's move for Black. It can take a while, so the player's move is shown before this.
pub fn chess_reply(g: &mut GamesState) -> GameCommand {
    let Some(mv) = choose_ai_move(&g.chess.pos, g.chess.ai_mode, &mut g.rng_state) else {
        return GameCommand::Redraw;
    };
    let alg = format_move_alg(&g.chess.pos, mv);
    g.chess.pos = g.chess.pos.apply(mv);
    g.chess.last_move = Some(mv);
    g.chess.move_log.push(alg.clone());

    let check = g.chess.pos.in_check(ChessColor::White);
    g.chess.finished = g.chess.pos.legal_moves().is_empty();
    g.chess.status_msg = match (g.chess.finished, check) {
        (true, true) => format!("AI played {alg} — Checkmate! Black wins."),
        (true, false) => format!("AI played {alg} — Stalemate!"),
        (false, true) => format!("AI played {alg} — Check! Your turn."),
        (false, false) => format!("AI played {alg} — White to move."),
    };
    GameCommand::Redraw
}

pub fn chess_undo(g: &mut GamesState) -> GameCommand {
    if let Some((prev_pos, prev_last, prev_msg, moves)) = g.chess.history.pop() {
        g.chess.pos = prev_pos;
        g.chess.last_move = prev_last;
        g.chess.status_msg = prev_msg;
        g.chess.selected = None;
        g.chess.finished = false;
        g.chess.move_log.truncate(moves);
        return GameCommand::Redraw;
    }
    GameCommand::None
}

pub fn chess_new(g: &mut GamesState) -> GameCommand {
    let mode = g.chess.ai_mode;
    let flipped = g.chess.flipped;
    g.chess = ChessState::new();
    g.chess.ai_mode = mode;
    g.chess.flipped = flipped;
    GameCommand::RedrawFull
}

pub fn chess_cycle_mode(g: &mut GamesState) -> GameCommand {
    g.chess.ai_mode = (g.chess.ai_mode + 1) % 4;
    g.chess.selected = None;
    if !g.chess.finished {
        g.chess.status_msg = if g.chess.ai_mode > 0 && g.chess.pos.turn == ChessColor::Black {
            "Black is next. Tap the board and the AI will move.".to_string()
        } else {
            format!("Switched to {}", g.chess.mode_label())
        };
    }
    GameCommand::Redraw
}

pub fn chess_flip(g: &mut GamesState) -> GameCommand {
    g.chess.flipped = !g.chess.flipped;
    GameCommand::RedrawFull
}

pub fn draw_chess(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let sub = format!("{}  ·  Wins: {}", g.chess.mode_label(), g.stats.chess_won);
    let top = g.draw_header(canvas, fonts, w, "CHESS", &sub, Some(("New Game", GameAction::ChessNew)));

    // Control bar
    let by = top + 20;
    let pad = 60;
    let mode_lbl = g.chess.mode_label();
    g.draw_btn(canvas, fonts, Rect::new(pad, by, 390, 72), mode_lbl, true, GameAction::ChessCycleMode);
    g.draw_btn(canvas, fonts, Rect::new(pad + 412, by, 210, 72), "Undo", false, GameAction::ChessUndo);
    g.draw_btn(canvas, fonts, Rect::new(pad + 644, by, 210, 72), "Flip", false, GameAction::ChessFlip);

    // 8x8 Board (1472 x 1472 -> 184px squares!)
    let sq = 184;
    let bsz = sq * 8;
    let bx = (w - bsz) / 2;
    let by_board = by + 108;

    let legal = g.chess.pos.legal_moves();
    let targets: Vec<(usize, usize)> = if let Some((sr, sc)) = g.chess.selected {
        legal.iter().filter(|m| m.fr == sr && m.fc == sc).map(|m| (m.tr, m.tc)).collect()
    } else {
        Vec::new()
    };

    for disp_r in 0..8 {
        for disp_c in 0..8 {
            let r = if g.chess.flipped { 7 - disp_r } else { disp_r };
            let c = if g.chess.flipped { 7 - disp_c } else { disp_c };
            let sx = bx + disp_c as i32 * sq;
            let sy = by_board + disp_r as i32 * sq;
            let rect = Rect::new(sx, sy, sq, sq);

            let dark = (r + c) % 2 == 1;
            let is_sel = g.chess.selected == Some((r, c));
            let is_last = g.chess.last_move.map(|m| (m.fr == r && m.fc == c) || (m.tr == r && m.tc == c)).unwrap_or(false);
            let is_target = targets.contains(&(r, c));

            let bg = if is_sel {
                MID_GRAY
            } else if dark {
                RULE_GRAY
            } else {
                WHITE
            };
            canvas.fill_rect(rect, bg);
            if is_last {
                canvas.stroke_rect(Rect::new(sx + 6, sy + 6, sq - 12, sq - 12), 5, BLACK);
            }
            if is_sel {
                canvas.stroke_rect(rect, 7, BLACK);
            }

            // Algebraic labels along outer edge
            if disp_c == 0 {
                let rank_lbl = format!("{}", 8 - r);
                fonts.draw_text(canvas, sx + 8, sy + 6, &rank_lbl, 22.0, true, if is_sel { BLACK } else { DARK_GRAY }, Some(30));
            }
            if disp_r == 7 {
                let file_lbl = ((b'a' + c as u8) as char).to_string();
                fonts.draw_text(canvas, sx + sq - 24, sy + sq - 30, &file_lbl, 22.0, true, if is_sel { BLACK } else { DARK_GRAY }, Some(30));
            }

            if let Some(piece) = g.chess.pos.board[r][c] {
                if piece.color == ChessColor::White {
                    // The outline alone lets a gray square shine through: fill the piece first.
                    let body = Piece { color: ChessColor::Black, ..piece };
                    fonts.draw_centered(canvas, sx + sq / 2, sy + sq / 2, body.glyph(), 126.0, false, WHITE, Some(sq));
                }
                fonts.draw_centered(canvas, sx + sq / 2, sy + sq / 2, piece.glyph(), 126.0, false, BLACK, Some(sq));
            }

            if is_target {
                if g.chess.pos.board[r][c].is_some() {
                    // Capture indicator: bold corner ticks
                    canvas.stroke_rect(Rect::new(sx + 10, sy + 10, sq - 20, sq - 20), 8, BLACK);
                } else {
                    canvas.fill_circle(sx + sq / 2, sy + sq / 2, 22, BLACK);
                }
            }

            g.hits.push(GameHit {
                rect,
                action: GameAction::ChessSquare(r, c),
            });
        }
    }
    canvas.stroke_rect(Rect::new(bx, by_board, bsz, bsz), 6, BLACK);

    // Status banner
    let st_y = by_board + bsz + 36;
    let st_r = Rect::new(bx, st_y, bsz, 86);
    canvas.fill_rounded_rect(st_r, 20, LIGHT_BG, Some((4, BLACK)));
    fonts.draw_centered(canvas, w / 2, st_y + 43, &g.chess.status_msg, 34.0, true, BLACK, Some(bsz - 40));

    // Recent moves ticker
    let mv_y = st_y + 112;
    let mv_r = Rect::new(bx, mv_y, bsz, 180);
    canvas.fill_rounded_rect(mv_r, 20, WHITE, Some((3, BLACK)));
    fonts.draw_text(canvas, bx + 28, mv_y + 20, "MOVE HISTORY", 24.0, true, DARK_GRAY, Some(260));
    let mut pairs = Vec::new();
    let total = g.chess.move_log.len();
    let start_pair = total.saturating_sub(24) / 2;
    for p_idx in start_pair..total.div_ceil(2) {
        let w_mv = g.chess.move_log.get(p_idx * 2).map(|s| s.as_str()).unwrap_or("");
        let b_mv = g.chess.move_log.get(p_idx * 2 + 1).map(|s| s.as_str()).unwrap_or("");
        pairs.push(format!("{}. {} {}", p_idx + 1, w_mv, b_mv).trim().to_string());
    }
    let log_str = if pairs.is_empty() {
        "No moves played yet.".to_string()
    } else {
        pairs.join("   ")
    };
    let mut ly = mv_y + 60;
    for line in fonts.wrap_lines(&log_str, 26.0, false, bsz - 56).into_iter().take(3) {
        fonts.draw_text(canvas, bx + 28, ly, &line, 26.0, false, BLACK, Some(bsz - 56));
        ly += 36;
    }
}

// ============================================================================
// 6. 2048 (Swipe or Tap Arrows + Undo + E-Ink Shading)
// ============================================================================

pub struct Game2048State {
    pub grid: [[u32; 4]; 4],
    pub score: u32,
    pub prev: Option<([[u32; 4]; 4], u32)>,
    pub game_over: bool,
    pub reached_2048: bool,
}

impl Game2048State {
    pub fn new(rng: &mut u64) -> Self {
        let mut s = Self {
            grid: [[0; 4]; 4],
            score: 0,
            prev: None,
            game_over: false,
            reached_2048: false,
        };
        s.spawn_tile(rng);
        s.spawn_tile(rng);
        s
    }

    fn spawn_tile(&mut self, rng: &mut u64) {
        let mut empty = Vec::new();
        for r in 0..4 {
            for c in 0..4 {
                if self.grid[r][c] == 0 {
                    empty.push((r, c));
                }
            }
        }
        if empty.is_empty() {
            return;
        }
        let (r, c) = empty[(xorshift64(rng) as usize) % empty.len()];
        self.grid[r][c] = if (xorshift64(rng) % 10) == 0 { 4 } else { 2 };
    }

    fn has_moves(&self) -> bool {
        for r in 0..4 {
            for c in 0..4 {
                let v = self.grid[r][c];
                if v == 0 {
                    return true;
                }
                if r + 1 < 4 && self.grid[r + 1][c] == v {
                    return true;
                }
                if c + 1 < 4 && self.grid[r][c + 1] == v {
                    return true;
                }
            }
        }
        false
    }
}

fn slide_line(line: [u32; 4]) -> ([u32; 4], u32) {
    let mut vals: Vec<u32> = line.into_iter().filter(|&v| v > 0).collect();
    let mut out = [0u32; 4];
    let mut gained = 0u32;
    let mut idx = 0;
    let mut i = 0;
    while i < vals.len() {
        if i + 1 < vals.len() && vals[i] == vals[i + 1] {
            let merged = vals[i] * 2;
            out[idx] = merged;
            gained += merged;
            vals[i + 1] = 0;
            i += 2;
        } else {
            out[idx] = vals[i];
            i += 1;
        }
        idx += 1;
    }
    (out, gained)
}

pub fn move_2048(g: &mut GamesState, dr: i8, dc: i8) -> GameCommand {
    let before = g.g2048.grid;
    let before_score = g.g2048.score;
    let mut gained = 0u32;

    if dr == 0 && dc == -1 {
        for r in 0..4 {
            let (nl, pts) = slide_line(g.g2048.grid[r]);
            g.g2048.grid[r] = nl;
            gained += pts;
        }
    } else if dr == 0 && dc == 1 {
        for r in 0..4 {
            let mut row = g.g2048.grid[r];
            row.reverse();
            let (mut nl, pts) = slide_line(row);
            nl.reverse();
            g.g2048.grid[r] = nl;
            gained += pts;
        }
    } else if dr == -1 && dc == 0 {
        for c in 0..4 {
            let col = [g.g2048.grid[0][c], g.g2048.grid[1][c], g.g2048.grid[2][c], g.g2048.grid[3][c]];
            let (nl, pts) = slide_line(col);
            for r in 0..4 {
                g.g2048.grid[r][c] = nl[r];
            }
            gained += pts;
        }
    } else if dr == 1 && dc == 0 {
        for c in 0..4 {
            let mut col = [g.g2048.grid[0][c], g.g2048.grid[1][c], g.g2048.grid[2][c], g.g2048.grid[3][c]];
            col.reverse();
            let (mut nl, pts) = slide_line(col);
            nl.reverse();
            for r in 0..4 {
                g.g2048.grid[r][c] = nl[r];
            }
            gained += pts;
        }
    }

    if g.g2048.grid == before {
        return GameCommand::None;
    }
    g.g2048.prev = Some((before, before_score));
    g.g2048.score += gained;
    let mut stats_dirty = false;
    if g.g2048.score > g.stats.best_2048 {
        g.stats.best_2048 = g.g2048.score;
        stats_dirty = true;
    }
    if g.g2048.grid.iter().flatten().any(|&v| v >= 2048) {
        g.g2048.reached_2048 = true;
    }
    g.g2048.spawn_tile(&mut g.rng_state);
    g.g2048.game_over = !g.g2048.has_moves();
    if stats_dirty {
        GameCommand::StatsChanged
    } else {
        GameCommand::Redraw
    }
}

pub fn undo_2048(g: &mut GamesState) -> GameCommand {
    if let Some((grid, score)) = g.g2048.prev.take() {
        g.g2048.grid = grid;
        g.g2048.score = score;
        g.g2048.game_over = false;
        g.g2048.reached_2048 = grid.iter().flatten().any(|&v| v >= 2048);
        return GameCommand::Redraw;
    }
    GameCommand::None
}

pub fn new_2048(g: &mut GamesState) -> GameCommand {
    g.g2048 = Game2048State::new(&mut g.rng_state);
    GameCommand::RedrawFull
}

pub fn draw_2048(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let sub = format!("Score: {}  ·  Best: {}  ·  Swipe or Tap Arrows", g.g2048.score, g.stats.best_2048);
    let top = g.draw_header(canvas, fonts, w, "2048", &sub, Some(("New Game", GameAction::New2048)));

    let bx_w = 1320;
    let bx = (w - bx_w) / 2;
    let score_y = top + 36;

    // Score & Best cards + Undo
    let card_w = 390;
    let sc_r = Rect::new(bx, score_y, card_w, 122);
    canvas.fill_rounded_rect(sc_r, 22, LIGHT_BG, Some((4, BLACK)));
    fonts.draw_centered(canvas, sc_r.x + card_w / 2, score_y + 34, "SCORE", 24.0, true, DARK_GRAY, Some(card_w));
    fonts.draw_centered(canvas, sc_r.x + card_w / 2, score_y + 82, &g.g2048.score.to_string(), 52.0, true, BLACK, Some(card_w));

    let best_r = Rect::new(bx + card_w + 30, score_y, card_w, 122);
    canvas.fill_rounded_rect(best_r, 22, BLACK, None);
    fonts.draw_centered(canvas, best_r.x + card_w / 2, score_y + 34, "BEST", 24.0, true, RULE_GRAY, Some(card_w));
    fonts.draw_centered(canvas, best_r.x + card_w / 2, score_y + 82, &g.stats.best_2048.to_string(), 52.0, true, WHITE, Some(card_w));

    g.draw_btn(canvas, fonts, Rect::new(bx + bx_w - 300, score_y + 18, 300, 86), "Undo Move", false, GameAction::Undo2048);

    // 4x4 Tile Board
    let board_y = score_y + 162;
    let board_r = Rect::new(bx, board_y, bx_w, bx_w);
    canvas.fill_rounded_rect(board_r, 34, LIGHT_BG, Some((6, BLACK)));

    let gap = 28;
    let tile = (bx_w - gap * 5) / 4;
    for r in 0..4 {
        for c in 0..4 {
            let tx = bx + gap + c as i32 * (tile + gap);
            let ty = board_y + gap + r as i32 * (tile + gap);
            let tr = Rect::new(tx, ty, tile, tile);
            let v = g.g2048.grid[r][c];
            if v == 0 {
                canvas.fill_rounded_rect(tr, 22, WHITE, Some((3, RULE_GRAY)));
            } else {
                let (bg, fg, bw) = match v {
                    2 => (WHITE, BLACK, 4),
                    4 => (LIGHT_BG, BLACK, 4),
                    8 | 16 => (RULE_GRAY, BLACK, 5),
                    32 | 64 => (MID_GRAY, BLACK, 6),
                    128 | 256 => (DARK_GRAY, WHITE, 6),
                    _ => (BLACK, WHITE, 6),
                };
                canvas.fill_rounded_rect(tr, 22, bg, Some((bw, BLACK)));
                let fsize = if v >= 1024 { 72.0 } else if v >= 128 { 86.0 } else { 98.0 };
                fonts.draw_centered(canvas, tx + tile / 2, ty + tile / 2, &v.to_string(), fsize, true, fg, Some(tile - 16));
            }
        }
    }

    if g.g2048.game_over || g.g2048.reached_2048 {
        let banner_y = board_y + bx_w + 26;
        let msg = if g.g2048.game_over {
            "No moves left — tap Undo or New Game!"
        } else {
            "2048 Reached!! Keep going for a higher score!"
        };
        fonts.draw_centered(canvas, w / 2, banner_y + 24, msg, 32.0, true, BLACK, Some(bx_w));
    }

    // Large tactile arrow pad below board (in addition to finger swipes!)
    let pad_y = board_y + bx_w + 88;
    let bw = 240;
    let bh = 136;
    let cx = w / 2;
    g.draw_btn(canvas, fonts, Rect::new(cx - bw / 2, pad_y, bw, bh), "▲  UP", false, GameAction::Move2048(-1, 0));
    g.draw_btn(canvas, fonts, Rect::new(cx - bw / 2 - bw - 34, pad_y + bh + 26, bw, bh), "◀  LEFT", false, GameAction::Move2048(0, -1));
    g.draw_btn(canvas, fonts, Rect::new(cx - bw / 2, pad_y + bh + 26, bw, bh), "▼  DOWN", false, GameAction::Move2048(1, 0));
    g.draw_btn(canvas, fonts, Rect::new(cx + bw / 2 + 34, pad_y + bh + 26, bw, bh), "RIGHT  ▶", false, GameAction::Move2048(0, 1));
}

// ============================================================================
// 7. MINESWEEPER (9x9 & 12x12 + Safe First Tap + Eraser Flagging)
// ============================================================================

pub struct MinesweeperState {
    pub size: usize,
    pub total_mines: usize,
    pub mines: Vec<bool>,
    pub revealed: Vec<bool>,
    pub flagged: Vec<bool>,
    pub placed: bool,
    pub flag_mode: bool,
    pub lost: bool,
    pub won: bool,
    pub status_msg: String,
}

impl MinesweeperState {
    pub fn new(size: usize, total_mines: usize) -> Self {
        let n = size * size;
        Self {
            size,
            total_mines,
            mines: vec![false; n],
            revealed: vec![false; n],
            flagged: vec![false; n],
            placed: false,
            flag_mode: false,
            lost: false,
            won: false,
            status_msg: "Tap to dig (first tap is always safe). Stylus eraser flags directly!".to_string(),
        }
    }

    fn idx(&self, r: usize, c: usize) -> usize {
        r * self.size + c
    }

    fn adj_mines(&self, r: usize, c: usize) -> u8 {
        let mut count = 0;
        let sz = self.size as i32;
        for dr in -1..=1 {
            for dc in -1..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nr = r as i32 + dr;
                let nc = c as i32 + dc;
                if nr >= 0 && nr < sz && nc >= 0 && nc < sz && self.mines[self.idx(nr as usize, nc as usize)] {
                    count += 1;
                }
            }
        }
        count
    }

    fn place_mines(&mut self, safe_r: usize, safe_c: usize, rng: &mut u64) {
        let mut cands = Vec::new();
        for r in 0..self.size {
            for c in 0..self.size {
                if r.abs_diff(safe_r) <= 1 && c.abs_diff(safe_c) <= 1 {
                    continue;
                }
                cands.push(self.idx(r, c));
            }
        }
        for i in (1..cands.len()).rev() {
            let j = (xorshift64(rng) as usize) % (i + 1);
            cands.swap(i, j);
        }
        for &id in cands.iter().take(self.total_mines) {
            self.mines[id] = true;
        }
        self.placed = true;
    }

    fn flood_reveal(&mut self, start_r: usize, start_c: usize) {
        let mut q = VecDeque::new();
        q.push_back((start_r, start_c));
        while let Some((r, c)) = q.pop_front() {
            let id = self.idx(r, c);
            if self.revealed[id] || self.flagged[id] {
                continue;
            }
            self.revealed[id] = true;
            if self.adj_mines(r, c) == 0 {
                let sz = self.size as i32;
                for dr in -1..=1 {
                    for dc in -1..=1 {
                        let nr = r as i32 + dr;
                        let nc = c as i32 + dc;
                        if nr >= 0 && nr < sz && nc >= 0 && nc < sz {
                            let nid = self.idx(nr as usize, nc as usize);
                            if !self.revealed[nid] && !self.mines[nid] {
                                q.push_back((nr as usize, nc as usize));
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn mine_tap(g: &mut GamesState, r: usize, c: usize, force_flag: bool) -> GameCommand {
    if g.mines.lost || g.mines.won || r >= g.mines.size || c >= g.mines.size {
        return GameCommand::None;
    }
    let id = g.mines.idx(r, c);
    if g.mines.revealed[id] {
        return GameCommand::None;
    }

    if force_flag || g.mines.flag_mode {
        g.mines.flagged[id] = !g.mines.flagged[id];
        return GameCommand::Redraw;
    }

    if g.mines.flagged[id] {
        g.mines.status_msg = "This square has a flag. Take it off in FLAG mode first.".to_string();
        return GameCommand::Redraw;
    }
    if !g.mines.placed {
        g.mines.place_mines(r, c, &mut g.rng_state);
    }
    if g.mines.mines[id] {
        g.mines.lost = true;
        for i in 0..g.mines.mines.len() {
            if g.mines.mines[i] {
                g.mines.revealed[i] = true;
            }
        }
        g.mines.status_msg = "BOOM! You hit a mine. Tap New to try again!".to_string();
        return GameCommand::RedrawFull;
    }

    g.mines.flood_reveal(r, c);
    let safe_total = g.mines.size * g.mines.size - g.mines.total_mines;
    let safe_opened = g.mines.revealed.iter().filter(|&&x| x).count();
    if safe_opened >= safe_total {
        g.mines.won = true;
        g.stats.mines_won += 1;
        g.mines.status_msg = "Board Cleared!! Victory!".to_string();
        return GameCommand::StatsChanged;
    }
    GameCommand::Redraw
}

pub fn mine_toggle_flag(g: &mut GamesState) -> GameCommand {
    g.mines.flag_mode = !g.mines.flag_mode;
    g.mines.status_msg = if g.mines.flag_mode {
        "FLAG MODE: Tap tiles to place/remove flags ⚑".to_string()
    } else {
        "DIG MODE: Tap tiles to reveal safe squares".to_string()
    };
    GameCommand::Redraw
}

pub fn mine_new(g: &mut GamesState, sz: usize) -> GameCommand {
    let mines = if sz >= 12 { 22 } else { 10 };
    g.mines = MinesweeperState::new(sz, mines);
    GameCommand::RedrawFull
}

pub fn draw_minesweeper(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let flags_used = g.mines.flagged.iter().filter(|&&f| f).count();
    let rem = g.mines.total_mines as i32 - flags_used as i32;
    let sub = format!("Mines left: {rem}  ·  Cleared: {} total", g.stats.mines_won);
    let cur_sz = g.mines.size;
    let top = g.draw_header(canvas, fonts, w, "MINESWEEPER", &sub, Some(("New Grid", GameAction::MineNew(cur_sz))));

    // Controls
    let by = top + 24;
    let pad = 64;
    let mode_lbl = if g.mines.flag_mode { "Mode: FLAG ⚑" } else { "Mode: DIG" };
    g.draw_btn(canvas, fonts, Rect::new(pad, by, 320, 80), mode_lbl, g.mines.flag_mode, GameAction::MineToggleFlag);
    g.draw_btn(canvas, fonts, Rect::new(w - pad - 420, by, 196, 80), "9x9 (10)", cur_sz == 9, GameAction::MineNew(9));
    g.draw_btn(canvas, fonts, Rect::new(w - pad - 204, by, 204, 80), "12x12 (22)", cur_sz == 12, GameAction::MineNew(12));

    // Grid
    let sz = g.mines.size as i32;
    let max_board = 1560;
    let cell = max_board / sz;
    let bsz = cell * sz;
    let gx = (w - bsz) / 2;
    let gy = by + 124;

    for r in 0..g.mines.size {
        for c in 0..g.mines.size {
            let id = g.mines.idx(r, c);
            let rx = gx + c as i32 * cell;
            let ry = gy + r as i32 * cell;
            let rect = Rect::new(rx, ry, cell, cell);
            if g.mines.revealed[id] {
                if g.mines.mines[id] {
                    canvas.fill_rect(rect, BLACK);
                    fonts.draw_centered(canvas, rx + cell / 2, ry + cell / 2, "✹", (cell as f32 * 0.58).max(36.0), true, WHITE, Some(cell));
                } else {
                    canvas.fill_rect(rect, WHITE);
                    canvas.stroke_rect(rect, 2, RULE_GRAY);
                    let adj = g.mines.adj_mines(r, c);
                    if adj > 0 {
                        let fsz = (cell as f32 * 0.56).max(34.0);
                        fonts.draw_centered(canvas, rx + cell / 2, ry + cell / 2, &adj.to_string(), fsz, true, BLACK, Some(cell));
                    }
                }
            } else {
                canvas.fill_rounded_rect(Rect::new(rx + 4, ry + 4, cell - 8, cell - 8), 10, RULE_GRAY, Some((3, BLACK)));
                if g.mines.flagged[id] {
                    fonts.draw_centered(canvas, rx + cell / 2, ry + cell / 2, "⚑", (cell as f32 * 0.54).max(34.0), true, BLACK, Some(cell));
                }
            }
            g.hits.push(GameHit {
                rect,
                action: GameAction::MineCell(r, c),
            });
        }
    }
    canvas.stroke_rect(Rect::new(gx, gy, bsz, bsz), 6, BLACK);

    let msg_y = gy + bsz + 48;
    let msg_r = Rect::new(gx, msg_y, bsz, 92);
    canvas.fill_rounded_rect(msg_r, 20, LIGHT_BG, Some((3, BLACK)));
    fonts.draw_centered(canvas, w / 2, msg_y + 46, &g.mines.status_msg, 30.0, true, BLACK, Some(bsz - 40));
}

// ============================================================================
// 8. NONOGRAM / PICROSS (12 Handcrafted Pixel Art Grids + Random + Pen/Eraser)
// ============================================================================

#[derive(Debug, Clone)]
pub struct NonogramPuzzle {
    pub title: String,
    pub size: usize,
    pub target: Vec<bool>,
}

pub struct NonogramState {
    pub idx: usize,
    pub puzzle: NonogramPuzzle,
    pub cells: Vec<u8>, // 0=empty, 1=filled, 2=marked X
    pub mark_x_mode: bool,
    pub solved: bool,
    pub counted: bool,
    pub status_msg: String,
}

fn parse_nono(title: &str, rows: &[&str]) -> NonogramPuzzle {
    let size = rows.len();
    let mut target = Vec::with_capacity(size * size);
    for row in rows {
        for b in row.bytes().take(size) {
            target.push(b == b'#');
        }
    }
    NonogramPuzzle {
        title: title.to_string(),
        size,
        target,
    }
}

fn builtin_nonograms() -> Vec<NonogramPuzzle> {
    vec![
        parse_nono("Heart (5x5)", &[
            ".#.#.",
            "#####",
            "#####",
            ".###.",
            "..#..",
        ]),
        parse_nono("Crown (5x5)", &[
            "#.#.#",
            "#####",
            "#####",
            ".###.",
            ".###.",
        ]),
        parse_nono("Coffee Cup (5x5)", &[
            ".#.#.",
            "####.",
            "#####",
            "####.",
            ".###.",
        ]),
        parse_nono("Tree (5x5)", &[
            "..#..",
            ".###.",
            "#####",
            "..#..",
            ".###.",
        ]),
        parse_nono("Cat Face (8x8)", &[
            "#......#",
            "##....##",
            "########",
            "##.##.##",
            "########",
            ".##..##.",
            "..####..",
            "...##...",
        ]),
        parse_nono("Rocket (8x8)", &[
            "...##...",
            "..####..",
            "..#..#..",
            "..####..",
            ".######.",
            "##.##.##",
            "#..##..#",
            "..#..#..",
        ]),
        parse_nono("Anchor (8x8)", &[
            "...##...",
            "..#..#..",
            "...##...",
            ".######.",
            "...##...",
            "#..##..#",
            ".######.",
            "..####..",
        ]),
        parse_nono("Crescent Moon (8x8)", &[
            "...####.",
            ".#####..",
            "####....",
            "###.....",
            "###.....",
            "####....",
            ".#####..",
            "...####.",
        ]),
        parse_nono("Vintage Key (8x8)", &[
            ".###....",
            "#...#...",
            "#...####",
            ".###..#.",
            "......##",
            "......#.",
            "......##",
            "........",
        ]),
        parse_nono("Skull (8x8)", &[
            "..####..",
            ".######.",
            "########",
            "##.##.##",
            "########",
            ".######.",
            "..#.##..",
            "..####..",
        ]),
        parse_nono("Owl (8x8)", &[
            ".#....#.",
            ".######.",
            "##.##.##",
            "########",
            ".######.",
            ".#.##.#.",
            "..####..",
            "..#..#..",
        ]),
        parse_nono("Sword (8x8)", &[
            "......##",
            ".....###",
            "....###.",
            ".#.##...",
            "..###...",
            ".###....",
            "##.#....",
            "#.......",
        ]),
    ]
}

fn compute_runs(bits: &[bool]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut run = 0;
    for &b in bits {
        if b {
            run += 1;
        } else if run > 0 {
            out.push(run);
            run = 0;
        }
    }
    if run > 0 {
        out.push(run);
    }
    if out.is_empty() {
        out.push(0);
    }
    out
}

const NONO_HELP: &str = "Fill squares matching row & column run counts! Stylus eraser marks X.";

impl NonogramState {
    pub fn new(idx: usize) -> Self {
        let list = builtin_nonograms();
        let i = idx % list.len();
        Self::from_puzzle(i, list[i].clone())
    }

    pub fn from_puzzle(idx: usize, puzzle: NonogramPuzzle) -> Self {
        let n = puzzle.size * puzzle.size;
        Self {
            idx,
            puzzle,
            cells: vec![0; n],
            mark_x_mode: false,
            solved: false,
            counted: false,
            status_msg: NONO_HELP.to_string(),
        }
    }

    fn row_runs(&self, r: usize, from_player: bool) -> Vec<usize> {
        let sz = self.puzzle.size;
        let bits: Vec<bool> = (0..sz)
            .map(|c| {
                if from_player {
                    self.cells[r * sz + c] == 1
                } else {
                    self.puzzle.target[r * sz + c]
                }
            })
            .collect();
        compute_runs(&bits)
    }

    fn col_runs(&self, c: usize, from_player: bool) -> Vec<usize> {
        let sz = self.puzzle.size;
        let bits: Vec<bool> = (0..sz)
            .map(|r| {
                if from_player {
                    self.cells[r * sz + c] == 1
                } else {
                    self.puzzle.target[r * sz + c]
                }
            })
            .collect();
        compute_runs(&bits)
    }

    fn is_solved(&self) -> bool {
        let sz = self.puzzle.size;
        (0..sz).all(|r| self.row_runs(r, true) == self.row_runs(r, false))
            && (0..sz).all(|c| self.col_runs(c, true) == self.col_runs(c, false))
    }
}

pub fn nono_tap(g: &mut GamesState, r: usize, c: usize, tool: Option<PenTool>) -> GameCommand {
    let sz = g.nonogram.puzzle.size;
    if g.nonogram.solved || r >= sz || c >= sz {
        return GameCommand::None;
    }
    let idx = r * sz + c;
    let use_x = match tool {
        Some(PenTool::Eraser) => true,
        Some(PenTool::Pen) => g.nonogram.mark_x_mode,
        None => g.nonogram.mark_x_mode,
    };
    if use_x {
        g.nonogram.cells[idx] = if g.nonogram.cells[idx] == 2 { 0 } else { 2 };
    } else {
        g.nonogram.cells[idx] = if g.nonogram.cells[idx] == 1 { 0 } else { 1 };
    }
    if g.nonogram.is_solved() {
        g.nonogram.solved = true;
        g.nonogram.status_msg = format!("Solved: {}!! Tap Next Art or Random.", g.nonogram.puzzle.title);
        if !std::mem::replace(&mut g.nonogram.counted, true) {
            g.stats.nonogram_won += 1;
            let idx = g.nonogram.idx;
            if builtin_nonograms()[idx].title == g.nonogram.puzzle.title {
                g.stats.nonogram_next = idx + 1;
            }
            return GameCommand::StatsChanged;
        }
    }
    GameCommand::Redraw
}

pub fn nono_toggle_mode(g: &mut GamesState) -> GameCommand {
    g.nonogram.mark_x_mode = !g.nonogram.mark_x_mode;
    GameCommand::Redraw
}

pub fn nono_clear(g: &mut GamesState) -> GameCommand {
    g.nonogram.cells.fill(0);
    g.nonogram.solved = false;
    g.nonogram.status_msg = NONO_HELP.to_string();
    GameCommand::Redraw
}

pub fn nono_next(g: &mut GamesState) -> GameCommand {
    let next = (g.nonogram.idx + 1) % builtin_nonograms().len();
    g.nonogram = NonogramState::new(next);
    GameCommand::RedrawFull
}

pub fn nono_random(g: &mut GamesState) -> GameCommand {
    let size = 8usize;
    let mut target = vec![false; size * size];
    for cell in &mut target {
        *cell = (xorshift64(&mut g.rng_state) % 100) < 56;
    }
    let puz = NonogramPuzzle {
        title: "Random 8x8 Pattern".to_string(),
        size,
        target,
    };
    g.nonogram = NonogramState::from_puzzle(g.nonogram.idx, puz);
    GameCommand::RedrawFull
}

pub fn draw_nonogram(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let title_shown = if g.nonogram.solved {
        g.nonogram.puzzle.title.as_str()
    } else if g.nonogram.puzzle.size == 5 {
        "Mystery 5x5 Picture"
    } else {
        "Mystery 8x8 Picture"
    };
    let sub = format!("{title_shown}  ·  Solved: {} total", g.stats.nonogram_won);
    let top = g.draw_header(canvas, fonts, w, "NONOGRAM", &sub, Some(("Next Art", GameAction::NonoNext)));

    let by = top + 24;
    let pad = 64;
    let mode_lbl = if g.nonogram.mark_x_mode { "Tool: Mark X" } else { "Tool: Fill ■" };
    g.draw_btn(canvas, fonts, Rect::new(pad, by, 300, 78), mode_lbl, !g.nonogram.mark_x_mode, GameAction::NonoToggleMode);
    g.draw_btn(canvas, fonts, Rect::new(pad + 322, by, 210, 78), "Clear", false, GameAction::NonoClear);
    g.draw_btn(canvas, fonts, Rect::new(w - pad - 280, by, 280, 78), "Random 8x8", false, GameAction::NonoRandom);

    let sz = g.nonogram.puzzle.size;
    let clue_left_w = 270;
    let clue_top_h = 250;
    let max_grid = 1320;
    let cell = max_grid / sz as i32;
    let grid_px = cell * sz as i32;
    let total_w = clue_left_w + grid_px;
    let origin_x = (w - total_w) / 2;
    let origin_y = by + 120;
    let gx = origin_x + clue_left_w;
    let gy = origin_y + clue_top_h;

    // Column clues on top
    for c in 0..sz {
        let target_runs = g.nonogram.col_runs(c, false);
        let done = target_runs == g.nonogram.col_runs(c, true);
        let col_color = if done { MID_GRAY } else { BLACK };
        let cx = gx + c as i32 * cell + cell / 2;
        let n = target_runs.len() as i32;
        let line_h = 44;
        let start_y = gy - 28 - (n - 1) * line_h;
        for (i, run) in target_runs.iter().enumerate() {
            fonts.draw_centered(canvas, cx, start_y + i as i32 * line_h, &run.to_string(), 32.0, !done, col_color, Some(cell));
        }
    }

    // Row clues on left
    for r in 0..sz {
        let target_runs = g.nonogram.row_runs(r, false);
        let done = target_runs == g.nonogram.row_runs(r, true);
        let row_color = if done { MID_GRAY } else { BLACK };
        let txt = target_runs.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("  ");
        let tw = fonts.measure_width(&txt, 32.0, !done);
        let ry = gy + r as i32 * cell + cell / 2 - 16;
        fonts.draw_text(canvas, gx - 24 - tw, ry, &txt, 32.0, !done, row_color, Some(clue_left_w - 28));
    }

    // Grid cells
    for r in 0..sz {
        for c in 0..sz {
            let rx = gx + c as i32 * cell;
            let ry = gy + r as i32 * cell;
            let rect = Rect::new(rx, ry, cell, cell);
            let v = g.nonogram.cells[r * sz + c];
            canvas.fill_rect(rect, WHITE);
            if v == 1 {
                canvas.fill_rounded_rect(Rect::new(rx + 6, ry + 6, cell - 12, cell - 12), 10, BLACK, None);
            } else if v == 2 {
                canvas.draw_thick_line(rx + 26, ry + 26, rx + cell - 26, ry + cell - 26, 6, MID_GRAY);
                canvas.draw_thick_line(rx + cell - 26, ry + 26, rx + 26, ry + cell - 26, 6, MID_GRAY);
            }
            canvas.stroke_rect(rect, 2, DARK_GRAY);
            g.hits.push(GameHit {
                rect,
                action: GameAction::NonoCell(r, c),
            });
        }
    }
    // Midpoint guide for 8x8
    if sz == 8 {
        canvas.fill_rect(Rect::new(gx + cell * 4 - 2, gy, 5, grid_px), BLACK);
        canvas.fill_rect(Rect::new(gx, gy + cell * 4 - 2, grid_px, 5), BLACK);
    }
    canvas.stroke_rect(Rect::new(gx, gy, grid_px, grid_px), 6, BLACK);

    let msg_y = gy + grid_px + 54;
    let msg_r = Rect::new(pad, msg_y, w - pad * 2, 92);
    canvas.fill_rounded_rect(msg_r, 20, LIGHT_BG, Some((3, BLACK)));
    fonts.draw_centered(canvas, w / 2, msg_y + 46, &g.nonogram.status_msg, 30.0, true, BLACK, Some(msg_r.w - 40));
}
