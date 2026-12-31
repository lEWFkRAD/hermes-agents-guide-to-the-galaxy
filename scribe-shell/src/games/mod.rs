pub mod board_games;
pub mod card_games;
pub mod letter_games;
pub mod table_games;
pub mod word_games;

use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, RULE_GRAY, WHITE};
use crate::font::Fonts;
use crate::input::PenTool;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub use board_games::{ChessState, Game2048State, MinesweeperState, NonogramState, SudokuState};
pub use card_games::{Place, Solitaire};
pub use letter_games::{Bee, Hangman, WordSearch};
pub use table_games::{Battleship, Checkers, Dots, Reversi};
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
    Solitaire,
    WordSearch,
    Hangman,
    SpellingBee,
    Checkers,
    Reversi,
    Dots,
    Battleship,
}

/// In the order of the hub: words, then boards, then the rest.
pub const GAMES: [GameKind; 16] = [
    GameKind::Wordle,
    GameKind::Connections,
    GameKind::Crossword,
    GameKind::SpellingBee,
    GameKind::WordSearch,
    GameKind::Hangman,
    GameKind::Chess,
    GameKind::Checkers,
    GameKind::Reversi,
    GameKind::Dots,
    GameKind::Battleship,
    GameKind::Solitaire,
    GameKind::Sudoku,
    GameKind::Nonogram,
    GameKind::Minesweeper,
    GameKind::Game2048,
];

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
            GameKind::Solitaire => "Solitaire",
            GameKind::WordSearch => "Word Search",
            GameKind::Hangman => "Hangman",
            GameKind::SpellingBee => "Spelling Bee",
            GameKind::Checkers => "Checkers",
            GameKind::Reversi => "Reversi",
            GameKind::Dots => "Dots and Boxes",
            GameKind::Battleship => "Battleship",
        }
    }
}

/// What the keys of the newer games do. The game on the screen decides what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    New,
    Undo,
    Hint,
    Level,
    Mode,
    Size,
    Shuffle,
    /// Your own topic, made by Modesty.
    Topic,
    Cell(usize),
    Pile(Place, usize),
    Letter(char),
    Length(usize),
    Back,
    Enter,
    Yes,
    No,
    /// Lets the game finish what is left.
    Auto,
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
    /// The last daily word that was counted, so playing it again adds nothing.
    #[serde(default)]
    pub wordle_daily_done: u64,
    /// Where to go on after a restart: the puzzle after the last solved one.
    #[serde(default)]
    pub connections_next: usize,
    #[serde(default)]
    pub crossword_next: usize,
    #[serde(default)]
    pub nonogram_next: usize,
    #[serde(default)]
    pub solitaire_won: u32,
    #[serde(default)]
    pub wordsearch_won: u32,
    #[serde(default)]
    pub search_next: usize,
    #[serde(default)]
    pub hangman_won: u32,
    #[serde(default)]
    pub bee_next: usize,
    #[serde(default)]
    pub bee_best: u32,
    #[serde(default)]
    pub bee_genius: u32,
    #[serde(default)]
    pub bee_queen: u32,
    #[serde(default)]
    pub checkers_won: u32,
    #[serde(default)]
    pub reversi_won: u32,
    #[serde(default)]
    pub dots_won: u32,
    #[serde(default)]
    pub ships_won: u32,
    /// Drawings that Modesty recognised, and in how few seconds.
    #[serde(default)]
    pub drawings_guessed: u32,
    #[serde(default)]
    pub drawing_fastest: u32,
}

impl GameStats {
    fn won(&self) -> u32 {
        [
            self.wordle_won, self.connections_won, self.crossword_won, self.sudoku_won, self.chess_won, self.mines_won, self.nonogram_won, self.solitaire_won,
            self.wordsearch_won, self.hangman_won, self.bee_genius, self.checkers_won, self.reversi_won, self.dots_won, self.ships_won, self.drawings_guessed,
        ]
        .iter()
        .sum()
    }
}

#[derive(Debug, Clone)]
pub enum GameAction {
    BackToHub,
    GoHome,
    OpenGame(GameKind),
    OpenStory,
    OpenGuess,
    Play(Act),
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
    ChessReply,
    /// The player's move is shown first, then the other side makes its own.
    Reply,
    OpenStory,
    OpenGuess,
    AskTopic,
    AiGenerateConnections,
    AiGenerateCrossword,
}

pub struct GamesState {
    pub active: GameKind,
    pub stats: GameStats,
    pub hits: Vec<GameHit>,
    pub rng_state: u64,
    pub wordle: WordleState,
    /// Today's word, kept while an extra round is played.
    pub wordle_today: Option<WordleState>,
    pub connections: ConnectionsState,
    pub crossword: CrosswordState,
    pub sudoku: SudokuState,
    pub chess: ChessState,
    pub g2048: Game2048State,
    pub mines: MinesweeperState,
    pub nonogram: NonogramState,
    pub solitaire: Solitaire,
    pub search: WordSearch,
    pub hangman: Hangman,
    pub bee: Bee,
    pub checkers: Checkers,
    pub reversi: Reversi,
    pub dots: Dots,
    pub ships: Battleship,
}

