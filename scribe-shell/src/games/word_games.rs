use super::{daily_day_number, xorshift64, GameAction, GameCommand, GameHit, GamesState};
use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, RULE_GRAY, WHITE};
use crate::font::Fonts;
use serde::Deserialize;

// ============================================================================
// 1. WORDLE (5-letter e-ink word puzzle — Daily & Unlimited)
// ============================================================================

pub(super) const WORDLE_POOL: &[&str] = &[
    // Nature & Weather
    "OCEAN", "RIVER", "SHORE", "BEACH", "CLIFF", "RIDGE", "GROVE", "OASIS",
    "CORAL", "FJORD", "STORM", "FROST", "CLOUD", "FLAME", "SPARK", "EMBER",
    "SOLAR", "LUNAR", "ORBIT", "COMET", "EARTH", "WORLD", "MAPLE", "CEDAR",
    "BIRCH", "TULIP", "DAISY", "LOTUS", "PETAL", "THORN", "ACORN", "ALGAE",
    // Animals
    "TIGER", "EAGLE", "WHALE", "SHARK", "HORSE", "OTTER", "ROBIN", "CRANE",
    "RAVEN", "HERON", "BISON", "MOOSE", "ZEBRA", "KOALA", "PANDA", "CAMEL",
    "LLAMA", "GECKO", "SNAIL", "FINCH", "SHEEP", "MOUSE", "VIPER", "HYENA",
    // Food & Kitchen
    "BREAD", "APPLE", "LEMON", "GRAPE", "PEACH", "MANGO", "OLIVE", "ONION",
    "HONEY", "SUGAR", "SPICE", "CREAM", "TOAST", "PIZZA", "PASTA", "SALAD",
    "BAGEL", "DONUT", "SCONE", "CRUST", "DOUGH", "YEAST", "FLOUR", "WHEAT",
    "BASIL", "THYME", "CURRY", "SALSA", "PESTO", "MOCHA", "LATTE", "CIDER",
    "COCOA", "JUICE", "SYRUP", "MELON", "BERRY", "ROAST", "BROTH", "FEAST",
    // Craft, Studio & Music
    "PAPER", "STONE", "SLATE", "CHALK", "FLINT", "BRICK", "GLASS", "LINEN",
    "SATIN", "SUEDE", "AMBER", "PEARL", "TOPAZ", "IVORY", "STEEL", "BRASS",
    "PIANO", "FLUTE", "CELLO", "VIOLA", "BANJO", "ORGAN", "CHORD", "TEMPO",
    "VERSE", "LYRIC", "OPERA", "CHOIR", "STORY", "NOVEL", "FABLE", "ESSAY",
    "DIARY", "ATLAS", "CHART", "GRAPH", "FRAME", "STAGE", "SCENE", "DRAMA",
    // Tech & Mind
    "PIXEL", "LASER", "RADAR", "SONAR", "ROBOT", "DRONE", "MOTOR", "TURBO",
    "LEVER", "VALVE", "PIVOT", "HELIX", "PRISM", "LOGIC", "PROOF", "AXIOM",
    "MODEL", "QUERY", "STACK", "QUEUE", "CACHE", "TOKEN", "ARRAY", "PARSE",
    "PATCH", "BUILD", "MERGE", "TRACE", "DEBUG", "PROXY", "AGENT", "FLEET",
    "SHELL", "SCALE", "SCOPE", "SCORE", "CRAFT", "GUILD", "FORUM", "VAULT",
    // Places, Travel & Gear
    "HOUSE", "MANOR", "TOWER", "PLAZA", "ARENA", "PATIO", "PORCH", "ATTIC",
    "CABIN", "LODGE", "HOTEL", "DINER", "STORE", "DEPOT", "TRAIN", "PLANE",
    "YACHT", "CANOE", "KAYAK", "WAGON", "TRUCK", "WHEEL", "PEDAL", "BRAKE",
    "TRACK", "ROUTE", "CLOCK", "WATCH", "TIMER", "ALARM", "CHIME", "CROWN",
    "SWORD", "LANCE", "ARMOR", "ARROW", "SPEAR", "STAFF", "TORCH", "JEWEL",
    "MEDAL", "BADGE", "CREST", "STAMP", "LABEL", "CHESS", "QUEST", "DREAM",
    // Verbs & Qualities
    "HEART", "LIGHT", "WATER", "MUSIC", "PLANT", "SPACE", "PEACE", "GRACE",
    "TRUTH", "TRUST", "FAITH", "VALOR", "PRIDE", "HONOR", "GLORY", "BLISS",
    "SMILE", "LAUGH", "DANCE", "SWING", "GLIDE", "DRIFT", "FLOAT", "CLIMB",
    "WRITE", "SPEAK", "TEACH", "LEARN", "STUDY", "THINK", "SOLVE", "SHARE",
    "GUARD", "GUIDE", "STEER", "PILOT", "DRIVE", "CRISP", "FRESH", "CLEAN",
    "CLEAR", "SWEET", "SALTY", "ZESTY", "BRAVE", "NOBLE", "ROYAL", "GRAND",
    "PRIME", "VITAL", "VIVID", "LUCID", "AGILE", "SWIFT", "QUICK", "SHARP",
    "SMART", "EAGER", "READY", "ALERT", "AWAKE", "QUIET", "SOLID", "TOUGH",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TileMark {
    Empty = 0,
    Absent = 1,
    Present = 2,
    Exact = 3,
}

pub struct WordleState {
    pub target: [u8; 5],
    pub guesses: Vec<([u8; 5], [TileMark; 5])>,
    pub current: Vec<u8>,
    pub finished: bool,
    pub won: bool,
    pub is_daily: bool,
    pub daily_id: u64,
    pub status_msg: String,
    pub hint_used: bool,
}

impl WordleState {
    pub fn new_daily() -> Self {
        let day = daily_day_number();
        let idx = ((day.wrapping_mul(2654435761) >> 12) as usize) % WORDLE_POOL.len();
        Self::from_word(WORDLE_POOL[idx], true, day)
    }

    pub fn new_random(rng: &mut u64) -> Self {
        let idx = (xorshift64(rng) as usize) % WORDLE_POOL.len();
        Self::from_word(WORDLE_POOL[idx], false, 0)
    }

    fn from_word(word: &str, is_daily: bool, daily_id: u64) -> Self {
        let b = word.as_bytes();
        let target = [b[0], b[1], b[2], b[3], b[4]];
        Self {
            target,
            guesses: Vec::new(),
            current: Vec::new(),
            finished: false,
            won: false,
            is_daily,
            daily_id,
            status_msg: if is_daily {
                "Daily 5-letter puzzle — tap keys below".to_string()
            } else {
                "Unlimited round — guess the 5-letter word".to_string()
            },
            hint_used: false,
        }
    }

    pub fn target_string(&self) -> String {
        String::from_utf8_lossy(&self.target).to_string()
    }

    pub fn key_state(&self, ch: u8) -> TileMark {
        let mut best = TileMark::Empty;
        for (guess, marks) in &self.guesses {
            for i in 0..5 {
                if guess[i] == ch && marks[i] > best {
                    best = marks[i];
                }
            }
        }
        best
    }
}

pub fn score_wordle_guess(guess: &[u8; 5], target: &[u8; 5]) -> [TileMark; 5] {
    let mut marks = [TileMark::Absent; 5];
    let mut rem = [0u8; 26];
    for i in 0..5 {
        if guess[i] == target[i] {
            marks[i] = TileMark::Exact;
        } else if target[i].is_ascii_uppercase() {
            rem[(target[i] - b'A') as usize] += 1;
        }
    }
    for i in 0..5 {
        if marks[i] == TileMark::Exact {
            continue;
        }
        if guess[i].is_ascii_uppercase() {
            let idx = (guess[i] - b'A') as usize;
            if rem[idx] > 0 {
                rem[idx] -= 1;
                marks[i] = TileMark::Present;
            }
        }
    }
    marks
}

pub fn wordle_key(g: &mut GamesState, ch: char) -> GameCommand {
    if g.wordle.finished || g.wordle.current.len() >= 5 {
        return GameCommand::None;
    }
    let up = ch.to_ascii_uppercase();
    if up.is_ascii_uppercase() {
        g.wordle.current.push(up as u8);
        return GameCommand::Redraw;
    }
    GameCommand::None
}

pub fn wordle_back(g: &mut GamesState) -> GameCommand {
    if g.wordle.finished || g.wordle.current.is_empty() {
        return GameCommand::None;
    }
    g.wordle.current.pop();
    GameCommand::Redraw
}

pub fn wordle_enter(g: &mut GamesState) -> GameCommand {
    if g.wordle.finished {
        return GameCommand::None;
    }
    if g.wordle.current.len() < 5 {
        g.wordle.status_msg = "Need 5 letters before submitting.".to_string();
        return GameCommand::Redraw;
    }
    let mut guess = [0u8; 5];
    for i in 0..5 {
        guess[i] = g.wordle.current[i];
    }
    let marks = score_wordle_guess(&guess, &g.wordle.target);
    let exact_all = marks.iter().all(|&m| m == TileMark::Exact);
    g.wordle.guesses.push((guess, marks));
    g.wordle.current.clear();

    let counts = !g.wordle.is_daily || g.stats.wordle_daily_done != g.wordle.daily_id;
    if (exact_all || g.wordle.guesses.len() >= 6) && g.wordle.is_daily {
        g.stats.wordle_daily_done = g.wordle.daily_id;
    }
    if exact_all {
        g.wordle.finished = true;
        g.wordle.won = true;
        if counts {
            g.stats.wordle_played += 1;
            g.stats.wordle_won += 1;
            g.stats.wordle_streak += 1;
        }
        if g.stats.wordle_streak > g.stats.wordle_best_streak {
            g.stats.wordle_best_streak = g.stats.wordle_streak;
        }
        let n = g.wordle.guesses.len();
        let praise = match n {
            1 => "Genius! 1/6!",
            2 => "Magnificent! 2/6!",
            3 => "Impressive! 3/6!",
            4 => "Splendid! 4/6!",
            5 => "Great! 5/6!",
            _ => "Phew! 6/6!",
        };
        g.wordle.status_msg = format!("{praise}  Streak: {}", g.stats.wordle_streak);
        return GameCommand::StatsChanged;
    }

    if g.wordle.guesses.len() >= 6 {
        g.wordle.finished = true;
        g.wordle.won = false;
        if counts {
            g.stats.wordle_played += 1;
            g.stats.wordle_streak = 0;
        }
        g.wordle.status_msg = format!("Word was {} — tap New Word to play again!", g.wordle.target_string());
        return GameCommand::StatsChanged;
    }

    let left = 6 - g.wordle.guesses.len();
    g.wordle.status_msg = format!("{left} guesses remaining");
    GameCommand::Redraw
}

pub fn wordle_new_random(g: &mut GamesState) -> GameCommand {
    let prev = g.wordle.target;
    let mut next = WordleState::new_random(&mut g.rng_state);
    for _ in 0..8 {
        if next.target != prev {
            break;
        }
        next = WordleState::new_random(&mut g.rng_state);
    }
    let old = std::mem::replace(&mut g.wordle, next);
    if old.is_daily {
        g.wordle_today = Some(old);
    }
    GameCommand::RedrawFull
}

pub fn wordle_daily(g: &mut GamesState) -> GameCommand {
    let today = daily_day_number();
    if g.wordle.is_daily && g.wordle.daily_id == today {
        if !g.wordle.finished {
            g.wordle.status_msg = "This is today's word.".to_string();
        }
        return GameCommand::Redraw;
    }
    g.wordle = match g.wordle_today.take() {
        Some(kept) if kept.daily_id == today => kept,
        _ => WordleState::new_daily(),
    };
    GameCommand::RedrawFull
}

pub fn wordle_hint(g: &mut GamesState) -> GameCommand {
    if g.wordle.finished {
        return GameCommand::None;
    }
    // Reveal one position not yet solved as Exact
    let mut revealed_pos = [false; 5];
    for (_, marks) in &g.wordle.guesses {
        for i in 0..5 {
            if marks[i] == TileMark::Exact {
                revealed_pos[i] = true;
            }
        }
    }
    let idx = (0..5).find(|&i| !revealed_pos[i]).unwrap_or(0);
    let ch = g.wordle.target[idx] as char;
    g.wordle.hint_used = true;
    g.wordle.status_msg = format!("Hint: Letter #{} is '{}'", idx + 1, ch);
    GameCommand::Redraw
}

pub fn draw_wordle(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, h: i32) {
    let mode_lbl = if g.wordle.is_daily {
        format!("Daily #{}  ·  Streak: {} (Best {})", g.wordle.daily_id % 1000, g.stats.wordle_streak, g.stats.wordle_best_streak)
    } else {
        format!("Unlimited Mode  ·  Won: {}  ·  Streak: {}", g.stats.wordle_won, g.stats.wordle_streak)
    };
    let top = g.draw_header(canvas, fonts, w, "WORDLE", &mode_lbl, Some(("New Word", GameAction::WordleNewRandom)));

    // Compact action strip & e-ink shading legend
    let bar_y = top + 20;
    g.draw_btn(canvas, fonts, Rect::new(36, bar_y, 190, 64), "Daily", g.wordle.is_daily, GameAction::WordleDaily);
    g.draw_btn(canvas, fonts, Rect::new(242, bar_y, 170, 64), "Hint", false, GameAction::WordleHint);

    // Clear visual legend on the right so e-ink grayscale states are crystal clear
    let lx = 520;
    let ly = bar_y + 12;
    canvas.fill_rounded_rect(Rect::new(lx, ly, 42, 42), 8, BLACK, None);
    fonts.draw_text(canvas, lx + 54, ly + 8, "Exact", 24.0, true, BLACK, Some(120));

    let lx2 = lx + 210;
    let present_r = Rect::new(lx2, ly, 42, 42);
    canvas.fill_rounded_rect(present_r, 8, RULE_GRAY, Some((5, BLACK)));
    canvas.fill_rect(Rect::new(present_r.x + 26, present_r.y + 6, 10, 10), BLACK);
    fonts.draw_text(canvas, lx2 + 54, ly + 8, "Wrong Spot", 24.0, true, BLACK, Some(220));

    let lx3 = lx2 + 280;
    canvas.fill_rounded_rect(Rect::new(lx3, ly, 42, 42), 8, LIGHT_BG, Some((2, MID_GRAY)));
    fonts.draw_text(canvas, lx3 + 54, ly + 8, "Not in Word", 24.0, false, DARK_GRAY, Some(220));

    // 5x6 Tile Grid (164x164 tiles!)
    let tile = 164;
    let gap = 20;
    let grid_w = 5 * tile + 4 * gap;
    let sx = (w - grid_w) / 2;
    let sy = bar_y + 104;

    for row in 0..6 {
        for col in 0..5 {
            let tx = sx + col as i32 * (tile + gap);
            let ty = sy + row as i32 * (tile + gap);
            let r = Rect::new(tx, ty, tile, tile);

            if row < g.wordle.guesses.len() {
                let (word, marks) = g.wordle.guesses[row];
                let ch = (word[col] as char).to_string();
                match marks[col] {
                    TileMark::Exact => {
                        canvas.fill_rounded_rect(r, 18, BLACK, None);
                        fonts.draw_centered(canvas, tx + tile / 2, ty + tile / 2, &ch, 80.0, true, WHITE, Some(tile));
                    }
                    TileMark::Present => {
                        canvas.fill_rounded_rect(r, 18, RULE_GRAY, Some((7, BLACK)));
                        // Corner square marker makes "Wrong Spot" unmistakable on e-ink
                        canvas.fill_rect(Rect::new(tx + tile - 32, ty + 14, 18, 18), BLACK);
                        fonts.draw_centered(canvas, tx + tile / 2, ty + tile / 2, &ch, 80.0, true, BLACK, Some(tile));
                    }
                    _ => {
                        canvas.fill_rounded_rect(r, 18, LIGHT_BG, Some((3, MID_GRAY)));
                        fonts.draw_centered(canvas, tx + tile / 2, ty + tile / 2, &ch, 80.0, true, DARK_GRAY, Some(tile));
                    }
                }
            } else if row == g.wordle.guesses.len() && !g.wordle.finished {
                if col < g.wordle.current.len() {
                    let ch = (g.wordle.current[col] as char).to_string();
                    canvas.fill_rounded_rect(r, 18, WHITE, Some((6, BLACK)));
                    fonts.draw_centered(canvas, tx + tile / 2, ty + tile / 2, &ch, 80.0, true, BLACK, Some(tile));
                } else {
                    let bw = if col == g.wordle.current.len() { 5 } else { 3 };
                    canvas.fill_rounded_rect(r, 18, WHITE, Some((bw, if col == g.wordle.current.len() { BLACK } else { MID_GRAY })));
                }
            } else {
                canvas.fill_rounded_rect(r, 18, WHITE, Some((3, RULE_GRAY)));
            }
        }
    }

    // Status message pill
    let msg_y = sy + 6 * (tile + gap) + 18;
    let msg_r = Rect::new(140, msg_y, w - 280, 74);
    let msg_bg = if g.wordle.finished { LIGHT_BG } else { WHITE };
    canvas.fill_rounded_rect(msg_r, 18, msg_bg, Some((3, BLACK)));
    fonts.draw_centered(canvas, w / 2, msg_y + 37, &g.wordle.status_msg, 30.0, true, BLACK, Some(msg_r.w - 40));

    // Tactile On-Screen QWERTY Keyboard
    let kb_y = msg_y + 104;
    let key_h = 152;
    let key_gap = 14;
    let rows = ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];

    // Row 0: 10 letters
    let r0_w = (w - 64 - 9 * key_gap) / 10;
    let r0_sx = (w - (10 * r0_w + 9 * key_gap)) / 2;
    for (i, ch) in rows[0].chars().enumerate() {
        let kr = Rect::new(r0_sx + i as i32 * (r0_w + key_gap), kb_y, r0_w, key_h);
        draw_wordle_key(g, canvas, fonts, kr, ch);
    }

    // Row 1: 9 letters centered
    let r1_sx = (w - (9 * r0_w + 8 * key_gap)) / 2;
    let r1_y = kb_y + key_h + 18;
    for (i, ch) in rows[1].chars().enumerate() {
        let kr = Rect::new(r1_sx + i as i32 * (r0_w + key_gap), r1_y, r0_w, key_h);
        draw_wordle_key(g, canvas, fonts, kr, ch);
    }

    // Row 2: ENTER + 7 letters + DEL
    let r2_y = r1_y + key_h + 18;
    let wide_w = (r0_w * 3) / 2;
    let total_r2 = wide_w * 2 + 7 * r0_w + 8 * key_gap;
    let mut cx = (w - total_r2) / 2;

    let ent_r = Rect::new(cx, r2_y, wide_w, key_h);
    g.draw_btn(canvas, fonts, ent_r, "ENTER", true, GameAction::WordleEnter);
    cx += wide_w + key_gap;

    for ch in rows[2].chars() {
        let kr = Rect::new(cx, r2_y, r0_w, key_h);
        draw_wordle_key(g, canvas, fonts, kr, ch);
        cx += r0_w + key_gap;
    }

    let del_r = Rect::new(cx, r2_y, wide_w, key_h);
    g.draw_btn(canvas, fonts, del_r, "DEL", false, GameAction::WordleBack);

    let _ = h;
}

