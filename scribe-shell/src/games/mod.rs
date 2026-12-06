pub mod board_games;
pub mod word_games;

use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, RULE_GRAY, WHITE};
use crate::font::Fonts;
use crate::input::PenTool;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub use board_games::{ChessState, Game2048State, MinesweeperState, NonogramState, SudokuState};
pub use word_games::{ConnectionsPuzzle, ConnectionsState, CrosswordPuzzle, CrosswordState, WordleState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameKind {
    Wordle,
    Connections,
    Crossword,
    Sudoku,
    Chess,
    Game2048,
    Minesweeper,
    Nonogram,
}

impl GameKind {
    pub fn title(self) -> &'static str {
        match self {
            GameKind::Wordle => "Wordle",
            GameKind::Connections => "Connections",
            GameKind::Crossword => "Mini Crossword",
            GameKind::Sudoku => "Sudoku",
            GameKind::Chess => "Chess",
            GameKind::Game2048 => "2048",
            GameKind::Minesweeper => "Minesweeper",
            GameKind::Nonogram => "Nonogram",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            GameKind::Wordle => "5-Letter Word Puzzle",
            GameKind::Connections => "4x4 Category Groups",
            GameKind::Crossword => "5x5 Daily & AI Minis",
            GameKind::Sudoku => "9x9 Classic + Notes",
            GameKind::Chess => "Full Rules vs AI / 2P",
            GameKind::Game2048 => "Swipe & Merge Tiles",
            GameKind::Minesweeper => "Classic Logic Grid",
            GameKind::Nonogram => "Picross Ink Puzzles",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameStats {
    #[serde(default)]
    pub wordle_played: u32,
    #[serde(default)]
    pub wordle_won: u32,
    #[serde(default)]
    pub wordle_streak: u32,
    #[serde(default)]
    pub wordle_best_streak: u32,
    #[serde(default)]
    pub connections_won: u32,
    #[serde(default)]
    pub crossword_won: u32,
    #[serde(default)]
    pub sudoku_won: u32,
    #[serde(default)]
    pub chess_won: u32,
    #[serde(default)]
    pub best_2048: u32,
    #[serde(default)]
    pub mines_won: u32,
    #[serde(default)]
    pub nonogram_won: u32,
}

#[derive(Debug, Clone)]
pub enum GameAction {
    BackToHub,
    GoHome,
    OpenGame(GameKind),
    RequestAiConnections,
    RequestAiCrossword,
    // Wordle
    WordleKey(char),
    WordleEnter,
    WordleBack,
    WordleNewRandom,
    WordleDaily,
    WordleHint,
    // Connections
    ConnToggle(usize),
    ConnShuffle,
    ConnDeselect,
    ConnSubmit,
    ConnNextPack,
    // Crossword
    CrossCell(usize, usize),
    CrossKey(char),
    CrossBack,
    CrossFlipDir,
    CrossCheck,
    CrossReveal,
    CrossNext,
    // Sudoku
    SudokuCell(usize, usize),
    SudokuDigit(u8),
    SudokuErase,
    SudokuToggleNotes,
    SudokuHint,
    SudokuNew(u8),
    // Chess
    ChessSquare(usize, usize),
    ChessUndo,
    ChessNew,
    ChessCycleMode,
    ChessFlip,
    // 2048
    Move2048(i8, i8),
    Undo2048,
    New2048,
    // Minesweeper
    MineCell(usize, usize),
    MineToggleFlag,
    MineNew(usize),
    // Nonogram
    NonoCell(usize, usize),
    NonoToggleMode,
    NonoClear,
    NonoNext,
    NonoRandom,
}

#[derive(Debug, Clone)]
pub struct GameHit {
    pub rect: Rect,
    pub action: GameAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum GameCommand {
    None,
    Redraw,
    RedrawFull,
    BackToHub,
    GoHome,
    Toast(String),
    StatsChanged,
    AiGenerateConnections,
    AiGenerateCrossword,
}

pub struct GamesState {
    pub active: GameKind,
    pub stats: GameStats,
    pub hits: Vec<GameHit>,
    pub rng_state: u64,
    pub wordle: WordleState,
    pub connections: ConnectionsState,
    pub crossword: CrosswordState,
    pub sudoku: SudokuState,
    pub chess: ChessState,
    pub g2048: Game2048State,
    pub mines: MinesweeperState,
    pub nonogram: NonogramState,
}

impl GamesState {
    pub fn new(stats: GameStats) -> Self {
        let now_seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() ^ (d.subsec_nanos() as u64).rotate_left(17))
            .unwrap_or(0x5EED_CAFE_1234_9876);
        let mut rng = now_seed | 1;
        let wordle = WordleState::new_daily();
        let connections = ConnectionsState::new(0, &mut rng);
        let crossword = CrosswordState::new(0);
        let sudoku = SudokuState::new(1, &mut rng);
        let chess = ChessState::new();
        let g2048 = Game2048State::new(&mut rng);
        let mines = MinesweeperState::new(9, 10);
        let nonogram = NonogramState::new(0);
        Self {
            active: GameKind::Wordle,
            stats,
            hits: Vec::new(),
            rng_state: rng,
            wordle,
            connections,
            crossword,
            sudoku,
            chess,
            g2048,
            mines,
            nonogram,
        }
    }

    #[allow(dead_code)]
    pub fn next_rand(&mut self) -> u64 {
        xorshift64(&mut self.rng_state)
    }

    pub fn draw_hub(&mut self, canvas: &mut Canvas, fonts: &Fonts, w: i32, h: i32) {
        self.hits.clear();
        canvas.clear(WHITE);

        // Top bar
        let hdr_h = 128;
        canvas.fill_rect(Rect::new(0, 0, w, hdr_h), WHITE);
        canvas.fill_rect(Rect::new(0, hdr_h - 4, w, 4), BLACK);
        self.draw_btn(canvas, fonts, Rect::new(34, 24, 180, 78), "< Home", false, GameAction::GoHome);
        fonts.draw_centered(canvas, w / 2, 48, "HERMES ARCADE", 44.0, true, BLACK, Some(w - 500));
        let total_wins = self.stats.wordle_won
            + self.stats.connections_won
            + self.stats.crossword_won
            + self.stats.sudoku_won
            + self.stats.chess_won
            + self.stats.mines_won
            + self.stats.nonogram_won;
        let sub = format!(
            "8 E-Ink Games  ·  Offline Ready  ·  Wordle Streak: {}  ·  Total Wins: {}",
            self.stats.wordle_streak, total_wins
        );
        fonts.draw_centered(canvas, w / 2, 96, &sub, 23.0, false, DARK_GRAY, Some(w - 440));

        // 2x4 sleek game cards
        let games = [
            GameKind::Wordle,
            GameKind::Connections,
            GameKind::Crossword,
            GameKind::Sudoku,
            GameKind::Chess,
            GameKind::Game2048,
            GameKind::Minesweeper,
            GameKind::Nonogram,
        ];

        let cols = 2;
        let pad_x = 76;
        let gap_x = 56;
        let gap_y = 44;
        let card_w = (w - pad_x * 2 - gap_x) / cols;
        let card_h = 468;
        let start_y = hdr_h + 62;

        for (idx, kind) in games.into_iter().enumerate() {
            let r = (idx / 2) as i32;
            let c = (idx % 2) as i32;
            let cx = pad_x + c * (card_w + gap_x);
            let cy = start_y + r * (card_h + gap_y);
            let rect = Rect::new(cx, cy, card_w, card_h);

            let primary = matches!(kind, GameKind::Wordle | GameKind::Chess);
            canvas.fill_rounded_rect(rect, 32, if primary { LIGHT_BG } else { WHITE }, Some((4, BLACK)));

            // Icon box on left
            let icon_box = Rect::new(cx + 38, cy + 72, 236, 236);
            canvas.fill_rounded_rect(icon_box, 36, WHITE, Some((4, BLACK)));
            draw_game_icon(canvas, fonts, icon_box, kind);

            // Text on right
            let tx = icon_box.x + icon_box.w + 42;
            let tw = rect.x + rect.w - tx - 32;
            fonts.draw_text(canvas, tx, cy + 92, kind.title(), 44.0, true, BLACK, Some(tw));
            fonts.draw_text(canvas, tx, cy + 158, kind.subtitle(), 27.0, false, DARK_GRAY, Some(tw));

            // Badge / stat line
            let stat_line = match kind {
                GameKind::Wordle => format!(
                    "Won: {}  ·  Streak: {} (Best {})",
                    self.stats.wordle_won, self.stats.wordle_streak, self.stats.wordle_best_streak
                ),
                GameKind::Connections => format!("Solved: {}  ·  12 Packs + AI", self.stats.connections_won),
                GameKind::Crossword => format!("Solved: {}  ·  8 Minis + AI", self.stats.crossword_won),
                GameKind::Sudoku => format!("Solved: {}  ·  Easy/Med/Hard", self.stats.sudoku_won),
                GameKind::Chess => format!("Wins: {}  ·  AI & 2-Player", self.stats.chess_won),
                GameKind::Game2048 => format!("Best Score: {}", self.stats.best_2048),
                GameKind::Minesweeper => format!("Cleared: {}  ·  9x9 & 12x12", self.stats.mines_won),
                GameKind::Nonogram => format!("Solved: {}  ·  12 Art Grids", self.stats.nonogram_won),
            };
            let pill = Rect::new(tx, cy + 236, tw.min(480), 66);
            canvas.fill_rounded_rect(pill, 16, WHITE, Some((3, BLACK)));
            fonts.draw_text(canvas, pill.x + 20, pill.y + 18, &stat_line, 23.0, true, BLACK, Some(pill.w - 36));

            // Bottom subtle "Tap to Play" bar
            fonts.draw_text(
                canvas,
                cx + 44,
                cy + card_h - 68,
                "Tap to Play  →",
                25.0,
                true,
                DARK_GRAY,
                Some(card_w - 88),
            );

            self.hits.push(GameHit {
                rect,
                action: GameAction::OpenGame(kind),
            });
        }

        // Bottom hint footer
        fonts.draw_centered(
            canvas,
            w / 2,
            h - 72,
            "All 8 games run natively offline on Kindle Scribe  ·  Connections & Crossword also support Hermes AI generation",
            22.0,
            false,
            MID_GRAY,
            Some(w - 120),
        );
    }

    pub fn draw_active(&mut self, canvas: &mut Canvas, fonts: &Fonts, w: i32, h: i32) {
        self.hits.clear();
        canvas.clear(WHITE);
        match self.active {
            GameKind::Wordle => word_games::draw_wordle(self, canvas, fonts, w, h),
            GameKind::Connections => word_games::draw_connections(self, canvas, fonts, w, h),
            GameKind::Crossword => word_games::draw_crossword(self, canvas, fonts, w, h),
            GameKind::Sudoku => board_games::draw_sudoku(self, canvas, fonts, w, h),
            GameKind::Chess => board_games::draw_chess(self, canvas, fonts, w, h),
            GameKind::Game2048 => board_games::draw_2048(self, canvas, fonts, w, h),
            GameKind::Minesweeper => board_games::draw_minesweeper(self, canvas, fonts, w, h),
            GameKind::Nonogram => board_games::draw_nonogram(self, canvas, fonts, w, h),
        }
    }

    pub fn handle_tap(&mut self, x: i32, y: i32, tool: Option<PenTool>) -> GameCommand {
        let hit = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).cloned();
        let Some(hit) = hit else {
            return GameCommand::None;
        };
        match hit.action {
            GameAction::BackToHub => GameCommand::BackToHub,
            GameAction::GoHome => GameCommand::GoHome,
            GameAction::OpenGame(kind) => {
                self.active = kind;
                GameCommand::RedrawFull
            }
            GameAction::RequestAiConnections => GameCommand::AiGenerateConnections,
            GameAction::RequestAiCrossword => GameCommand::AiGenerateCrossword,
            // Wordle
            GameAction::WordleKey(ch) => word_games::wordle_key(self, ch),
            GameAction::WordleEnter => word_games::wordle_enter(self),
            GameAction::WordleBack => word_games::wordle_back(self),
            GameAction::WordleNewRandom => word_games::wordle_new_random(self),
            GameAction::WordleDaily => word_games::wordle_daily(self),
            GameAction::WordleHint => word_games::wordle_hint(self),
            // Connections
            GameAction::ConnToggle(idx) => word_games::conn_toggle(self, idx),
            GameAction::ConnShuffle => word_games::conn_shuffle(self),
            GameAction::ConnDeselect => word_games::conn_deselect(self),
            GameAction::ConnSubmit => word_games::conn_submit(self),
            GameAction::ConnNextPack => word_games::conn_next_pack(self),
            // Crossword
            GameAction::CrossCell(r, c) => word_games::cross_select(self, r, c),
            GameAction::CrossKey(ch) => word_games::cross_key(self, ch),
            GameAction::CrossBack => word_games::cross_back(self),
            GameAction::CrossFlipDir => word_games::cross_flip_dir(self),
            GameAction::CrossCheck => word_games::cross_check(self),
            GameAction::CrossReveal => word_games::cross_reveal(self),
            GameAction::CrossNext => word_games::cross_next(self),
            // Sudoku
            GameAction::SudokuCell(r, c) => board_games::sudoku_select(self, r, c),
            GameAction::SudokuDigit(d) => board_games::sudoku_digit(self, d),
            GameAction::SudokuErase => board_games::sudoku_erase(self),
            GameAction::SudokuToggleNotes => board_games::sudoku_toggle_notes(self),
            GameAction::SudokuHint => board_games::sudoku_hint(self),
            GameAction::SudokuNew(diff) => board_games::sudoku_new(self, diff),
            // Chess
            GameAction::ChessSquare(r, c) => board_games::chess_tap(self, r, c),
            GameAction::ChessUndo => board_games::chess_undo(self),
            GameAction::ChessNew => board_games::chess_new(self),
            GameAction::ChessCycleMode => board_games::chess_cycle_mode(self),
            GameAction::ChessFlip => board_games::chess_flip(self),
            // 2048
            GameAction::Move2048(dr, dc) => board_games::move_2048(self, dr, dc),
            GameAction::Undo2048 => board_games::undo_2048(self),
            GameAction::New2048 => board_games::new_2048(self),
            // Minesweeper
            GameAction::MineCell(r, c) => {
                let force_flag = matches!(tool, Some(PenTool::Eraser));
                board_games::mine_tap(self, r, c, force_flag)
            }
            GameAction::MineToggleFlag => board_games::mine_toggle_flag(self),
            GameAction::MineNew(sz) => board_games::mine_new(self, sz),
            // Nonogram
            GameAction::NonoCell(r, c) => board_games::nono_tap(self, r, c, tool),
            GameAction::NonoToggleMode => board_games::nono_toggle_mode(self),
            GameAction::NonoClear => board_games::nono_clear(self),
            GameAction::NonoNext => board_games::nono_next(self),
            GameAction::NonoRandom => board_games::nono_random(self),
        }
    }

    pub fn handle_swipe(&mut self, dx: i32, dy: i32) -> GameCommand {
        if self.active == GameKind::Game2048 {
            if dx.abs() < 40 && dy.abs() < 40 {
                return GameCommand::None;
            }
            if dx.abs() >= dy.abs() {
                if dx > 0 {
                    board_games::move_2048(self, 0, 1)
                } else {
                    board_games::move_2048(self, 0, -1)
                }
            } else if dy > 0 {
                board_games::move_2048(self, 1, 0)
            } else {
                board_games::move_2048(self, -1, 0)
            }
        } else {
            GameCommand::None
        }
    }

    pub fn draw_header(
        &mut self,
        canvas: &mut Canvas,
        fonts: &Fonts,
        w: i32,
        title: &str,
        subtitle: &str,
        right_btn: Option<(&str, GameAction)>,
    ) -> i32 {
        let h = 128;
        canvas.fill_rect(Rect::new(0, 0, w, h), WHITE);
        canvas.fill_rect(Rect::new(0, h - 4, w, 4), BLACK);
        self.draw_btn(canvas, fonts, Rect::new(28, 24, 194, 78), "< Games", false, GameAction::BackToHub);
        fonts.draw_centered(canvas, w / 2, 46, title, 40.0, true, BLACK, Some(w - 520));
        fonts.draw_centered(canvas, w / 2, 92, subtitle, 23.0, false, DARK_GRAY, Some(w - 520));
        if let Some((lbl, act)) = right_btn {
            self.draw_btn(canvas, fonts, Rect::new(w - 252, 24, 224, 78), lbl, true, act);
        }
        h
    }

    pub fn draw_btn(
        &mut self,
        canvas: &mut Canvas,
        fonts: &Fonts,
        rect: Rect,
        label: &str,
        filled: bool,
        action: GameAction,
    ) {
        let (bg, fg) = if filled { (BLACK, WHITE) } else { (WHITE, BLACK) };
        canvas.fill_rounded_rect(rect, 16, bg, Some((3, BLACK)));
        let sz = if rect.h >= 72 { 27.0 } else { 24.0 };
        fonts.draw_centered(
            canvas,
            rect.x + rect.w / 2,
            rect.y + rect.h / 2,
            label,
            sz,
            true,
            fg,
            Some(rect.w - 16),
        );
        self.hits.push(GameHit { rect, action });
    }
}

pub fn xorshift64(state: &mut u64) -> u64 {
    let mut x = if *state == 0 { 0x9E37_79B9_7F4A_7C15 } else { *state };
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

pub fn daily_day_number() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(20400)
}

fn draw_game_icon(canvas: &mut Canvas, fonts: &Fonts, r: Rect, kind: GameKind) {
    let cx = r.x + r.w / 2;
    let cy = r.y + r.h / 2;
    match kind {
        GameKind::Wordle => {
            // 3x2 iconic shaded letter tiles
            let tiles = [
                ('W', BLACK, WHITE),
                ('O', RULE_GRAY, BLACK),
                ('R', WHITE, BLACK),
                ('D', BLACK, WHITE),
                ('L', BLACK, WHITE),
                ('E', BLACK, WHITE),
            ];
            let sz = 54;
            let gap = 10;
            let sx = cx - (sz * 3 + gap * 2) / 2;
            let sy = cy - (sz * 2 + gap) / 2;
            for (i, (ch, bg, fg)) in tiles.into_iter().enumerate() {
                let tx = sx + (i as i32 % 3) * (sz + gap);
                let ty = sy + (i as i32 / 3) * (sz + gap);
                let tr = Rect::new(tx, ty, sz, sz);
                canvas.fill_rounded_rect(tr, 8, bg, Some((3, BLACK)));
                fonts.draw_centered(canvas, tx + sz / 2, ty + sz / 2, &ch.to_string(), 30.0, true, fg, Some(sz));
            }
        }
        GameKind::Connections => {
            // 4 stacked category bars
            let shades = [WHITE, LIGHT_BG, RULE_GRAY, BLACK];
            for (i, bg) in shades.into_iter().enumerate() {
                let br = Rect::new(r.x + 28, r.y + 34 + i as i32 * 44, r.w - 56, 34);
                canvas.fill_rounded_rect(br, 10, bg, Some((3, BLACK)));
            }
        }
        GameKind::Crossword => {
            // 3x3 mini crossword grid with black square + letters
            let sz = 54;
            let sx = cx - (sz * 3) / 2;
            let sy = cy - (sz * 3) / 2;
            let pat = [
                ['#', 'A', 'I'],
                ['I', 'N', 'K'],
                ['O', 'S', '#'],
            ];
            for rr in 0..3 {
                for cc in 0..3 {
                    let tr = Rect::new(sx + cc as i32 * sz, sy + rr as i32 * sz, sz, sz);
                    if pat[rr][cc] == '#' {
                        canvas.fill_rect(tr, BLACK);
                    } else {
                        canvas.fill_rect(tr, WHITE);
                        canvas.stroke_rect(tr, 3, BLACK);
                        fonts.draw_centered(
                            canvas,
                            tr.x + sz / 2,
                            tr.y + sz / 2,
                            &pat[rr][cc].to_string(),
                            28.0,
                            true,
                            BLACK,
                            Some(sz),
                        );
                    }
                }
            }
        }
        GameKind::Sudoku => {
            let sz = 54;
            let sx = cx - (sz * 3) / 2;
            let sy = cy - (sz * 3) / 2;
            let nums = [
                ["9", "", "2"],
                ["", "5", ""],
                ["4", "", "7"],
            ];
            for rr in 0..3 {
                for cc in 0..3 {
                    let tr = Rect::new(sx + cc as i32 * sz, sy + rr as i32 * sz, sz, sz);
                    canvas.fill_rect(tr, WHITE);
                    canvas.stroke_rect(tr, 2, DARK_GRAY);
                    if !nums[rr][cc].is_empty() {
                        fonts.draw_centered(canvas, tr.x + sz / 2, tr.y + sz / 2, nums[rr][cc], 28.0, true, BLACK, Some(sz));
                    }
                }
            }
            canvas.stroke_rect(Rect::new(sx, sy, sz * 3, sz * 3), 5, BLACK);
        }
        GameKind::Chess => {
            // 2x2 board + bold Knight glyph
            let half = 78;
            let bx = cx - half;
            let by = cy - half;
            canvas.fill_rect(Rect::new(bx, by, half, half), WHITE);
            canvas.fill_rect(Rect::new(bx + half, by, half, half), RULE_GRAY);
            canvas.fill_rect(Rect::new(bx, by + half, half, half), RULE_GRAY);
            canvas.fill_rect(Rect::new(bx + half, by + half, half, half), WHITE);
            canvas.stroke_rect(Rect::new(bx, by, half * 2, half * 2), 4, BLACK);
            fonts.draw_centered(canvas, cx, cy, "♞", 116.0, false, BLACK, Some(150));
        }
        GameKind::Game2048 => {
            let box_r = Rect::new(cx - 78, cy - 78, 156, 156);
            canvas.fill_rounded_rect(box_r, 22, BLACK, None);
            fonts.draw_centered(canvas, cx, cy, "2048", 48.0, true, WHITE, Some(148));
        }
        GameKind::Minesweeper => {
            // Classic stylized mine star + flag badge
            canvas.fill_circle(cx, cy, 42, BLACK);
            canvas.draw_thick_line(cx - 64, cy, cx + 64, cy, 10, BLACK);
            canvas.draw_thick_line(cx, cy - 64, cx, cy + 64, 10, BLACK);
            canvas.draw_thick_line(cx - 46, cy - 46, cx + 46, cy + 46, 9, BLACK);
            canvas.draw_thick_line(cx + 46, cy - 46, cx - 46, cy + 46, 9, BLACK);
            canvas.fill_circle(cx - 14, cy - 14, 11, WHITE);
        }
        GameKind::Nonogram => {
            // Cute 5x5 pixel heart!
            let sz = 28;
            let sx = cx - (sz * 5) / 2;
            let sy = cy - (sz * 5) / 2;
            let heart = [
                [0, 1, 0, 1, 0],
                [1, 1, 1, 1, 1],
                [1, 1, 1, 1, 1],
                [0, 1, 1, 1, 0],
                [0, 0, 1, 0, 0],
            ];
            for rr in 0..5 {
                for cc in 0..5 {
                    let tr = Rect::new(sx + cc as i32 * sz, sy + rr as i32 * sz, sz, sz);
                    canvas.fill_rect(tr, if heart[rr][cc] == 1 { BLACK } else { LIGHT_BG });
                    canvas.stroke_rect(tr, 2, WHITE);
                }
            }
            canvas.stroke_rect(Rect::new(sx, sy, sz * 5, sz * 5), 3, BLACK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::word_games::{score_wordle_guess, TileMark};

    #[test]
    fn wordle_duplicate_letter_scoring() {
        // Target = SHORE, Guess = EERIE -> E at pos 4 is Exact, earlier E's are Absent (only 1 E in SHORE), R at pos 2 is Present
        let marks = score_wordle_guess(b"EERIE", b"SHORE");
        assert_eq!(marks, [TileMark::Absent, TileMark::Absent, TileMark::Present, TileMark::Absent, TileMark::Exact]);
    }

    #[test]
    fn sudoku_generator_produces_valid_solution() {
        let mut rng = 0x1234_5678_9ABC_DEF1u64;
        let s = SudokuState::new(1, &mut rng);
        for r in 0..9 {
            let mut seen = [false; 10];
            for c in 0..9 {
                let d = s.solution[r][c] as usize;
                assert!((1..=9).contains(&d) && !seen[d]);
                seen[d] = true;
            }
        }
    }

    #[test]
    fn chess_initial_position_has_20_legal_moves() {
        let pos = board_games::ChessPos::initial();
        assert_eq!(pos.legal_moves().len(), 20);
        assert!(!pos.in_check(board_games::ChessColor::White));
    }

    #[test]
    fn game2048_merges_once_per_pair() {
        let mut g = GamesState::new(GameStats::default());
        g.g2048.grid = [[2, 2, 2, 2], [0; 4], [0; 4], [0; 4]];
        board_games::move_2048(&mut g, 0, -1);
        assert_eq!(g.g2048.grid[0][0], 4);
        assert_eq!(g.g2048.grid[0][1], 4);
        assert_eq!(g.g2048.score, 8);
    }

    #[test]
    fn minesweeper_first_tap_is_always_safe() {
        let mut g = GamesState::new(GameStats::default());
        board_games::mine_tap(&mut g, 4, 4, false);
        assert!(!g.mines.lost);
        assert!(g.mines.revealed[4 * 9 + 4]);
    }

    #[test]
    fn nonogram_heart_solves_when_target_filled() {
        let mut g = GamesState::new(GameStats::default());
        let target = g.nonogram.puzzle.target.clone();
        let sz = g.nonogram.puzzle.size;
        for r in 0..sz {
            for c in 0..sz {
                if target[r * sz + c] {
                    board_games::nono_tap(&mut g, r, c, None);
                }
            }
        }
        assert!(g.nonogram.solved);
    }
}