impl GamesState {
    pub fn new(stats: GameStats) -> Self {
        let now_seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() ^ (d.subsec_nanos() as u64).rotate_left(17))
            .unwrap_or(0x5EED_CAFE_1234_9876);
        let mut rng = now_seed | 1;
        let wordle = WordleState::new_daily();
        let connections = ConnectionsState::new(stats.connections_next, &mut rng);
        let crossword = CrosswordState::new(stats.crossword_next);
        let sudoku = SudokuState::new(1, &mut rng);
        let chess = ChessState::new();
        let g2048 = Game2048State::new(&mut rng);
        let mines = MinesweeperState::new(9, 10);
        let nonogram = NonogramState::new(stats.nonogram_next);
        let solitaire = Solitaire::new(1, &mut rng);
        let search = WordSearch::on_topic(stats.search_next, 0, &mut rng);
        let hangman = Hangman::new(false, &mut rng);
        let bee = Bee::new(stats.bee_next);
        let ships = Battleship::new(1, &mut rng);
        Self {
            active: GameKind::Wordle,
            stats,
            hits: Vec::new(),
            rng_state: rng,
            wordle,
            wordle_today: None,
            connections,
            crossword,
            sudoku,
            chess,
            g2048,
            mines,
            nonogram,
            solitaire,
            search,
            hangman,
            bee,
            checkers: Checkers::new(1, false),
            reversi: Reversi::new(1, false),
            dots: Dots::new(5, 1, false),
            ships,
        }
    }

    /// For the simulator: the same boards on every run.
    pub fn reseed(&mut self, seed: u64) {
        let mut rng = seed.max(1);
        self.connections = ConnectionsState::new(0, &mut rng);
        self.sudoku = SudokuState::new(1, &mut rng);
        self.g2048 = Game2048State::new(&mut rng);
        self.solitaire = Solitaire::new(1, &mut rng);
        self.search = WordSearch::on_topic(self.stats.search_next, 0, &mut rng);
        self.hangman = Hangman::new(false, &mut rng);
        self.ships = Battleship::new(1, &mut rng);
        self.rng_state = rng;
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
        let sub = format!("18 games  ·  Wordle streak: {}  ·  Won in all: {}", self.stats.wordle_streak, self.stats.won());
        fonts.draw_centered(canvas, w / 2, 96, &sub, 23.0, false, DARK_GRAY, Some(w - 440));

        // The two that Modesty plays with you stand on top.
        let (edge, gap) = (56, 28);
        let card_w = (w - edge * 2 - gap * 3) / 4;
        let top = hdr_h + 36;
        let story = Rect::new(edge, top, card_w * 5 / 2 + gap, 372);
        canvas.fill_rounded_rect(story, 30, WHITE, Some((5, BLACK)));
        draw_book_icon(canvas, story.x + 196, story.y + story.h / 2);
        let (tx, tw) = (story.x + 384, story.w - 410);
        fonts.draw_book(canvas, tx, story.y + 66, "Story Adventure", 80.0, crate::font::BOOK_BOLD, BLACK);
        for (i, line) in fonts.wrap_lines("Modesty tells a story with pictures. You decide what happens: choose, write or draw.", 34.0, false, tw).iter().take(3).enumerate() {
            fonts.draw_text(canvas, tx, story.y + 182 + i as i32 * 46, line, 34.0, false, BLACK, Some(tw));
        }
        self.hits.push(GameHit { rect: story, action: GameAction::OpenStory });
        let guess = Rect::new(story.x + story.w + gap, top, w - edge - gap - story.x - story.w, story.h);
        canvas.fill_rounded_rect(guess, 30, WHITE, Some((5, BLACK)));
        draw_pencil_icon(canvas, guess.x + guess.w / 2, guess.y + 122);
        fonts.draw_centered(canvas, guess.x + guess.w / 2, guess.y + 262, "Draw and Guess", 52.0, true, BLACK, Some(guess.w - 40));
        fonts.draw_centered(canvas, guess.x + guess.w / 2, guess.y + 318, "You draw, Modesty guesses", 31.0, false, BLACK, Some(guess.w - 40));
        self.hits.push(GameHit { rect: guess, action: GameAction::OpenGuess });

        let start = top + story.h + gap;
        let card_h = (h - start - 40 - gap * 3) / 4;
        let s = self.stats.clone();
        for (i, kind) in GAMES.into_iter().enumerate() {
            let (r, c) = ((i / 4) as i32, (i % 4) as i32);
            let rect = Rect::new(edge + c * (card_w + gap), start + r * (card_h + gap), card_w, card_h);
            canvas.fill_rounded_rect(rect, 26, WHITE, Some((3, BLACK)));
            let middle = rect.x + rect.w / 2;
            draw_game_icon(canvas, fonts, Rect::new(middle - 118, rect.y + 34, 236, 236), kind);
            fonts.draw_centered(canvas, middle, rect.y + card_h - 126, kind.title(), 44.0, true, BLACK, Some(rect.w - 30));
            let line = match kind {
                GameKind::Wordle => format!("Won: {}  ·  Streak: {}", s.wordle_won, s.wordle_streak),
                GameKind::Connections => format!("Solved: {}", s.connections_won),
                GameKind::Crossword => format!("Solved: {}", s.crossword_won),
                GameKind::Sudoku => format!("Solved: {}", s.sudoku_won),
                GameKind::Chess => format!("Won: {}", s.chess_won),
                GameKind::Game2048 => format!("Best: {}", s.best_2048),
                GameKind::Minesweeper => format!("Cleared: {}", s.mines_won),
                GameKind::Nonogram => format!("Solved: {}", s.nonogram_won),
                GameKind::Solitaire => format!("Won: {}", s.solitaire_won),
                GameKind::WordSearch => format!("Solved: {}", s.wordsearch_won),
                GameKind::Hangman => format!("Won: {}", s.hangman_won),
                GameKind::SpellingBee => format!("Best: {} points", s.bee_best),
                GameKind::Checkers => format!("Won: {}", s.checkers_won),
                GameKind::Reversi => format!("Won: {}", s.reversi_won),
                GameKind::Dots => format!("Won: {}", s.dots_won),
                GameKind::Battleship => format!("Won: {}", s.ships_won),
            };
            fonts.draw_centered(canvas, middle, rect.y + card_h - 66, &line, 30.0, false, DARK_GRAY, Some(rect.w - 30));
            self.hits.push(GameHit { rect, action: GameAction::OpenGame(kind) });
        }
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
            GameKind::Solitaire => card_games::draw_solitaire(self, canvas, fonts, w, h),
            GameKind::WordSearch => letter_games::draw_search(self, canvas, fonts, w, h),
            GameKind::Hangman => letter_games::draw_hangman(self, canvas, fonts, w, h),
            GameKind::SpellingBee => letter_games::draw_bee(self, canvas, fonts, w, h),
            GameKind::Checkers => table_games::draw_checkers(self, canvas, fonts, w, h),
            GameKind::Reversi => table_games::draw_reversi(self, canvas, fonts, w, h),
            GameKind::Dots => table_games::draw_dots(self, canvas, fonts, w, h),
            GameKind::Battleship => table_games::draw_battleship(self, canvas, fonts, w, h),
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
                if kind == GameKind::Wordle && self.wordle.is_daily && self.wordle.daily_id != daily_day_number() {
                    self.wordle = WordleState::new_daily();
                }
                GameCommand::RedrawFull
            }
            GameAction::OpenStory => GameCommand::OpenStory,
            GameAction::OpenGuess => GameCommand::OpenGuess,
            GameAction::Play(act) => match self.active {
                GameKind::Solitaire => card_games::act(self, act),
                kind @ (GameKind::WordSearch | GameKind::Hangman | GameKind::SpellingBee) => letter_games::act(self, kind, act),
                kind => table_games::act(self, kind, act),
            },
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

    /// A row of keys of the same width, in the middle.
    pub fn draw_keys(&mut self, canvas: &mut Canvas, fonts: &Fonts, w: i32, y: i32, keys: &[(&str, bool, Act)]) {
        let (wide, gap) = (404.min((w - 120) / keys.len().max(1) as i32 - 24), 24);
        let x = (w - keys.len() as i32 * (wide + gap) + gap) / 2;
        for (i, &(label, filled, act)) in keys.iter().enumerate() {
            self.draw_btn(canvas, fonts, Rect::new(x + i as i32 * (wide + gap), y, wide, 80), label, filled, GameAction::Play(act));
        }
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

/// Days since 1970 by the clock on the wall, so the daily word changes at midnight here.
pub fn daily_day_number() -> u64 {
    // SAFETY: `time` accepts a null pointer and `localtime_r` writes only into `tm`.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        ((t as i64 + tm.tm_gmtoff as i64) / 86_400).max(0) as u64
    }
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
        GameKind::Solitaire => {
            for (dx, dy, face) in [(-40, -14, "K"), (34, 14, "A")] {
                let card = Rect::new(cx + dx - 58, cy + dy - 80, 116, 160);
                canvas.fill_rounded_rect(card, 14, WHITE, Some((5, BLACK)));
                fonts.draw_text(canvas, card.x + 12, card.y + 4, face, 38.0, true, BLACK, None);
                fonts.draw_centered(canvas, card.x + 58, card.y + 98, if face == "A" { "♠" } else { "♡" }, 84.0, false, BLACK, None);
            }
        }
        GameKind::WordSearch => {
            for (i, ch) in "TINKRAEPDLNO".chars().enumerate() {
                fonts.draw_centered(canvas, cx - 84 + (i as i32 % 4) * 56, cy - 58 + (i as i32 / 4) * 58, &ch.to_string(), 42.0, true, BLACK, None);
            }
            let ring = Rect::new(cx - 58, cy - 88, 172, 60);
            canvas.fill_rounded_rect(ring, 30, WHITE, Some((6, BLACK)));
            for (i, ch) in "INK".chars().enumerate() {
                fonts.draw_centered(canvas, cx - 28 + i as i32 * 56, cy - 58, &ch.to_string(), 42.0, true, BLACK, None);
            }
        }
        GameKind::Hangman => {
            for (a, b, thick) in [((-80, 90), (30, 90), 10), ((-50, 90), (-50, -90), 10), ((-50, -90), (50, -90), 10), ((50, -90), (50, -58), 6), ((50, 2), (50, 48), 8), ((50, 14), (24, 38), 8), ((50, 14), (76, 38), 8)] {
                canvas.draw_thick_line(cx + a.0, cy + a.1, cx + b.0, cy + b.1, thick, BLACK);
            }
            canvas.fill_circle(cx + 50, cy - 28, 30, BLACK);
            canvas.fill_circle(cx + 50, cy - 28, 23, WHITE);
            fonts.draw_centered(canvas, cx + 66, cy + 88, "_ _", 40.0, true, BLACK, None);
        }
        GameKind::SpellingBee => {
            for (i, ch) in "BSPELIN".chars().enumerate() {
                let (sin, cos) = (i as f32 * 60.0 - 90.0).to_radians().sin_cos();
                let far = if i == 0 { 0.0 } else { 68.0 };
                let (x, y) = (cx + (cos * far) as i32, cy + (sin * far) as i32);
                letter_games::draw_hex(canvas, x, y, 38.0, BLACK);
                if i > 0 {
                    letter_games::draw_hex(canvas, x, y, 33.0, WHITE);
                }
                fonts.draw_centered(canvas, x, y, &ch.to_string(), 32.0, true, if i == 0 { WHITE } else { BLACK }, None);
            }
        }
        GameKind::Checkers => {
            for i in 0..9 {
                let at = Rect::new(cx - 81 + i % 3 * 54, cy - 81 + i / 3 * 54, 54, 54);
                canvas.fill_rect(at, if i % 2 == 0 { RULE_GRAY } else { WHITE });
                if i == 0 || i == 6 || i == 8 {
                    canvas.fill_circle(at.x + 27, at.y + 27, 21, BLACK);
                    if i == 0 {
                        canvas.fill_circle(at.x + 27, at.y + 27, 17, WHITE);
                    }
                }
            }
            canvas.stroke_rect(Rect::new(cx - 84, cy - 84, 168, 168), 5, BLACK);
        }
        GameKind::Reversi => {
            canvas.stroke_rect(Rect::new(cx - 84, cy - 84, 168, 168), 5, BLACK);
            canvas.fill_rect(Rect::new(cx - 1, cy - 84, 3, 168), DARK_GRAY);
            canvas.fill_rect(Rect::new(cx - 84, cy - 1, 168, 3), DARK_GRAY);
            for (dx, dy, white) in [(-42, -42, true), (42, -42, false), (-42, 42, false), (42, 42, true)] {
                canvas.fill_circle(cx + dx, cy + dy, 34, BLACK);
                if white {
                    canvas.fill_circle(cx + dx, cy + dy, 30, WHITE);
                }
            }
        }
        GameKind::Dots => {
            let at = |i: i32| cx - 78 + i * 52;
            let up = |i: i32| cy - 78 + i * 52;
            canvas.fill_rect(Rect::new(at(1), up(1), 52, 52), RULE_GRAY);
            for (a, b, c, d) in [(1, 1, 2, 1), (1, 1, 1, 2), (2, 1, 2, 2), (1, 2, 2, 2), (0, 0, 1, 0), (2, 0, 3, 0), (3, 1, 3, 2), (0, 2, 0, 3), (1, 3, 2, 3)] {
                canvas.draw_thick_line(at(a), up(b), at(c), up(d), 8, BLACK);
            }
            for i in 0..16 {
                canvas.fill_circle(at(i % 4), up(i / 4), 11, BLACK);
            }
        }
        GameKind::Battleship => {
            canvas.fill_poly(&[(cx - 104, cy + 20), (cx + 108, cy + 8), (cx + 80, cy + 62), (cx - 84, cy + 62)], BLACK);
            canvas.fill_rect(Rect::new(cx - 50, cy - 16, 92, 38), BLACK);
            canvas.fill_rect(Rect::new(cx - 26, cy - 46, 48, 34), BLACK);
            canvas.draw_thick_line(cx - 2, cy - 46, cx - 2, cy - 92, 6, BLACK);
            canvas.draw_thick_line(cx + 40, cy - 4, cx + 94, cy - 26, 9, BLACK);
            canvas.draw_thick_line(cx - 48, cy - 4, cx - 98, cy - 20, 9, BLACK);
            for i in 0..5 {
                canvas.draw_thick_line(cx - 110 + i * 46, cy + 86, cx - 88 + i * 46, cy + 76, 6, DARK_GRAY);
                canvas.draw_thick_line(cx - 88 + i * 46, cy + 76, cx - 64 + i * 46, cy + 86, 6, DARK_GRAY);
            }
        }
    }
}