fn draw_wordle_key(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, rect: Rect, ch: char) {
    let state = g.wordle.key_state(ch as u8);
    match state {
        TileMark::Exact => {
            canvas.fill_rounded_rect(rect, 16, BLACK, None);
            fonts.draw_centered(canvas, rect.x + rect.w / 2, rect.y + rect.h / 2, &ch.to_string(), 44.0, true, WHITE, Some(rect.w));
        }
        TileMark::Present => {
            canvas.fill_rounded_rect(rect, 16, RULE_GRAY, Some((5, BLACK)));
            canvas.fill_rect(Rect::new(rect.x + rect.w - 22, rect.y + 10, 12, 12), BLACK);
            fonts.draw_centered(canvas, rect.x + rect.w / 2, rect.y + rect.h / 2, &ch.to_string(), 44.0, true, BLACK, Some(rect.w));
        }
        TileMark::Absent => {
            canvas.fill_rounded_rect(rect, 16, LIGHT_BG, Some((2, RULE_GRAY)));
            fonts.draw_centered(canvas, rect.x + rect.w / 2, rect.y + rect.h / 2, &ch.to_string(), 40.0, false, MID_GRAY, Some(rect.w));
        }
        TileMark::Empty => {
            canvas.fill_rounded_rect(rect, 16, WHITE, Some((3, BLACK)));
            fonts.draw_centered(canvas, rect.x + rect.w / 2, rect.y + rect.h / 2, &ch.to_string(), 44.0, true, BLACK, Some(rect.w));
        }
    }
    g.hits.push(GameHit {
        rect,
        action: GameAction::WordleKey(ch),
    });
}

