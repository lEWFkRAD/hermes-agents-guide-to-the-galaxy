//! Solitaire: seven columns, one or three cards at a time.
use super::{xorshift64, Act, GameAction, GameCommand, GameHit, GamesState};
use crate::fb::{Canvas, Rect, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, WHITE};
use crate::font::Fonts;

/// 0 to 51: thirteen of each suit, in the order spades, hearts, clubs, diamonds. Red is odd.
pub type Card = u8;

const fn rank(c: Card) -> u8 {
    c % 13
}
const fn suit(c: Card) -> usize {
    (c / 13) as usize
}
const fn red(c: Card) -> bool {
    suit(c) % 2 == 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Stock,
    Waste,
    Home(usize),
    Column(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// Each column with the number of cards that still lie face down.
    pub columns: [(Vec<Card>, usize); 7],
    pub stock: Vec<Card>,
    pub waste: Vec<Card>,
    /// How many cards of each suit are home.
    pub home: [u8; 4],
}

#[derive(Debug, Clone)]
pub struct Solitaire {
    pub table: Table,
    pub draw: usize,
    pub won: bool,
    moves: u32,
    /// Where the picked cards lie: the place and the first card's position in it.
    pub picked: Option<(Place, usize)>,
    shown: Option<Place>,
    history: Vec<Table>,
    say: String,
}

impl Table {
    pub fn deal(rng: &mut u64) -> Self {
        let mut deck: Vec<Card> = (0..52).collect();
        for i in (1..52).rev() {
            deck.swap(i, (xorshift64(rng) % (i as u64 + 1)) as usize);
        }
        let columns = std::array::from_fn(|i| (deck.split_off(deck.len() - i - 1), i));
        Self { columns, stock: deck, waste: vec![], home: [0; 4] }
    }

    pub fn cards(&self, from: Place, at: usize) -> Vec<Card> {
        match from {
            Place::Waste => self.waste.last().copied().into_iter().collect(),
            Place::Home(s) => self.home[s].checked_sub(1).map(|r| s as u8 * 13 + r).into_iter().collect(),
            Place::Column(c) => self.columns[c].0[at..].to_vec(),
            Place::Stock => vec![],
        }
    }

    pub fn fits(&self, cards: &[Card], to: Place) -> bool {
        let Some(&first) = cards.first() else { return false };
        match to {
            Place::Home(_) => cards.len() == 1 && self.home[suit(first)] == rank(first),
            Place::Column(c) => match self.columns[c].0.last() {
                Some(&under) => red(under) != red(first) && rank(under) == rank(first) + 1,
                None => rank(first) == 12,
            },
            _ => false,
        }
    }

    pub fn shift(&mut self, from: Place, at: usize, to: Place) {
        let cards = self.cards(from, at);
        match from {
            Place::Waste => {
                self.waste.pop();
            }
            Place::Home(s) => self.home[s] -= 1,
            Place::Column(c) => {
                let (column, down) = &mut self.columns[c];
                column.truncate(at);
                *down = (*down).min(column.len().saturating_sub(1));
            }
            Place::Stock => {}
        }
        match to {
            Place::Home(_) => self.home[suit(cards[0])] += 1,
            Place::Column(c) => self.columns[c].0.extend(cards),
            _ => {}
        }
    }

    pub fn turn(&mut self, count: usize) {
        if self.stock.is_empty() {
            self.stock = self.waste.drain(..).rev().collect();
        } else {
            let keep = self.stock.len().saturating_sub(count);
            self.waste.extend(self.stock.split_off(keep).into_iter().rev());
        }
    }

    pub fn done(&self) -> bool {
        self.home == [13; 4]
    }

    fn all_open(&self) -> bool {
        self.stock.is_empty() && self.waste.is_empty() && self.columns.iter().all(|(_, down)| *down == 0)
    }

    /// The best place for some cards: home, then a column with cards, then an empty one.
    fn place_for(&self, cards: &[Card], from: Place) -> Option<Place> {
        let home = cards.first().map(|&c| Place::Home(suit(c)));
        let filled = (0..7).filter(|&c| !self.columns[c].0.is_empty()).chain((0..7).filter(|&c| self.columns[c].0.is_empty())).map(Place::Column);
        home.into_iter().chain(filled).filter(|&p| p != from).find(|&p| self.fits(cards, p))
    }

    /// A move that brings the game on, if there is one: from where, which card, and where to.
    pub fn hint(&self) -> Option<(Place, usize, Place)> {
        let last = |c: usize| self.columns[c].0.len().checked_sub(1);
        for (from, at) in (0..7).filter_map(|c| Some((Place::Column(c), last(c)?))).chain([(Place::Waste, 0)]) {
            let cards = self.cards(from, at);
            if let Some(&card) = cards.first().filter(|&&c| self.fits(&[c], Place::Home(0))) {
                return Some((from, at, Place::Home(suit(card))));
            }
        }
        for c in 0..7 {
            let (column, down) = &self.columns[c];
            // Moving a whole open pile turns a card over or empties the column.
            if column.is_empty() || (*down == 0 && rank(column[0]) == 12) {
                continue;
            }
            if let Some(to) = (0..7).map(Place::Column).find(|&p| p != Place::Column(c) && self.fits(&column[*down..], p)) {
                return Some((Place::Column(c), *down, to));
            }
        }
        let card = self.cards(Place::Waste, 0);
        (0..7).map(Place::Column).find(|&p| self.fits(&card, p)).map(|to| (Place::Waste, 0, to))
    }
}

impl Solitaire {
    pub fn new(draw: usize, rng: &mut u64) -> Self {
        Self { table: Table::deal(rng), draw, won: false, moves: 0, picked: None, shown: None, history: vec![], say: "Tap a card, then where it goes. Tap it twice and it finds its own place.".to_string() }
    }

    fn remember(&mut self) {
        self.history.push(self.table.clone());
        if self.history.len() > 400 {
            self.history.remove(0);
        }
        self.moves += 1;
        (self.picked, self.shown) = (None, None);
        self.say.clear();
    }
}

fn settle(g: &mut GamesState) -> GameCommand {
    if g.solitaire.table.done() && !g.solitaire.won {
        g.solitaire.won = true;
        g.solitaire.say = format!("All home in {} moves. You win!", g.solitaire.moves);
        g.stats.solitaire_won += 1;
        return GameCommand::StatsChanged;
    }
    GameCommand::Redraw
}

fn tap(g: &mut GamesState, place: Place, at: usize) -> GameCommand {
    let t = &mut g.solitaire;
    if t.won {
        return GameCommand::None;
    }
    if place == Place::Stock {
        if t.table.stock.is_empty() && t.table.waste.is_empty() {
            return GameCommand::None;
        }
        t.remember();
        t.table.turn(t.draw);
        return GameCommand::Redraw;
    }
    if let Some((from, first)) = t.picked {
        let cards = t.table.cards(from, first);
        let to = if (from, first) == (place, at) { t.table.place_for(&cards, from) } else { Some(place).filter(|&p| p != from && t.table.fits(&cards, p)) };
        if let Some(to) = to {
            t.remember();
            t.table.shift(from, first, to);
            return settle(g);
        }
        if (from, first) == (place, at) {
            (t.picked, t.say) = (None, "There is no place for it right now.".to_string());
            return GameCommand::Redraw;
        }
    }
    let there = match place {
        Place::Column(c) => at < t.table.columns[c].0.len() && at >= t.table.columns[c].1,
        _ => !t.table.cards(place, at).is_empty(),
    };
    let was = t.picked;
    t.picked = there.then_some((place, at));
    t.shown = None;
    if was == t.picked { GameCommand::None } else { GameCommand::Redraw }
}

pub fn act(g: &mut GamesState, act: Act) -> GameCommand {
    match act {
        Act::Pile(place, at) => tap(g, place, at),
        Act::New => {
            g.solitaire = Solitaire::new(g.solitaire.draw, &mut g.rng_state);
            GameCommand::RedrawFull
        }
        Act::Mode => {
            g.solitaire = Solitaire::new(4 - g.solitaire.draw, &mut g.rng_state);
            GameCommand::RedrawFull
        }
        Act::Undo => {
            let t = &mut g.solitaire;
            let Some(table) = t.history.pop() else { return GameCommand::None };
            (t.table, t.won, t.picked, t.shown) = (table, false, None, None);
            GameCommand::Redraw
        }
        Act::Hint => {
            let t = &mut g.solitaire;
            match t.table.hint() {
                Some((from, at, to)) => (t.picked, t.shown, t.say) = (Some((from, at)), Some(to), "This one can go there.".to_string()),
                None if t.table.stock.is_empty() && t.table.waste.is_empty() => t.say = "Nothing moves any more. Take a few moves back or deal again.".to_string(),
                None => (t.picked, t.shown, t.say) = (None, Some(Place::Stock), "Turn over the next cards.".to_string()),
            }
            GameCommand::Redraw
        }
        Act::Auto => {
            // Everything lies open: the rest goes home by itself.
            g.solitaire.remember();
            while let Some((from, at, to @ Place::Home(_))) = g.solitaire.table.hint() {
                g.solitaire.table.shift(from, at, to);
            }
            settle(g)
        }
        _ => GameCommand::None,
    }
}

const RANKS: [&str; 13] = ["A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K"];
/// Red suits are hollow, so they differ without any colour.
const SUITS: [&str; 4] = ["♠", "♡", "♣", "♢"];

const CARD_W: i32 = 232;
const CARD_H: i32 = 326;

fn draw_card(canvas: &mut Canvas, fonts: &Fonts, x: i32, y: i32, card: Card, picked: bool) {
    let at = Rect::new(x, y, CARD_W, CARD_H);
    canvas.fill_rounded_rect(at, 18, WHITE, Some((if picked { 11 } else { 3 }, BLACK)));
    let (r, s) = (RANKS[rank(card) as usize], SUITS[suit(card)]);
    fonts.draw_text(canvas, x + 18, y + 8, r, 58.0, true, BLACK, None);
    fonts.draw_centered(canvas, x + CARD_W - 44, y + 38, s, 62.0, false, BLACK, None);
    fonts.draw_centered(canvas, x + CARD_W / 2, y + CARD_H / 2 + 42, s, 150.0, false, BLACK, None);
}

fn draw_back(canvas: &mut Canvas, x: i32, y: i32) {
    let at = Rect::new(x, y, CARD_W, CARD_H);
    canvas.fill_rounded_rect(at, 18, WHITE, Some((3, BLACK)));
    let inner = Rect::new(x + 14, y + 14, CARD_W - 28, CARD_H - 28);
    canvas.fill_rounded_rect(inner, 10, DARK_GRAY, None);
    let (cx, cy) = (inner.x + inner.w / 2, inner.y + inner.h / 2);
    for (k, ink) in [(96, WHITE), (88, DARK_GRAY), (62, WHITE), (54, DARK_GRAY), (28, WHITE)] {
        canvas.fill_poly(&[(cx, cy - k * 14 / 10), (cx + k, cy), (cx, cy + k * 14 / 10), (cx - k, cy)], ink);
    }
}

fn draw_gap(canvas: &mut Canvas, fonts: &Fonts, x: i32, y: i32, label: &str) {
    canvas.fill_rounded_rect(Rect::new(x, y, CARD_W, CARD_H), 18, LIGHT_BG, Some((3, MID_GRAY)));
    fonts.draw_centered(canvas, x + CARD_W / 2, y + CARD_H / 2, label, 110.0, false, MID_GRAY, None);
}

pub fn draw_solitaire(g: &mut GamesState, canvas: &mut Canvas, fonts: &Fonts, w: i32, h: i32) {
    let t = g.solitaire.clone();
    let home: u32 = t.table.home.iter().map(|&n| n as u32).sum();
    let sub = format!("Home {home} of 52  ·  Moves {}  ·  Won: {}", t.moves, g.stats.solitaire_won);
    let top = g.draw_header(canvas, fonts, w, "SOLITAIRE", &sub, Some(("Deal", GameAction::Play(Act::New))));
    let turn = if t.draw == 1 { "Turn over one" } else { "Turn over three" };
    let mut keys = vec![(turn, false, Act::Mode), ("Hint", false, Act::Hint), ("Take back", false, Act::Undo)];
    if t.table.all_open() && !t.won {
        keys.push(("Finish", true, Act::Auto));
    }
    g.draw_keys(canvas, fonts, w, top + 22, &keys);
    fonts.draw_centered(canvas, w / 2, top + 140, &t.say, 36.0, true, BLACK, Some(w - 120));
    let gap = 24;
    let left = (w - 7 * CARD_W - 6 * gap) / 2;
    let x = |i: usize| left + i as i32 * (CARD_W + gap);
    let y = top + 186;
    let mut hits: Vec<(Rect, Act)> = Vec::new();
    let whole = |x: i32, y: i32| Rect::new(x, y, CARD_W, CARD_H);
    let ring = |canvas: &mut Canvas, x: i32, y: i32| canvas.stroke_rect(Rect::new(x - 8, y - 8, CARD_W + 16, CARD_H + 16), 6, BLACK);

    if t.table.stock.is_empty() {
        draw_gap(canvas, fonts, x(0), y, if t.table.waste.is_empty() { "" } else { "↻" });
    } else {
        draw_back(canvas, x(0), y);
        fonts.draw_centered(canvas, x(0) + CARD_W / 2, y + CARD_H + 24, &t.table.stock.len().to_string(), 28.0, true, DARK_GRAY, None);
    }
    hits.push((whole(x(0), y), Act::Pile(Place::Stock, 0)));
    // The last cards of the waste lie fanned out; only the top one can be played.
    let shown = t.table.waste.len().min(t.draw);
    for (k, &card) in t.table.waste[t.table.waste.len() - shown..].iter().enumerate() {
        let last = k + 1 == shown;
        draw_card(canvas, fonts, x(1) + k as i32 * 62, y, card, last && t.picked.is_some_and(|p| p.0 == Place::Waste));
        if last {
            hits.push((whole(x(1) + k as i32 * 62, y), Act::Pile(Place::Waste, 0)));
        }
    }
    for s in 0..4 {
        match t.table.home[s] {
            0 => draw_gap(canvas, fonts, x(3 + s), y, SUITS[s]),
            n => draw_card(canvas, fonts, x(3 + s), y, s as u8 * 13 + n - 1, t.picked.is_some_and(|p| p.0 == Place::Home(s))),
        }
        hits.push((whole(x(3 + s), y), Act::Pile(Place::Home(s), 0)));
    }
    let cy = y + CARD_H + 60;
    for (c, (cards, down)) in t.table.columns.iter().enumerate() {
        if cards.is_empty() {
            draw_gap(canvas, fonts, x(c), cy, "");
            hits.push((Rect::new(x(c), cy, CARD_W, h - cy - 20), Act::Pile(Place::Column(c), 0)));
            continue;
        }
        let up = cards.len() - down;
        // Long columns move closer together.
        let room = h - 30 - cy - CARD_H - *down as i32 * 36;
        let step = if up > 1 { (room / (up as i32 - 1)).min(84) } else { 84 };
        let mut at = cy;
        for (i, &card) in cards.iter().enumerate() {
            if i < *down {
                draw_back(canvas, x(c), at);
                at += 36;
                continue;
            }
            draw_card(canvas, fonts, x(c), at, card, t.picked.is_some_and(|(p, first)| p == Place::Column(c) && i >= first));
            hits.push((whole(x(c), at), Act::Pile(Place::Column(c), i)));
            at += step;
        }
        if t.shown == Some(Place::Column(c)) {
            ring(canvas, x(c), at - step);
        }
        // Below the last card is still this column.
        let end = at - step + CARD_H;
        hits.push((Rect::new(x(c), end, CARD_W, (h - end - 10).max(1)), Act::Pile(Place::Column(c), cards.len() - 1)));
    }
    match t.shown {
        Some(Place::Home(s)) => ring(canvas, x(3 + s), y),
        Some(Place::Stock) => ring(canvas, x(0), y),
        _ => {}
    }
    for (rect, act) in hits {
        g.hits.push(GameHit { rect, action: GameAction::Play(act) });
    }
}