/// An open book with a path that forks across its pages.
fn draw_book_icon(canvas: &mut Canvas, cx: i32, cy: i32) {
    let page = |side: i32, grow: i32| {
        let mut points = vec![(cx, cy - 84 - grow)];
        points.extend((0..=12).map(|k| (cx + side * (k * 136 / 12 + if k == 12 { grow } else { 0 }), cy - 84 - grow - ((k as f32 / 12.0 * std::f32::consts::PI).sin() * 30.0) as i32)));
        points.extend((0..=12).rev().map(|k| (cx + side * (k * 136 / 12 + if k == 12 { grow } else { 0 }), cy + 92 + grow - ((k as f32 / 12.0 * std::f32::consts::PI).sin() * 30.0) as i32)));
        points
    };
    for side in [-1, 1] {
        canvas.fill_poly(&page(side, 7), BLACK);
        canvas.fill_poly(&page(side, 0), WHITE);
    }
    canvas.fill_rect(Rect::new(cx - 4, cy - 90, 8, 188), BLACK);
    for k in 0..4 {
        canvas.draw_thick_line(cx - 112, cy - 62 + k * 34, cx - 28, cy - 74 + k * 34, 6, MID_GRAY);
    }
    // The way: from the foot of the page up to a fork, one arm to a star.
    let fork = (cx + 66, cy + 4);
    for (a, b) in [((cx + 66, cy + 58), fork), (fork, (cx + 34, cy - 42)), (fork, (cx + 100, cy - 38))] {
        canvas.draw_thick_line(a.0, a.1, b.0, b.1, 9, BLACK);
    }
    canvas.fill_circle(cx + 34, cy - 50, 12, BLACK);
    let star: Vec<(i32, i32)> = (0..10).map(|k| (k as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2, if k % 2 == 0 { 26.0 } else { 11.0 })).map(|(a, r)| (cx + 102 + (a.cos() * r) as i32, cy - 58 + (a.sin() * r) as i32)).collect();
    canvas.fill_poly(&star, BLACK);
}