// ============================================================================
// 2. CONNECTIONS (4x4 Category Word Grouping — 12 Built-in Packs + AI New)
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct ConnectionsGroup {
    pub name: String,
    pub level: u8,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConnectionsPuzzle {
    pub title: String,
    pub groups: Vec<ConnectionsGroup>,
}

pub struct ConnectionsState {
    pub pack_idx: usize,
    pub puzzle: ConnectionsPuzzle,
    pub board_words: Vec<String>,
    pub selected: Vec<usize>,
    pub solved_groups: Vec<ConnectionsGroup>,
    pub mistakes_left: u8,
    pub tried: Vec<Vec<String>>,
    pub finished: bool,
    pub won: bool,
    pub status_msg: String,
}

fn builtin_connections() -> Vec<ConnectionsPuzzle> {
    let mk = |title: &str, g: [(&str, u8, [&str; 4]); 4]| ConnectionsPuzzle {
        title: title.to_string(),
        groups: g
            .into_iter()
            .map(|(n, lvl, ws)| ConnectionsGroup {
                name: n.to_string(),
                level: lvl,
                words: ws.into_iter().map(|s| s.to_string()).collect(),
            })
            .collect(),
    };

    vec![
        mk("Morning Studio", [
            ("COFFEE DRINKS", 1, ["LATTE", "MOCHA", "ESPRESSO", "CORTADO"]),
            ("PAPER SIZES", 2, ["LETTER", "LEGAL", "FOLIO", "TABLOID"]),
            ("TYPOGRAPHY TERMS", 3, ["SERIF", "KERNING", "LEADING", "GLYPH"]),
            ("___ PRESS", 4, ["FRENCH", "BENCH", "PRINTING", "FULL COURT"]),
        ]),
        mk("Hermes Fleet", [
            ("CHESS PIECES", 1, ["ROOK", "KNIGHT", "BISHOP", "PAWN"]),
            ("DATA STRUCTURES", 2, ["STACK", "QUEUE", "HEAP", "GRAPH"]),
            ("PLANETS & MOONS", 3, ["TITAN", "EUROPA", "MARS", "VENUS"]),
            ("THINGS WITH KEYS", 4, ["PIANO", "MAP", "FLORIDA", "CIPHER"]),
        ]),
        mk("Sunday Broadsheet", [
            ("WEATHER PHENOMENA", 1, ["HAIL", "SLEET", "DRIZZLE", "SQUALL"]),
            ("CLASSIC NOVELS", 2, ["DUNE", "EMMA", "DRACULA", "ULYSSES"]),
            ("CARD GAMES", 3, ["BRIDGE", "HEARTS", "EUCHRE", "SPADES"]),
            ("DOUBLE MEANING: DECK", 4, ["SHIP", "CARDS", "PATIO", "SLIDES"]),
        ]),
        mk("Kitchen & Pantry", [
            ("FRESH HERBS", 1, ["BASIL", "THYME", "SAGE", "DILL"]),
            ("PASTA SHAPES", 2, ["PENNE", "ORZO", "FUSILLI", "RIGATONI"]),
            ("COOKING VERBS", 3, ["BRAISE", "SEAR", "POACH", "BLANCH"]),
            ("___ BUTTER", 4, ["PEANUT", "APPLE", "COCOA", "FLY"]),
        ]),
        mk("Music Room", [
            ("STRING INSTRUMENTS", 1, ["VIOLA", "CELLO", "HARP", "BANJO"]),
            ("MUSICAL TEMPOS", 2, ["PRESTO", "ADAGIO", "ALLEGRO", "LARGO"]),
            ("JAZZ LEGENDS", 3, ["MILES", "MONK", "MINGUS", "COLTRANE"]),
            ("WORDS AFTER 'BLUE'", 4, ["NOTE", "PRINT", "MOON", "GRASS"]),
        ]),
        mk("Outdoors & Trail", [
            ("TREES", 1, ["CEDAR", "BIRCH", "MAPLE", "ASPEN"]),
            ("LANDFORMS", 2, ["FJORD", "MESA", "DELTA", "ATOLL"]),
            ("CAMPING GEAR", 3, ["TENT", "LANTERN", "COMPASS", "THERMOS"]),
            ("___ TRAIL", 4, ["PAPER", "HAPPY", "VAPOR", "BLAZE"]),
        ]),
        mk("Science Lab", [
            ("NOBLE GASES", 1, ["NEON", "ARGON", "XENON", "HELIUM"]),
            ("UNITS OF MEASURE", 2, ["JOULE", "WATT", "OHM", "TESLA"]),
            ("LAB EQUIPMENT", 3, ["BEAKER", "PIPETTE", "PRISM", "SCALPEL"]),
            ("FAMOUS PHYSICISTS", 4, ["CURIE", "FERMI", "BOHR", "DIRAC"]),
        ]),
        mk("Architecture", [
            ("BUILDING PARTS", 1, ["ARCH", "DOME", "COLUMN", "VAULT"]),
            ("STONE MATERIALS", 2, ["SLATE", "MARBLE", "GRANITE", "QUARTZ"]),
            ("FAMOUS BRIDGES", 3, ["TOWER", "GOLDEN", "BROOKLYN", "RIALTO"]),
            ("___ HOUSE", 4, ["LIGHT", "GREEN", "OPERA", "POWER"]),
        ]),
        mk("Ocean Voyage", [
            ("SEA CREATURES", 1, ["ORCA", "NARWHAL", "MANTA", "NAUTILUS"]),
            ("PARTS OF A SHIP", 2, ["KEEL", "MAST", "HELM", "STERN"]),
            ("KNOT TYPES", 3, ["BOWLINE", "CLOVE", "SQUARE", "HALF HITCH"]),
            ("THINGS THAT CRASH", 4, ["WAVE", "SERVER", "MARKET", "PARTY"]),
        ]),
        mk("Cinema Night", [
            ("FILM GENRES", 1, ["NOIR", "WESTERN", "SATIRE", "MUSICAL"]),
            ("CAMERA SHOTS", 2, ["PAN", "DOLLY", "ZOOM", "TILT"]),
            ("DIRECTORS", 3, ["KUBRICK", "HITCHCOCK", "KUROSAWA", "NOLAN"]),
            ("___ CUT", 4, ["SHORT", "PAPER", "POWER", "CREW"]),
        ]),
        mk("Workshop", [
            ("HAND TOOLS", 1, ["CHISEL", "PLANE", "MALLET", "WRENCH"]),
            ("WOOD JOINTS", 2, ["DOVETAIL", "MORTISE", "MITER", "DADO"]),
            ("METALS", 3, ["COPPER", "BRASS", "PEWTER", "COBALT"]),
            ("___ IRON", 4, ["CAST", "GRID", "WAFFLE", "FLAT"]),
        ]),
        mk("Game Night", [
            ("BOARD GAMES", 1, ["GO", "CATAN", "RISK", "OTHELLO"]),
            ("CASINO TERMS", 2, ["BLIND", "FLOP", "ANTE", "HOUSE"]),
            ("DICE & CHANCE", 3, ["PIP", "ROLL", "ODDS", "STREAK"]),
            ("___ KING", 4, ["LION", "BURGER", "SUN", "PROM"]),
        ]),
    ]
}

impl ConnectionsState {
    pub fn new(pack_idx: usize, rng: &mut u64) -> Self {
        let packs = builtin_connections();
        let idx = pack_idx % packs.len();
        Self::from_puzzle(idx, packs[idx].clone(), rng)
    }

    pub fn from_puzzle(pack_idx: usize, puzzle: ConnectionsPuzzle, rng: &mut u64) -> Self {
        let mut words: Vec<String> = puzzle
            .groups
            .iter()
            .flat_map(|g| g.words.iter().cloned())
            .collect();
        shuffle_slice(&mut words, rng);
        Self {
            pack_idx,
            puzzle,
            board_words: words,
            selected: Vec::new(),
            solved_groups: Vec::new(),
            mistakes_left: 4,
            tried: Vec::new(),
            finished: false,
            won: false,
            status_msg: "Select 4 related words, then tap Submit.".to_string(),
        }
    }
}

fn shuffle_slice<T>(slice: &mut [T], rng: &mut u64) {
    let n = slice.len();
    for i in (1..n).rev() {
        let j = (xorshift64(rng) as usize) % (i + 1);
        slice.swap(i, j);
    }
}

pub fn conn_toggle(g: &mut GamesState, idx: usize) -> GameCommand {
    if g.connections.finished || idx >= g.connections.board_words.len() {
        return GameCommand::None;
    }
    if let Some(pos) = g.connections.selected.iter().position(|&x| x == idx) {
        g.connections.selected.remove(pos);
        return GameCommand::Redraw;
    }
    if g.connections.selected.len() < 4 {
        g.connections.selected.push(idx);
        return GameCommand::Redraw;
    }
    g.connections.status_msg = "4 words are picked. Tap Submit, or tap one to put it back.".to_string();
    GameCommand::Redraw
}

pub fn conn_shuffle(g: &mut GamesState) -> GameCommand {
    if g.connections.board_words.is_empty() {
        return GameCommand::None;
    }
    let game = &mut g.connections;
    let picked: Vec<String> = game.selected.iter().map(|&i| game.board_words[i].clone()).collect();
    shuffle_slice(&mut game.board_words, &mut g.rng_state);
    game.selected = picked.iter().filter_map(|w| game.board_words.iter().position(|b| b == w)).collect();
    GameCommand::Redraw
}

pub fn conn_deselect(g: &mut GamesState) -> GameCommand {
    g.connections.selected.clear();
    GameCommand::Redraw
}

pub fn conn_submit(g: &mut GamesState) -> GameCommand {
    if g.connections.finished {
        return GameCommand::None;
    }
    if g.connections.selected.len() != 4 {
        g.connections.status_msg = "Pick exactly 4 words first.".to_string();
        return GameCommand::Redraw;
    }
    let mut picked: Vec<String> = g
        .connections
        .selected
        .iter()
        .map(|&i| g.connections.board_words[i].clone())
        .collect();
    picked.sort();
    if g.connections.tried.contains(&picked) {
        g.connections.status_msg = "You already tried these 4 words.".to_string();
        return GameCommand::Redraw;
    }

    let mut one_away = false;
    let mut matched: Option<ConnectionsGroup> = None;

    for grp in &g.connections.puzzle.groups {
        let already = g.connections.solved_groups.iter().any(|sg| sg.name == grp.name);
        if already {
            continue;
        }
        let hits = picked.iter().filter(|w| grp.words.contains(w)).count();
        if hits == 4 {
            matched = Some(grp.clone());
            break;
        }
        if hits == 3 {
            one_away = true;
        }
    }

    if let Some(grp) = matched {
        g.connections.board_words.retain(|w| !grp.words.contains(w));
        g.connections.selected.clear();
        g.connections.status_msg = format!("Solved: {}!", grp.name);
        g.connections.solved_groups.push(grp);
        if g.connections.board_words.is_empty() {
            g.connections.finished = true;
            g.connections.won = true;
            g.stats.connections_won += 1;
            g.connections.status_msg = if g.connections.mistakes_left == 4 {
                "Perfect! All 4 categories solved!".to_string()
            } else {
                "All 4 categories solved!".to_string()
            };
            let idx = g.connections.pack_idx;
            if builtin_connections()[idx].title == g.connections.puzzle.title {
                g.stats.connections_next = idx + 1;
            }
            return GameCommand::StatsChanged;
        }
        return GameCommand::Redraw;
    }

    g.connections.tried.push(picked);
    g.connections.mistakes_left = g.connections.mistakes_left.saturating_sub(1);
    if g.connections.mistakes_left == 0 {
        g.connections.finished = true;
        g.connections.won = false;
        // Reveal remaining groups
        for grp in &g.connections.puzzle.groups {
            if !g.connections.solved_groups.iter().any(|sg| sg.name == grp.name) {
                g.connections.solved_groups.push(grp.clone());
            }
        }
        g.connections.board_words.clear();
        g.connections.selected.clear();
        g.connections.status_msg = "Out of mistakes — all groups revealed. Try Next Pack!".to_string();
        return GameCommand::RedrawFull;
    }

    g.connections.status_msg = if one_away {
        format!("One away! ({} mistakes left)", g.connections.mistakes_left)
    } else {
        format!("Not a group — {} mistakes left", g.connections.mistakes_left)
    };
    GameCommand::Redraw
}

pub fn conn_next_pack(g: &mut GamesState) -> GameCommand {
    let next_idx = (g.connections.pack_idx + 1) % builtin_connections().len();
    g.connections = ConnectionsState::new(next_idx, &mut g.rng_state);
    GameCommand::RedrawFull
}

pub fn draw_connections(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let sub = format!(
        "Pack: {}  ·  Solved: {} total",
        g.connections.puzzle.title, g.stats.connections_won
    );
    let top = g.draw_header(canvas, fonts, w, "CONNECTIONS", &sub, Some(("Next Pack", GameAction::ConnNextPack)));

    let pad = 64;
    let mut y = top + 36;

    // Mistakes indicator & AI button row
    fonts.draw_text(canvas, pad, y + 18, "Mistakes remaining:", 28.0, true, BLACK, Some(380));
    for i in 0..4u8 {
        let cx = pad + 390 + i as i32 * 48;
        let cy = y + 34;
        if i < g.connections.mistakes_left {
            canvas.fill_circle(cx, cy, 14, BLACK);
        } else {
            canvas.fill_circle(cx, cy, 14, RULE_GRAY);
            canvas.fill_circle(cx, cy, 9, WHITE);
        }
    }
    g.draw_btn(
        canvas,
        fonts,
        Rect::new(w - pad - 250, y, 250, 68),
        "AI New Pack",
        false,
        GameAction::RequestAiConnections,
    );
    y += 96;

    // Solved banners at top
    let banner_w = w - pad * 2;
    for grp in &g.connections.solved_groups {
        let br = Rect::new(pad, y, banner_w, 174);
        let (bg, fg, stars) = match grp.level {
            1 => (LIGHT_BG, BLACK, "★"),
            2 => (RULE_GRAY, BLACK, "★★"),
            3 => (DARK_GRAY, WHITE, "★★★"),
            _ => (BLACK, WHITE, "★★★★"),
        };
        canvas.fill_rounded_rect(br, 24, bg, Some((4, BLACK)));
        fonts.draw_centered(
            canvas,
            w / 2,
            y + 58,
            &format!("{}  {}", stars, grp.name),
            34.0,
            true,
            fg,
            Some(banner_w - 48),
        );
        fonts.draw_centered(
            canvas,
            w / 2,
            y + 118,
            &grp.words.join("  ·  "),
            28.0,
            false,
            fg,
            Some(banner_w - 48),
        );
        y += 196;
    }

    // Remaining 4-column word cards
    let cols = 4;
    let gap = 24;
    let card_w = (banner_w - gap * (cols - 1)) / cols;
    let card_h = 196;
    for (idx, word) in g.connections.board_words.iter().enumerate() {
        let r_i = (idx / 4) as i32;
        let c_i = (idx % 4) as i32;
        let cx = pad + c_i * (card_w + gap);
        let cy = y + r_i * (card_h + gap);
        let rect = Rect::new(cx, cy, card_w, card_h);
        let is_sel = g.connections.selected.contains(&idx);
        let (bg, fg) = if is_sel { (BLACK, WHITE) } else { (WHITE, BLACK) };
        canvas.fill_rounded_rect(rect, 24, bg, Some((4, BLACK)));
        let fsize = if word.len() >= 9 { 29.0 } else { 34.0 };
        fonts.draw_centered(canvas, cx + card_w / 2, cy + card_h / 2, word, fsize, true, fg, Some(card_w - 20));
        g.hits.push(GameHit {
            rect,
            action: GameAction::ConnToggle(idx),
        });
    }

    // Status message & Bottom controls
    let msg_y = 2040;
    let msg_r = Rect::new(pad, msg_y, banner_w, 76);
    canvas.fill_rounded_rect(msg_r, 18, LIGHT_BG, Some((3, BLACK)));
    fonts.draw_centered(canvas, w / 2, msg_y + 38, &g.connections.status_msg, 30.0, true, BLACK, Some(banner_w - 40));

    let btn_y = 2160;
    let bw = (banner_w - 48) / 3;
    g.draw_btn(canvas, fonts, Rect::new(pad, btn_y, bw, 96), "Shuffle", false, GameAction::ConnShuffle);
    g.draw_btn(canvas, fonts, Rect::new(pad + bw + 24, btn_y, bw, 96), "Deselect", false, GameAction::ConnDeselect);
    let can_submit = g.connections.selected.len() == 4 && !g.connections.finished;
    g.draw_btn(
        canvas,
        fonts,
        Rect::new(pad + (bw + 24) * 2, btn_y, bw, 96),
        "Submit",
        can_submit,
        GameAction::ConnSubmit,
    );
}

// ============================================================================
// 3. MINI CROSSWORD (5x5 Verified Puzzles + AI New)
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct CrosswordClue {
    pub num: u8,
    pub clue: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CrosswordPuzzle {
    pub title: String,
    pub grid: Vec<String>,
    pub across: Vec<CrosswordClue>,
    pub down: Vec<CrosswordClue>,
}

pub struct CrosswordState {
    pub idx: usize,
    pub puzzle: CrosswordPuzzle,
    pub entries: [[u8; 5]; 5],
    pub numbers: [[u8; 5]; 5],
    pub wrong_marks: [[bool; 5]; 5],
    pub sel_r: usize,
    pub sel_c: usize,
    pub across_dir: bool,
    pub solved: bool,
    pub status_msg: String,
}

fn compute_clue_numbers(grid: &[String]) -> [[u8; 5]; 5] {
    let mut nums = [[0u8; 5]; 5];
    let mut cur = 1u8;
    let is_block = |r: i32, c: i32| -> bool {
        if r < 0 || r >= 5 || c < 0 || c >= 5 {
            return true;
        }
        grid[r as usize].as_bytes()[c as usize] == b'#'
    };
    for r in 0..5i32 {
        for c in 0..5i32 {
            if is_block(r, c) {
                continue;
            }
            let starts_a = is_block(r, c - 1) && !is_block(r, c + 1);
            let starts_d = is_block(r - 1, c) && !is_block(r + 1, c);
            if starts_a || starts_d {
                nums[r as usize][c as usize] = cur;
                cur += 1;
            }
        }
    }
    nums
}

fn builtin_crosswords() -> Vec<CrosswordPuzzle> {
    let mk = |title: &str, rows: [&str; 5], across: &[(u8, &str)], down: &[(u8, &str)]| CrosswordPuzzle {
        title: title.to_string(),
        grid: rows.into_iter().map(|s| s.to_string()).collect(),
        across: across.iter().map(|&(n, c)| CrosswordClue { num: n, clue: c.to_string() }).collect(),
        down: down.iter().map(|&(n, c)| CrosswordClue { num: n, clue: c.to_string() }).collect(),
    };

    vec![
        // Grid: #SPY# / ATLAS / REACH / CACHE / #MET#
        // Numbers: (0,1)=1 (0,2)=2 (0,3)=3 | (1,0)=4 (1,4)=5 | (2,0)=6 | (3,0)=7 | (4,1)=8
        mk(
            "Atlas & Yacht",
            ["#SPY#", "ATLAS", "REACH", "CACHE", "#MET#"],
            &[
                (1, "Undercover intelligence agent"),
                (4, "Book of world maps"),
                (6, "Stretch out to touch"),
                (7, "Fast local memory store"),
                (8, "Encountered, or NYC museum"),
            ],
            &[
                (1, "Hot vapor from a kettle"),
                (2, "Spot or location"),
                (3, "Luxury sailing vessel"),
                (4, "Curved geometric segment"),
                (5, "Pronoun for a ship"),
            ],
        ),
        // Grid: ##WEE / #HALE / CORAL / OPEN# / YES##
        // Numbers: (0,2)=1 (0,3)=2 (0,4)=3 | (1,1)=4 | (2,0)=5 | (3,0)=6 | (4,0)=7
        mk(
            "Reef & Tide",
            ["##WEE", "#HALE", "CORAL", "OPEN#", "YES##"],
            &[
                (1, "Tiny, in Scotland"),
                (4, "Healthy and vigorous"),
                (5, "Colorful ocean reef builder"),
                (6, "Not closed"),
                (7, "Affirmative reply"),
            ],
            &[
                (1, "Goods sold by a merchant"),
                (2, "Energy and style"),
                (3, "Slippery ocean fish"),
                (4, "Wish with optimism"),
                (5, "Playfully shy"),
            ],
        ),
        // Grid: ##NAB / #GORE / WRITE / HISS# / ODE##
        // Numbers: (0,2)=1 (0,3)=2 (0,4)=3 | (1,1)=4 | (2,0)=5 | (3,0)=6 | (4,0)=7
        mk(
            "Poet's Notebook",
            ["##NAB", "#GORE", "WRITE", "HISS#", "ODE##"],
            &[
                (1, "Catch red-handed"),
                (4, "Former VP Al ___"),
                (5, "Put pen to paper"),
                (6, "Cat or kettle warning sound"),
                (7, "Lyric poem of praise"),
            ],
            &[
                (1, "Unwanted sound or static"),
                (2, "Fine ___ (painting, sculpture)"),
                (3, "Pollinating hive insect"),
                (4, "Crossword or spreadsheet pattern"),
                (5, "Question asking which person"),
            ],
        ),
        // Grid: ##SEA / #CHEW / WHALE / OARS# / ORE##
        mk(
            "Deep Water",
            ["##SEA", "#CHEW", "WHALE", "OARS#", "ORE##"],
            &[
                (1, "Salty expanse"),
                (4, "Bite down repeatedly"),
                (5, "Largest ocean mammal"),
                (6, "Rowboat paddles"),
                (7, "Mineral-rich rock"),
            ],
            &[
                (1, "Split fairly with others"),
                (2, "Electric ___ in the Amazon"),
                (3, "Wonder and amazement"),
                (4, "Scorch lightly on a grill"),
                (5, "Try to win over romantically"),
            ],
        ),
        // Grid: ##RED / #CAGY / MOVIE / EVES# / TEN##
        mk(
            "Cinema Night",
            ["##RED", "#CAGY", "MOVIE", "EVES#", "TEN##"],
            &[
                (1, "Color of a stop sign"),
                (4, "Wary and secretive"),
                (5, "Feature film at a theater"),
                (6, "Nights before holidays"),
                (7, "Perfect gymnastics score"),
            ],
            &[
                (1, "Poe's famous black bird"),
                (2, "Protective shield (var. of aegis)"),
                (3, "Color fabric in a vat"),
                (4, "Sheltered coastal bay"),
                (5, "Got together in person"),
            ],
        ),
        // Grid: ##AGE / #FLAY / PRIZE / EAVE# / RYE##
        mk(
            "Harvest Fair",
            ["##AGE", "#FLAY", "PRIZE", "EAVE#", "RYE##"],
            &[
                (1, "Number of candles on a cake"),
                (4, "Criticize harshly"),
                (5, "Blue-ribbon trophy"),
                (6, "Overhanging roof edge"),
                (7, "Deli bread grain"),
            ],
            &[
                (1, "Full of life"),
                (2, "Steady fixed look"),
                (3, "Center of a hurricane"),
                (4, "Unravel at the edges"),
                (5, "For each, as in miles ___ hour"),
            ],
        ),
        // Grid: ##PEG / #BIDE / TRAIL / HINT# / EGO##
        mk(
            "Trailhead",
            ["##PEG", "#BIDE", "TRAIL", "HINT#", "EGO##"],
            &[
                (1, "Wooden coat hook"),
                (4, "___ one's time (wait patiently)"),
                (5, "Mountain hiking path"),
                (6, "Helpful little clue"),
                (7, "Sense of self-importance"),
            ],
            &[
                (1, "88-key studio instrument"),
                (2, "Revise a draft"),
                (3, "Thick hair styling product"),
                (4, "Ship's detention room"),
                (5, "Most common English word"),
            ],
        ),
        // Full 5x5 Word Square: HEART / EMBER / ABUSE / RESIN / TREND
        mk(
            "Word Square",
            ["HEART", "EMBER", "ABUSE", "RESIN", "TREND"],
            &[
                (1, "Organ that beats ~100,000 times a day"),
                (6, "Glowing coal in a campfire"),
                (7, "Misuse or mistreat"),
                (8, "Sticky pine sap or epoxy base"),
                (9, "Popular rising style"),
            ],
            &[
                (1, "Card suit above diamonds"),
                (2, "Hot ash left after a blaze"),
                (3, "Improper use"),
                (4, "Amber starts as ancient tree ___"),
                (5, "General direction on a chart"),
            ],
        ),
    ]
}

impl CrosswordState {
    pub fn new(idx: usize) -> Self {
        let list = builtin_crosswords();
        let i = idx % list.len();
        Self::from_puzzle(i, list[i].clone())
    }

    pub fn from_puzzle(idx: usize, puzzle: CrosswordPuzzle) -> Self {
        let numbers = compute_clue_numbers(&puzzle.grid);
        let mut sel_r = 0;
        let mut sel_c = 0;
        'outer: for r in 0..5 {
            for c in 0..5 {
                if puzzle.grid[r].as_bytes()[c] != b'#' {
                    sel_r = r;
                    sel_c = c;
                    break 'outer;
                }
            }
        }
        let mut new = Self {
            idx,
            puzzle,
            entries: [[0u8; 5]; 5],
            numbers,
            wrong_marks: [[false; 5]; 5],
            sel_r,
            sel_c,
            across_dir: true,
            solved: false,
            status_msg: "Tap a square & type below. Tap same square to flip Across/Down.".to_string(),
        };
        new.face_a_word();
        new
    }

    /// The squares of the word through a square.
    pub(super) fn word_at(&self, r: usize, c: usize, across: bool) -> Vec<(usize, usize)> {
        let (mut r, mut c) = (r, c);
        while across && c > 0 && !self.is_block(r, c - 1) {
            c -= 1;
        }
        while !across && r > 0 && !self.is_block(r - 1, c) {
            r -= 1;
        }
        let mut word = Vec::new();
        while r < 5 && c < 5 && !self.is_block(r, c) {
            word.push((r, c));
            if across {
                c += 1;
            } else {
                r += 1;
            }
        }
        word
    }

    /// Turns to the other direction where this one has no word of its own.
    fn face_a_word(&mut self) {
        if self.word_at(self.sel_r, self.sel_c, self.across_dir).len() < 2
            && self.word_at(self.sel_r, self.sel_c, !self.across_dir).len() > 1
        {
            self.across_dir = !self.across_dir;
        }
    }

    /// Goes to the next square, or after the last one to the next word with a gap.
    fn step_on(&mut self) {
        let here = self.word_at(self.sel_r, self.sel_c, self.across_dir);
        let at = here.iter().position(|&s| s == (self.sel_r, self.sel_c)).unwrap_or(0);
        if let Some(&(r, c)) = here.get(at + 1) {
            (self.sel_r, self.sel_c) = (r, c);
            return;
        }
        let words = |across: bool| -> Vec<Vec<(usize, usize)>> {
            (0..25)
                .filter(|i| !self.is_block(i / 5, i % 5))
                .map(|i| ((i / 5, i % 5), self.word_at(i / 5, i % 5, across)))
                .filter(|(start, word)| word.len() > 1 && word[0] == *start)
                .map(|(_, word)| word)
                .collect()
        };
        let mut same = words(self.across_dir);
        let now = same.iter().position(|w| *w == here).unwrap_or(0);
        same.rotate_left(now);
        let same = same.into_iter().map(|w| (self.across_dir, w));
        let other = words(!self.across_dir).into_iter().map(|w| (!self.across_dir, w));
        let gap = same.chain(other).find_map(|(across, word)| {
            word.into_iter().find(|&(r, c)| self.entries[r][c] == 0).map(|(r, c)| (across, r, c))
        });
        if let Some((across, r, c)) = gap {
            (self.across_dir, self.sel_r, self.sel_c) = (across, r, c);
        }
    }

    fn is_block(&self, r: usize, c: usize) -> bool {
        self.puzzle.grid[r].as_bytes()[c] == b'#'
    }

    fn active_word_start(&self) -> (usize, usize) {
        let mut r = self.sel_r;
        let mut c = self.sel_c;
        if self.across_dir {
            while c > 0 && !self.is_block(r, c - 1) {
                c -= 1;
            }
        } else {
            while r > 0 && !self.is_block(r - 1, c) {
                r -= 1;
            }
        }
        (r, c)
    }

    fn in_active_word(&self, r: usize, c: usize) -> bool {
        if self.is_block(r, c) {
            return false;
        }
        let (sr, sc) = self.active_word_start();
        if self.across_dir {
            if r != sr {
                return false;
            }
            let mut cc = sc;
            while cc < 5 && !self.is_block(sr, cc) {
                if cc == c {
                    return true;
                }
                cc += 1;
            }
            false
        } else {
            if c != sc {
                return false;
            }
            let mut rr = sr;
            while rr < 5 && !self.is_block(rr, sc) {
                if rr == r {
                    return true;
                }
                rr += 1;
            }
            false
        }
    }

    fn active_clue_text(&self) -> String {
        let (sr, sc) = self.active_word_start();
        let num = self.numbers[sr][sc];
        let list = if self.across_dir {
            &self.puzzle.across
        } else {
            &self.puzzle.down
        };
        let dir = if self.across_dir { "A" } else { "D" };
        if let Some(c) = list.iter().find(|x| x.num == num) {
            format!("{num}{dir}: {}", c.clue)
        } else {
            format!("{num}{dir}")
        }
    }

    pub(super) fn check_solved(&self) -> bool {
        for r in 0..5 {
            for c in 0..5 {
                let target = self.puzzle.grid[r].as_bytes()[c];
                if target != b'#' && self.entries[r][c] != target {
                    return false;
                }
            }
        }
        true
    }
}

pub fn cross_select(g: &mut GamesState, r: usize, c: usize) -> GameCommand {
    if r >= 5 || c >= 5 || g.crossword.is_block(r, c) {
        return GameCommand::None;
    }
    if g.crossword.sel_r == r && g.crossword.sel_c == c {
        g.crossword.across_dir = !g.crossword.across_dir;
    } else {
        g.crossword.sel_r = r;
        g.crossword.sel_c = c;
    }
    g.crossword.face_a_word();
    GameCommand::Redraw
}

pub fn cross_flip_dir(g: &mut GamesState) -> GameCommand {
    g.crossword.across_dir = !g.crossword.across_dir;
    g.crossword.face_a_word();
    GameCommand::Redraw
}

pub fn cross_key(g: &mut GamesState, ch: char) -> GameCommand {
    let up = ch.to_ascii_uppercase() as u8;
    if !up.is_ascii_uppercase() {
        return GameCommand::None;
    }
    let (r, c) = (g.crossword.sel_r, g.crossword.sel_c);
    if g.crossword.solved || g.crossword.is_block(r, c) {
        return GameCommand::None;
    }
    g.crossword.entries[r][c] = up;
    g.crossword.wrong_marks[r][c] = false;
    g.crossword.step_on();
    cross_filled(g)
}

/// After a letter was put in: is that all?
fn cross_filled(g: &mut GamesState) -> GameCommand {
    if g.crossword.solved || !g.crossword.check_solved() {
        return GameCommand::Redraw;
    }
    g.crossword.solved = true;
    g.crossword.wrong_marks = [[false; 5]; 5];
    g.stats.crossword_won += 1;
    let idx = g.crossword.idx;
    if builtin_crosswords()[idx].title == g.crossword.puzzle.title {
        g.stats.crossword_next = idx + 1;
    }
    g.crossword.status_msg = format!("Solved '{}'!! Tap Next Mini or AI New.", g.crossword.puzzle.title);
    GameCommand::StatsChanged
}

pub fn cross_back(g: &mut GamesState) -> GameCommand {
    if g.crossword.solved {
        return GameCommand::None;
    }
    let (r, c) = (g.crossword.sel_r, g.crossword.sel_c);
    if g.crossword.entries[r][c] != 0 {
        g.crossword.entries[r][c] = 0;
        g.crossword.wrong_marks[r][c] = false;
    } else if g.crossword.across_dir && c > 0 && !g.crossword.is_block(r, c - 1) {
        g.crossword.sel_c = c - 1;
        g.crossword.entries[r][c - 1] = 0;
    } else if !g.crossword.across_dir && r > 0 && !g.crossword.is_block(r - 1, c) {
        g.crossword.sel_r = r - 1;
        g.crossword.entries[r - 1][c] = 0;
    }
    GameCommand::Redraw
}

pub fn cross_check(g: &mut GamesState) -> GameCommand {
    let mut wrong = 0;
    let mut empty = 0;
    for r in 0..5 {
        for c in 0..5 {
            let target = g.crossword.puzzle.grid[r].as_bytes()[c];
            if target == b'#' {
                continue;
            }
            let got = g.crossword.entries[r][c];
            if got == 0 {
                empty += 1;
                g.crossword.wrong_marks[r][c] = false;
            } else if got != target {
                wrong += 1;
                g.crossword.wrong_marks[r][c] = true;
            } else {
                g.crossword.wrong_marks[r][c] = false;
            }
        }
    }
    g.crossword.status_msg = if wrong == 0 && empty == 0 {
        "Every single letter is correct!".to_string()
    } else if wrong == 0 {
        format!("All filled letters look good! ({empty} empty)")
    } else {
        format!("{wrong} letter(s) marked with '/' need another look.")
    };
    GameCommand::Redraw
}

pub fn cross_reveal(g: &mut GamesState) -> GameCommand {
    let (r, c) = (g.crossword.sel_r, g.crossword.sel_c);
    if g.crossword.solved || g.crossword.is_block(r, c) {
        return GameCommand::None;
    }
    let ch = g.crossword.puzzle.grid[r].as_bytes()[c];
    g.crossword.entries[r][c] = ch;
    g.crossword.wrong_marks[r][c] = false;
    g.crossword.status_msg = format!("Revealed '{}'", ch as char);
    cross_filled(g)
}

pub fn cross_next(g: &mut GamesState) -> GameCommand {
    let next = (g.crossword.idx + 1) % builtin_crosswords().len();
    g.crossword = CrosswordState::new(next);
    GameCommand::RedrawFull
}

pub fn draw_crossword(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, _h: i32) {
    let sub = format!(
        "{}  ·  5x5 Mini  ·  Solved: {}",
        g.crossword.puzzle.title, g.stats.crossword_won
    );
    let top = g.draw_header(canvas, fonts, w, "MINI CROSSWORD", &sub, Some(("Next Mini", GameAction::CrossNext)));

    // Action row
    let ay = top + 18;
    let pad = 42;
    let dir_lbl = if g.crossword.across_dir { "Dir: Across" } else { "Dir: Down" };
    g.draw_btn(canvas, fonts, Rect::new(pad, ay, 240, 68), dir_lbl, true, GameAction::CrossFlipDir);
    g.draw_btn(canvas, fonts, Rect::new(pad + 260, ay, 210, 68), "Check", false, GameAction::CrossCheck);
    g.draw_btn(canvas, fonts, Rect::new(pad + 490, ay, 270, 68), "Reveal Letter", false, GameAction::CrossReveal);
    g.draw_btn(canvas, fonts, Rect::new(w - pad - 260, ay, 260, 68), "AI New Mini", false, GameAction::RequestAiCrossword);

    // Top half: Left = 5x5 Crossword Grid (820x820), Right = Across & Down Clues
    let cell = 162;
    let gx = pad;
    let gy = ay + 96;
    for r in 0..5 {
        for c in 0..5 {
            let rx = gx + c as i32 * cell;
            let ry = gy + r as i32 * cell;
            let rect = Rect::new(rx, ry, cell, cell);
            if g.crossword.is_block(r, c) {
                canvas.fill_rect(rect, BLACK);
                continue;
            }
            let is_sel = r == g.crossword.sel_r && c == g.crossword.sel_c;
            let in_word = g.crossword.in_active_word(r, c);
            let bg = if is_sel {
                DARK_GRAY
            } else if in_word {
                RULE_GRAY
            } else {
                WHITE
            };
            let fg = if is_sel { WHITE } else { BLACK };
            canvas.fill_rect(rect, bg);
            canvas.stroke_rect(rect, if is_sel { 8 } else { 3 }, BLACK);

            let num = g.crossword.numbers[r][c];
            if num > 0 {
                fonts.draw_text(canvas, rx + 10, ry + 8, &num.to_string(), 24.0, true, fg, Some(44));
            }
            let ch = g.crossword.entries[r][c];
            if ch != 0 {
                fonts.draw_centered(canvas, rx + cell / 2, ry + cell / 2 + 8, &(ch as char).to_string(), 76.0, true, fg, Some(cell));
            }
            if g.crossword.wrong_marks[r][c] {
                canvas.draw_thick_line(rx + 18, ry + cell - 18, rx + cell - 18, ry + 18, 4, if is_sel { WHITE } else { DARK_GRAY });
            }
            g.hits.push(GameHit {
                rect,
                action: GameAction::CrossCell(r, c),
            });
        }
    }
    canvas.stroke_rect(Rect::new(gx, gy, cell * 5, cell * 5), 6, BLACK);

    // Right column: Clues box
    let clue_x = gx + cell * 5 + 40;
    let clue_w = w - clue_x - pad;
    let clue_r = Rect::new(clue_x, gy, clue_w, cell * 5);
    canvas.fill_rounded_rect(clue_r, 20, LIGHT_BG, Some((3, BLACK)));

    let mut cy = gy + 24;
    fonts.draw_text(canvas, clue_x + 26, cy, "ACROSS", 28.0, true, BLACK, Some(clue_w - 52));
    cy += 42;
    for cl in &g.crossword.puzzle.across {
        let line = format!("{}. {}", cl.num, cl.clue);
        for wl in fonts.wrap_lines(&line, 24.0, false, clue_w - 52) {
            if cy > gy + 380 {
                break;
            }
            fonts.draw_text(canvas, clue_x + 26, cy, &wl, 24.0, false, BLACK, Some(clue_w - 52));
            cy += 33;
        }
    }

    cy = (cy + 14).max(gy + 410);
    canvas.fill_rect(Rect::new(clue_x + 24, cy, clue_w - 48, 3), BLACK);
    cy += 18;
    fonts.draw_text(canvas, clue_x + 26, cy, "DOWN", 28.0, true, BLACK, Some(clue_w - 52));
    cy += 42;
    for cl in &g.crossword.puzzle.down {
        let line = format!("{}. {}", cl.num, cl.clue);
        for wl in fonts.wrap_lines(&line, 24.0, false, clue_w - 52) {
            if cy > gy + cell * 5 - 34 {
                break;
            }
            fonts.draw_text(canvas, clue_x + 26, cy, &wl, 24.0, false, BLACK, Some(clue_w - 52));
            cy += 33;
        }
    }

    // Active clue spotlight banner
    let spot_y = gy + cell * 5 + 32;
    let spot_r = Rect::new(pad, spot_y, w - pad * 2, 112);
    canvas.fill_rounded_rect(spot_r, 20, BLACK, None);
    let active_clue = g.crossword.active_clue_text();
    fonts.draw_centered(canvas, w / 2, spot_y + 38, &active_clue, 34.0, true, WHITE, Some(spot_r.w - 48));
    fonts.draw_centered(canvas, w / 2, spot_y + 84, &g.crossword.status_msg, 22.0, false, RULE_GRAY, Some(spot_r.w - 48));

    // Built-in tactile QWERTY keyboard at bottom
    let kb_y = spot_y + 146;
    let key_h = 160;
    let key_gap = 14;
    let rows = ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];
    let r0_w = (w - 64 - 9 * key_gap) / 10;
    let r0_sx = (w - (10 * r0_w + 9 * key_gap)) / 2;
    for (i, ch) in rows[0].chars().enumerate() {
        let kr = Rect::new(r0_sx + i as i32 * (r0_w + key_gap), kb_y, r0_w, key_h);
        g.draw_btn(canvas, fonts, kr, &ch.to_string(), false, GameAction::CrossKey(ch));
    }
    let r1_sx = (w - (9 * r0_w + 8 * key_gap)) / 2;
    let r1_y = kb_y + key_h + 18;
    for (i, ch) in rows[1].chars().enumerate() {
        let kr = Rect::new(r1_sx + i as i32 * (r0_w + key_gap), r1_y, r0_w, key_h);
        g.draw_btn(canvas, fonts, kr, &ch.to_string(), false, GameAction::CrossKey(ch));
    }
    let r2_y = r1_y + key_h + 18;
    let wide_w = (r0_w * 3) / 2;
    let total_r2 = wide_w * 2 + 7 * r0_w + 8 * key_gap;
    let mut cx = (w - total_r2) / 2;
    g.draw_btn(canvas, fonts, Rect::new(cx, r2_y, wide_w, key_h), "A/D", true, GameAction::CrossFlipDir);
    cx += wide_w + key_gap;
    for ch in rows[2].chars() {
        g.draw_btn(canvas, fonts, Rect::new(cx, r2_y, r0_w, key_h), &ch.to_string(), false, GameAction::CrossKey(ch));
        cx += r0_w + key_gap;
    }
    g.draw_btn(canvas, fonts, Rect::new(cx, r2_y, wide_w, key_h), "DEL", false, GameAction::CrossBack);
}