/// A pencil at the end of the line it draws.
fn draw_pencil_icon(canvas: &mut Canvas, cx: i32, cy: i32) {
    let line: Vec<(i32, i32)> = (0..=40).map(|k| (cx - 190 + k * 5, cy + 48 - ((k as f32 / 40.0 * 3.0 * std::f32::consts::PI).sin() * 34.0 * (1.0 - k as f32 / 90.0)) as i32)).collect();
    for p in line.windows(2) {
        canvas.draw_thick_line(p[0].0, p[0].1, p[1].0, p[1].1, 9, BLACK);
    }
    let (tx, ty) = line[40];
    let at = |along: i32, side: i32| (tx + (along * 82 + side * 57) / 100, ty + (side * 82 - along * 57) / 100);
    canvas.fill_poly(&[at(0, 0), at(48, -25), at(196, -25), at(196, 25), at(48, 25)], BLACK);
    canvas.fill_poly(&[at(24, -5), at(50, -17), at(50, 17), at(24, 5)], WHITE);
    canvas.fill_poly(&[at(58, -17), at(160, -17), at(160, 17), at(58, 17)], WHITE);
    canvas.fill_poly(&[at(58, -5), at(160, -5), at(160, 5), at(58, 5)], DARK_GRAY);
    canvas.fill_poly(&[at(170, -17), at(188, -17), at(188, 17), at(170, 17)], MID_GRAY);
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

    fn new_game() -> GamesState {
        let mut g = GamesState::new(GameStats::default());
        g.reseed(11);
        g
    }

    #[test]
    fn built_in_puzzles_are_whole() {
        for i in 0..8 {
            let c = CrosswordState::new(i);
            let mut starts = (Vec::new(), Vec::new());
            for r in 0..5 {
                for col in 0..5 {
                    for (across, list) in [(true, &mut starts.0), (false, &mut starts.1)] {
                        let word = c.word_at(r, col, across);
                        if word.len() > 1 && word[0] == (r, col) {
                            list.push(c.numbers[r][col]);
                        }
                    }
                }
            }
            let nums = |l: &[word_games::CrosswordClue]| l.iter().map(|c| c.num).collect::<Vec<_>>();
            assert_eq!((nums(&c.puzzle.across), nums(&c.puzzle.down)), starts, "{}", c.puzzle.title);
        }
        for i in 0..12 {
            let mut words = ConnectionsState::new(i, &mut 5).board_words;
            words.sort();
            words.dedup();
            assert_eq!(words.len(), 16, "pack {i}");
        }
        let mut seen = std::collections::HashSet::new();
        for w in word_games::WORDLE_POOL {
            assert!(w.len() == 5 && w.bytes().all(|b| b.is_ascii_uppercase()) && seen.insert(w), "{w}");
        }
    }

    #[test]
    fn sudoku_has_one_solution_and_hints_finish_it() {
        for diff in 0..3 {
            for seed in 1..6u64 {
                let mut rng = seed * 7919;
                let s = SudokuState::new(diff, &mut rng);
                assert_eq!(board_games::sudoku_solutions(&s.board, 2), 1);
                assert!(s.board.iter().flatten().filter(|&&v| v == 0).count() >= 40);
            }
        }
        let mut g = new_game();
        let (r, c) = (g.sudoku.sel_r, g.sudoku.sel_c);
        let wrong = g.sudoku.solution[r][c] % 9 + 1;
        board_games::sudoku_digit(&mut g, wrong);
        board_games::sudoku_select(&mut g, 8, 8);
        let mut last = GameCommand::None;
        for _ in 0..60 {
            last = board_games::sudoku_hint(&mut g);
            if g.sudoku.solved {
                break;
            }
        }
        assert!(g.sudoku.solved && last == GameCommand::StatsChanged && g.sudoku.board == g.sudoku.solution);
        // A solved board stays solved.
        board_games::sudoku_erase(&mut g);
        assert!(g.sudoku.board == g.sudoku.solution);
        assert_eq!(g.stats.sudoku_won, 1);
    }

    #[test]
    fn sudoku_number_leaves_the_notes_it_rules_out() {
        let mut g = new_game();
        let free: Vec<(usize, usize)> = (0..81).map(|i| (i / 9, i % 9)).filter(|&(r, c)| !g.sudoku.given[r][c]).collect();
        let (r, c) = free[0];
        let &(r2, c2) = free.iter().skip(1).find(|p| p.0 == r).unwrap();
        g.sudoku.notes[r2][c2] = (1 << 4) | (1 << 5);
        board_games::sudoku_select(&mut g, r, c);
        board_games::sudoku_digit(&mut g, 4);
        assert_eq!(g.sudoku.notes[r2][c2], 1 << 5);
    }

    fn board(fen: &str) -> board_games::ChessPos {
        use board_games::{ChessColor, ChessPos, Piece, PieceKind};
        let mut p = ChessPos::initial();
        let mut parts = fen.split(' ');
        p.board = [[None; 8]; 8];
        for (r, row) in parts.next().unwrap().split('/').enumerate() {
            let mut c = 0;
            for ch in row.chars() {
                if let Some(n) = ch.to_digit(10) {
                    c += n as usize;
                    continue;
                }
                let kind = match ch.to_ascii_lowercase() {
                    'p' => PieceKind::Pawn,
                    'n' => PieceKind::Knight,
                    'b' => PieceKind::Bishop,
                    'r' => PieceKind::Rook,
                    'q' => PieceKind::Queen,
                    _ => PieceKind::King,
                };
                let color = if ch.is_uppercase() { ChessColor::White } else { ChessColor::Black };
                p.board[r][c] = Some(Piece { color, kind });
                c += 1;
            }
        }
        p.turn = if parts.next() == Some("w") { ChessColor::White } else { ChessColor::Black };
        let castle = parts.next().unwrap_or("-");
        (p.castle_wk, p.castle_wq, p.castle_bk, p.castle_bq) = (castle.contains('K'), castle.contains('Q'), castle.contains('k'), castle.contains('q'));
        p
    }

    #[test]
    fn chess_knows_all_moves() {
        fn count(p: &board_games::ChessPos, depth: u8) -> usize {
            let moves = p.legal_moves();
            if depth == 1 { moves.len() } else { moves.into_iter().map(|m| count(&p.apply(m), depth - 1)).sum() }
        }
        // Known numbers of move orders, from the usual test positions.
        assert_eq!(count(&board_games::ChessPos::initial(), 3), 8_902);
        assert_eq!(count(&board("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq"), 2), 2_039);
        assert_eq!(count(&board("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w -"), 3), 2_812);
    }

    fn play(g: &mut GamesState, from: &str, to: &str) -> GameCommand {
        let sq = |s: &str| (8 - (s.as_bytes()[1] - b'0') as usize, (s.as_bytes()[0] - b'a') as usize);
        let ((r, c), (r2, c2)) = (sq(from), sq(to));
        board_games::chess_tap(g, r, c);
        board_games::chess_tap(g, r2, c2)
    }

    #[test]
    fn chess_undo_keeps_board_and_move_list_together() {
        let mut g = new_game();
        g.chess.ai_mode = 0;
        for (a, b) in [("e2", "e4"), ("e7", "e5"), ("d1", "h5"), ("b8", "c6"), ("f1", "c4"), ("g8", "f6")] {
            assert_eq!(play(&mut g, a, b), GameCommand::Redraw);
        }
        g.chess.ai_mode = 1;
        assert_eq!(play(&mut g, "h5", "f7"), GameCommand::StatsChanged);
        assert!(g.chess.finished && g.chess.move_log.len() == 7);
        board_games::chess_undo(&mut g);
        assert_eq!(g.chess.move_log.len(), 6);
        play(&mut g, "h5", "f7");
        assert_eq!(g.stats.chess_won, 1, "the same win counts once");
        board_games::chess_undo(&mut g);
        // Against the computer one step back takes both moves.
        assert_eq!(play(&mut g, "a2", "a3"), GameCommand::ChessReply);
        assert_eq!((g.chess.move_log.len(), g.chess.status_msg.as_str()), (7, "Thinking…"));
        board_games::chess_reply(&mut g);
        assert_eq!(g.chess.move_log.len(), 8);
        board_games::chess_undo(&mut g);
        assert_eq!(g.chess.move_log.len(), 6);
        assert!(g.chess.pos.turn == board_games::ChessColor::White);
    }

    #[test]
    fn chess_answers_when_switched_on_at_blacks_turn() {
        let mut g = new_game();
        g.chess.ai_mode = 0;
        play(&mut g, "e2", "e4");
        board_games::chess_cycle_mode(&mut g);
        assert_eq!(board_games::chess_tap(&mut g, 4, 4), GameCommand::ChessReply);
        board_games::chess_reply(&mut g);
        assert!(g.chess.pos.turn == board_games::ChessColor::White && g.chess.move_log.len() == 2);
    }

    #[test]
    fn chess_computer_takes_a_mate_and_a_queen() {
        for mode in 1..=3 {
            let mut g = new_game();
            g.chess.ai_mode = mode;
            g.chess.pos = board("1r4k1/8/8/8/8/8/r4PPP/6K1 b -");
            board_games::chess_reply(&mut g);
            assert!(g.chess.finished, "mode {mode}: {}", g.chess.status_msg);
            g.chess.finished = false;
            g.chess.pos = board("3q2k1/5ppp/8/8/3Q4/8/5PPP/6K1 b -");
            board_games::chess_reply(&mut g);
            assert!(g.chess.move_log.last().unwrap().starts_with("Qxd4"), "mode {mode}: {:?}", g.chess.move_log);
        }
    }

    #[test]
    fn connections_same_guess_costs_once_and_shuffle_keeps_the_picks() {
        let mut g = new_game();
        let groups = g.connections.puzzle.groups.clone();
        let pick = |g: &mut GamesState, words: &[&String]| {
            word_games::conn_deselect(g);
            for w in words {
                let i = g.connections.board_words.iter().position(|b| b == *w).unwrap();
                word_games::conn_toggle(g, i);
            }
        };
        let bad = [&groups[0].words[0], &groups[0].words[1], &groups[1].words[0], &groups[1].words[1]];
        pick(&mut g, &bad);
        word_games::conn_submit(&mut g);
        assert_eq!(g.connections.mistakes_left, 3);
        word_games::conn_shuffle(&mut g);
        let mut kept: Vec<&String> = g.connections.selected.iter().map(|&i| &g.connections.board_words[i]).collect();
        let mut want = bad.to_vec();
        kept.sort();
        want.sort();
        assert_eq!(kept, want);
        word_games::conn_submit(&mut g);
        assert_eq!(g.connections.mistakes_left, 3);
        for group in &groups {
            pick(&mut g, &group.words.iter().collect::<Vec<_>>());
            word_games::conn_submit(&mut g);
        }
        assert!(g.connections.won && !g.connections.status_msg.contains("Perfect"));
        assert_eq!((g.stats.connections_won, g.stats.connections_next), (1, 1));
        assert_eq!(GamesState::new(g.stats.clone()).connections.pack_idx, 1);
    }

    #[test]
    fn crossword_typed_in_one_go_or_revealed_is_solved() {
        for i in 0..8 {
            let mut g = new_game();
            g.crossword = CrosswordState::new(i);
            let answer: String = g.crossword.puzzle.grid.concat().replace('#', "");
            for ch in answer.chars() {
                assert!(!g.crossword.solved);
                word_games::cross_key(&mut g, ch);
            }
            assert!(g.crossword.solved, "{}", g.crossword.puzzle.title);
            word_games::cross_back(&mut g);
            word_games::cross_key(&mut g, 'X');
            assert!(g.crossword.check_solved() && g.stats.crossword_won == 1);

            g.crossword = CrosswordState::new(i);
            for at in 0..25 {
                word_games::cross_select(&mut g, at / 5, at % 5);
                word_games::cross_reveal(&mut g);
            }
            assert!(g.crossword.solved);
        }
    }

    #[test]
    fn todays_word_counts_once_and_waits_for_you() {
        let mut g = new_game();
        let guess = |g: &mut GamesState, word: &str| {
            word.chars().for_each(|c| { word_games::wordle_key(g, c); });
            word_games::wordle_enter(g)
        };
        guess(&mut g, "STARE");
        word_games::wordle_daily(&mut g);
        assert_eq!(g.wordle.guesses.len(), 1, "a tap on Daily keeps the guesses");
        word_games::wordle_new_random(&mut g);
        assert!(!g.wordle.is_daily && g.wordle.guesses.is_empty());
        word_games::wordle_daily(&mut g);
        assert!(g.wordle.is_daily && g.wordle.guesses.len() == 1);
        let word = g.wordle.target_string();
        assert_eq!(guess(&mut g, &word), GameCommand::StatsChanged);
        // The shell starts anew and the word is played again.
        let mut g = GamesState::new(g.stats.clone());
        guess(&mut g, &word);
        assert!(g.wordle.won);
        assert_eq!((g.stats.wordle_won, g.stats.wordle_streak, g.stats.wordle_played), (1, 1, 1));
    }

    #[test]
    fn old_saved_stats_still_load() {
        let old = r#"{"wordle_played":4,"wordle_won":4,"wordle_streak":4,"wordle_best_streak":4,"connections_won":1,"crossword_won":1,"sudoku_won":0,"chess_won":0,"best_2048":380,"mines_won":0,"nonogram_won":0}"#;
        let s: GameStats = serde_json::from_str(old).unwrap();
        assert_eq!((s.wordle_streak, s.best_2048, s.connections_next), (4, 380, 0));
    }

    // ---- the newer games ----

    #[test]
    fn checkers_and_reversi_know_all_moves() {
        fn checkers(b: &[i8; 64], side: i8, depth: u8) -> usize {
            let moves = table_games::checkers_moves(b, side);
            if depth == 1 {
                return moves.len();
            }
            moves.iter().map(|m| { let mut n = *b; table_games::checkers_play(&mut n, m); checkers(&n, -side, depth - 1) }).sum()
        }
        // The known numbers of move orders from the first position.
        assert_eq!((1..=7).map(|d| checkers(&Checkers::new(0, false).board, 1, d)).collect::<Vec<_>>(), [7, 49, 302, 1_469, 7_361, 36_768, 179_740]);
        fn reversi(b: &[i8; 64], side: i8, depth: u8) -> usize {
            let moves = table_games::reversi_moves(b, side);
            if depth == 1 {
                return moves.len();
            }
            moves.iter().map(|&m| reversi(&table_games::reversi_play(b, side, m), -side, depth - 1)).sum()
        }
        assert_eq!((1..=6).map(|d| reversi(&Reversi::new(0, false).board, 1, d)).collect::<Vec<_>>(), [4, 12, 56, 244, 1_396, 8_200]);
    }

    /// Plays a game to its end: `you` picks a cell, Modesty answers.
    fn play_out(g: &mut GamesState, over: impl Fn(&GamesState) -> bool, mut you: impl FnMut(&mut GamesState) -> Act) {
        for _ in 0..600 {
            if over(g) {
                return;
            }
            let act = you(g);
            let mut cmd = table_games::act(g, g.active, act);
            while cmd == GameCommand::Reply {
                cmd = table_games::reply(g);
            }
        }
        panic!("the game does not end");
    }

    #[test]
    fn modesty_plays_better_on_higher_levels() {
        // Against moves at random.
        let mut rng = 99;
        let mut lost = [0; 2];
        for (k, level) in [0u8, 2].into_iter().enumerate() {
            for _ in 0..6 {
                let mut g = new_game();
                g.rng_state = xorshift64(&mut rng);
                (g.active, g.reversi) = (GameKind::Reversi, Reversi::new(level, false));
                let mut r = xorshift64(&mut rng);
                play_out(&mut g, |g| g.reversi.over, |g| {
                    let moves = table_games::reversi_moves(&g.reversi.board, 1);
                    Act::Cell(moves[xorshift64(&mut r) as usize % moves.len()])
                });
                lost[k] += g.stats.reversi_won;
            }
        }
        assert_eq!(lost[1], 0, "{lost:?}");
        for _ in 0..3 {
            let mut g = new_game();
            g.rng_state = xorshift64(&mut rng);
            (g.active, g.checkers) = (GameKind::Checkers, Checkers::new(1, false));
            let mut r = xorshift64(&mut rng);
            let mut path: Vec<usize> = vec![];
            play_out(&mut g, |g| g.checkers.over, |g| {
                if path.is_empty() {
                    let moves = table_games::checkers_moves(&g.checkers.board, 1);
                    path = moves[xorshift64(&mut r) as usize % moves.len()].clone();
                }
                Act::Cell(path.remove(0))
            });
            assert_eq!(g.stats.checkers_won, 0, "{:?}", g.checkers.board);
        }
    }

    /// How long the hard level thinks: `cargo test --release how_long_hard -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn how_long_hard_moves_take() {
        let mut worst = [0f32; 3];
        for seed in 1..12u64 {
            for (k, kind) in [GameKind::Checkers, GameKind::Reversi, GameKind::Dots].into_iter().enumerate() {
                let mut g = new_game();
                (g.active, g.checkers, g.reversi, g.dots) = (kind, Checkers::new(2, false), Reversi::new(2, false), Dots::new(7, 2, false));
                let mut r = seed * 7919;
                for _ in 0..70 {
                    let act = match kind {
                        GameKind::Checkers => { let m = table_games::checkers_moves(&g.checkers.board, 1); if m.is_empty() || g.checkers.over { break } let m = &m[xorshift64(&mut r) as usize % m.len()]; table_games::act(&mut g, kind, Act::Cell(m[0])); Act::Cell(m[m.len() - 1]) }
                        GameKind::Reversi => { let m = table_games::reversi_moves(&g.reversi.board, 1); if m.is_empty() { break } Act::Cell(m[xorshift64(&mut r) as usize % m.len()]) }
                        _ => { let m: Vec<usize> = (0..g.dots.lines.len()).filter(|&l| !g.dots.lines[l]).collect(); if m.is_empty() { break } Act::Cell(m[xorshift64(&mut r) as usize % m.len()]) }
                    };
                    let mut cmd = table_games::act(&mut g, kind, act);
                    while cmd == GameCommand::Reply {
                        let t = std::time::Instant::now();
                        cmd = table_games::reply(&mut g);
                        worst[k] = worst[k].max(t.elapsed().as_secs_f32() * 1000.0);
                    }
                }
            }
        }
        println!("slowest answers in ms: checkers {:.1}, reversi {:.1}, dots {:.1}", worst[0], worst[1], worst[2]);
    }

    #[test]
    fn dots_and_boxes_gives_every_box_away_once() {
        let mut rng = 7;
        for level in 0..3 {
            for n in 4..=7 {
                let mut g = new_game();
                (g.active, g.dots) = (GameKind::Dots, Dots::new(n, level, false));
                play_out(&mut g, |g| g.dots.over, |g| {
                    let free: Vec<usize> = (0..g.dots.lines.len()).filter(|&l| !g.dots.lines[l]).collect();
                    Act::Cell(free[xorshift64(&mut rng) as usize % free.len()])
                });
                assert!(g.dots.owner.iter().all(|&o| o != 0) && g.dots.lines.iter().all(|&l| l));
                assert!(level < 1 || g.stats.dots_won == 0, "lost to blind play at {level} with {n}");
            }
        }
        // One step back takes Modesty's lines away too.
        let mut g = new_game();
        g.active = GameKind::Dots;
        let start = g.dots.clone();
        assert_eq!(table_games::act(&mut g, GameKind::Dots, Act::Cell(3)), GameCommand::Reply);
        table_games::reply(&mut g);
        assert_eq!(g.dots.lines.iter().filter(|&&l| l).count(), 2);
        table_games::act(&mut g, GameKind::Dots, Act::Undo);
        assert_eq!((g.dots.lines, g.dots.turn), (start.lines, start.turn));
    }

    #[test]
    fn battleship_fleets_are_whole_and_modesty_aims() {
        let mut rng = 3;
        let mut shots = [0usize; 3];
        for level in 0..3u8 {
            for _ in 0..40 {
                let mut sea = table_games::Sea::new(&mut rng);
                for (id, &len) in table_games::SHIPS.iter().enumerate() {
                    assert_eq!(sea.ship.iter().filter(|&&s| s as usize == id + 1).count(), len);
                }
                while !sea.lost() {
                    let at = table_games::aim(&sea, level, &mut rng);
                    assert!(!sea.shot[at]);
                    sea.shot[at] = true;
                    shots[level as usize] += 1;
                }
            }
        }
        let mean = shots.map(|s| s / 40);
        assert!(mean[0] > mean[1] && mean[1] > mean[2] && mean[2] < 50, "{mean:?}");
        let mut g = new_game();
        g.active = GameKind::Battleship;
        for c in 0..100 {
            // Ships move and turn before the first shot, and stay whole.
            table_games::act(&mut g, GameKind::Battleship, Act::Cell(100 + (c * 37) % 100));
        }
        assert_eq!(g.ships.mine.ship.iter().filter(|&&s| s != 0).count(), 17);
        for c in 0..100 {
            if table_games::act(&mut g, GameKind::Battleship, Act::Cell(c)) == GameCommand::Reply {
                table_games::reply(&mut g);
            }
        }
        assert!(g.ships.over);
    }

    #[test]
    fn solitaire_never_loses_a_card() {
        let mut wins = 0;
        for seed in 1..60u64 {
            let mut g = new_game();
            g.active = GameKind::Solitaire;
            g.solitaire = Solitaire::new(if seed % 2 == 0 { 1 } else { 3 }, &mut (seed * 7919));
            let mut idle = 0;
            while idle < 60 && !g.solitaire.won {
                let act = match g.solitaire.table.hint() {
                    Some((from, at, to)) => {
                        idle = if matches!(to, Place::Home(_)) || from == Place::Waste { 0 } else { idle + 1 };
                        card_games::act(&mut g, Act::Pile(from, at));
                        Act::Pile(to, match to { Place::Column(c) => g.solitaire.table.columns[c].0.len().saturating_sub(1), _ => 0 })
                    }
                    None => { idle += 1; Act::Pile(Place::Stock, 0) }
                };
                card_games::act(&mut g, act);
                let t = &g.solitaire.table;
                let mut all: Vec<u8> = t.columns.iter().flat_map(|c| c.0.iter().copied()).chain(t.stock.iter().copied()).chain(t.waste.iter().copied()).chain((0..4).flat_map(|s| (0..t.home[s]).map(move |r| s as u8 * 13 + r))).collect();
                all.sort();
                assert_eq!(all, (0..52).collect::<Vec<u8>>(), "seed {seed}");
                assert!(t.columns.iter().all(|(c, down)| c.is_empty() && *down == 0 || *down < c.len()));
            }
            wins += g.stats.solitaire_won;
        }
        assert!(wins >= 3, "only {wins} of 59 were won by following the hints");
        // Taking everything back leads to the first deal.
        let mut g = new_game();
        let first = g.solitaire.table.clone();
        for _ in 0..30 {
            card_games::act(&mut g, Act::Pile(Place::Stock, 0));
        }
        while card_games::act(&mut g, Act::Undo) != GameCommand::None {}
        assert_eq!(g.solitaire.table, first);
    }

    #[test]
    fn word_searches_hide_each_word_once_and_the_pen_finds_it() {
        let mut rng = 21;
        assert_eq!(letter_games::topics().len(), 24);
        for topic in 0..24 {
            for level in 0..3u8 {
                let t = WordSearch::on_topic(topic, level, &mut rng);
                assert_eq!(t.words.len(), [8, 12, 16][level as usize], "{} at {level}", t.topic);
                assert!(t.letters.iter().all(u8::is_ascii_uppercase));
                assert!(t.words.iter().all(|h| t.count(&h.word) == 1), "{}", t.topic);
            }
        }
        // Along the word, then around it, a little beside it, and by its ends.
        for how in 0..4 {
            let mut g = new_game();
            g.active = GameKind::WordSearch;
            g.search = WordSearch::on_topic(how, 2, &mut rng);
            g.search.grid = Rect::new(130, 330, 1590, 1590);
            for i in 0..g.search.words.len() {
                let h = g.search.words[i].clone();
                let at = |k: f32, side: f32| {
                    let (dr, dc) = (h.way.0 as f32, h.way.1 as f32);
                    let long = dr.hypot(dc);
                    (130 + ((h.at.1 as f32 + 0.5 + dc * k - dr / long * side) * 106.0) as i32, 330 + ((h.at.0 as f32 + 0.5 + dr * k + dc / long * side) * 106.0) as i32)
                };
                let last = h.word.len() as f32 - 1.0;
                let line: Vec<(i32, i32)> = match how {
                    0 => (0..=30).map(|k| at(last * k as f32 / 30.0, 0.0)).collect(),
                    1 => (0..=60).map(|k| k as f32 / 60.0 * std::f32::consts::TAU).map(|a| at(last / 2.0 + a.cos() * (last / 2.0 + 0.55), a.sin() * 0.5)).collect(),
                    2 => (0..=30).map(|k| at(0.3 + (last - 0.5) * k as f32 / 30.0, 0.35)).collect(),
                    _ => {
                        letter_games::search_stroke(&mut g, &[at(0.0, 0.0)]);
                        vec![at(last, 0.1)]
                    }
                };
                letter_games::search_stroke(&mut g, &line);
                assert!(g.search.words[i].found, "{} by way {how}", h.word);
                assert_eq!(g.search.words.iter().filter(|w| w.found).count(), i + 1);
            }
            assert!(g.search.won && g.stats.wordsearch_won == 1);
        }
        // A line across nothing finds nothing.
        let mut g = new_game();
        g.search = WordSearch::new("One", vec!["LANTERN".into()], 0, &mut 4);
        g.search.grid = Rect::new(0, 0, 1000, 1000);
        let h = g.search.words[0].clone();
        let far = if h.at.0 < 5 { 950 } else { 50 };
        letter_games::search_stroke(&mut g, &[(50, far), (500, far)]);
        assert!(!g.search.words[0].found || h.at.0 == far / 100);
    }

    #[test]
    fn hangman_works_both_ways() {
        let mut g = new_game();
        g.active = GameKind::Hangman;
        let word = g.hangman.word.clone();
        let mut last = GameCommand::None;
        for b in word.chars() {
            if !g.hangman.over {
                last = letter_games::act(&mut g, GameKind::Hangman, Act::Letter(b));
            }
        }
        assert!(g.hangman.over && last == GameCommand::StatsChanged && g.stats.hangman_won == 1);
        letter_games::act(&mut g, GameKind::Hangman, Act::New);
        for b in ('A'..='Z').filter(|b| !g.hangman.word.contains(*b)).collect::<Vec<_>>() {
            letter_games::act(&mut g, GameKind::Hangman, Act::Letter(b));
        }
        assert!(g.hangman.over && g.stats.hangman_won == 1 && g.hangman.tried.len() == letter_games::LIVES);
        // Now Modesty guesses; the answers are honest.
        let mut found = 0;
        for word in ["LANTERN", "PIRATE", "GARDEN", "WINDOW", "ELEPHANT", "KITCHEN", "BUTTER", "MOUNTAIN", "XYLOPHONIST"] {
            g.hangman = Hangman::guessing(false);
            letter_games::act(&mut g, GameKind::Hangman, Act::Length(word.len()));
            for _ in 0..40 {
                let Some(asked) = g.hangman.asked.clone() else { break };
                let yes = match asked {
                    letter_games::Asked::Letter(b) => {
                        for i in (0..word.len()).filter(|&i| word.as_bytes()[i] == b) {
                            letter_games::act(&mut g, GameKind::Hangman, Act::Cell(i));
                        }
                        !g.hangman.marks.is_empty()
                    }
                    letter_games::Asked::Word(w) => w == word,
                };
                letter_games::act(&mut g, GameKind::Hangman, if yes { Act::Yes } else { Act::No });
            }
            assert!(g.hangman.over, "{word}");
            found += usize::from(g.hangman.misses < letter_games::LIVES);
        }
        assert!(found >= 6, "only {found} words found");
    }

    #[test]
    fn spelling_bees_can_be_finished() {
        for i in 0..81 {
            let bee = Bee::new(i);
            let mut seven = bee.letters.to_vec();
            seven.sort();
            seven.dedup();
            assert_eq!(seven.len(), 7, "bee {i}");
            for w in bee.words.iter().chain(&bee.rare) {
                let up = w.to_uppercase();
                assert!(up.len() >= 4 && up.contains(bee.letters[0] as char) && up.bytes().all(|b| bee.letters.contains(&b)), "{w} in bee {i}");
            }
            assert!(bee.words.iter().any(|w| letter_games::bee_points(w) > w.len()), "bee {i} has no word with all seven");
        }
        let mut g = new_game();
        g.active = GameKind::SpellingBee;
        let say = |g: &mut GamesState, w: &str| {
            w.to_uppercase().chars().for_each(|c| { letter_games::act(g, GameKind::SpellingBee, Act::Letter(c)); });
            letter_games::act(g, GameKind::SpellingBee, Act::Enter)
        };
        let words = g.bee.words.clone();
        for w in &words {
            assert_eq!(say(&mut g, w), GameCommand::StatsChanged, "{w}");
            assert_eq!(say(&mut g, w), GameCommand::Redraw, "{w} counts once");
        }
        assert_eq!((g.bee.points, g.bee.rank(), g.stats.bee_genius, g.stats.bee_queen), (g.bee.most(), 8, 1, 1));
    }

    /// Taps all over every game, as a child would. `GAME_TAPS=3000 cargo test --release` for a long one.
    #[test]
    fn wild_tapping_breaks_nothing() {
        let taps: usize = std::env::var("GAME_TAPS").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
        std::thread::scope(|s| {
            for (n, kind) in GAMES.into_iter().enumerate() {
                s.spawn(move || {
                    let (fonts, mut canvas) = (Fonts::load(), Canvas::new(1860, 2480));
                    let mut g = new_game();
                    g.active = kind;
                    let mut rng = 77 + n as u64;
                    for i in 0..taps {
                        g.draw_active(&mut canvas, &fonts, 1860, 2480);
                        // Mostly keys, sometimes anywhere, sometimes with the eraser end.
                        let (x, y) = if xorshift64(&mut rng) % 5 > 0 {
                            let hit = g.hits[xorshift64(&mut rng) as usize % g.hits.len()].rect;
                            (hit.x + hit.w / 2, hit.y + hit.h / 2)
                        } else {
                            ((xorshift64(&mut rng) % 1860) as i32, (xorshift64(&mut rng) % 2480) as i32)
                        };
                        let tool = [None, Some(PenTool::Pen), Some(PenTool::Eraser)][i % 3];
                        match g.handle_tap(x, y, tool) {
                            GameCommand::ChessReply => board_games::chess_reply(&mut g),
                            GameCommand::Reply => table_games::reply(&mut g),
                            _ => GameCommand::None,
                        };
                        if kind == GameKind::WordSearch && i % 3 == 0 {
                            let line: Vec<(i32, i32)> = (0..9).map(|k| (x + k * 40, y + k * (i as i32 % 90 - 45))).collect();
                            letter_games::search_stroke(&mut g, &line);
                        }
                        g.handle_swipe((xorshift64(&mut rng) % 400) as i32 - 200, (xorshift64(&mut rng) % 400) as i32 - 200);
                    }
                });
            }
        });
    }
}
