//! A sample add-on: Five Tricks, a card game for two to four (M12).
//!
//! Everyone with the window open sits at one table. Players deal
//! themselves in for a stake of credits (a setting; 0 plays for fun), and
//! anyone dealt in starts a game when two or more are. Each gets five
//! cards. In each of five tricks every player lays one card face down;
//! when all have (or the clock runs out, which lays their lowest), the
//! cards turn over and the highest rank takes the trick. Equal highest
//! ranks take nothing. Most tricks wins the pot, shared on a tie.
//!
//! What it shows: the board's own playing cards (`Card` items) made
//! clickable with hotspots, the add-on's own pictures (the felt, the
//! chip) and sounds (dealing, laying a card, winning), credits taken and
//! paid, and a notice to everyone when a game is won.

use std::collections::BTreeMap;
use theabbs_addon::screen::{Look, Screen};
use theabbs_addon::{
    Addon, Input, Member, Session, Settings, Value, Visitor, clock, credits, export, log, notify, storage, ui,
};

/// Players at most, and cards in a hand.
const SEATS: usize = 4;
const HAND: usize = 5;
/// Seconds the turned cards stay up, and the result.
const SHOW: i64 = 4;
const OVER: i64 = 10;

/// A card: rank 2 to 14 (ace high) and suit 0 to 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Card {
    rank: u8,
    suit: u8,
}

impl Card {
    /// As the board's `Card` item names it: "QH", "10S".
    fn code(self) -> String {
        let rank = match self.rank {
            11 => "J".to_string(),
            12 => "Q".to_string(),
            13 => "K".to_string(),
            14 => "A".to_string(),
            n => n.to_string(),
        };
        format!("{rank}{}", ["S", "H", "D", "C"][self.suit as usize])
    }
}

struct Seat {
    member: Option<Member>,
    name: String,
    /// Dealt in to the next or the current game, stake paid.
    playing: bool,
    hand: Vec<Card>,
    /// The card laid this trick.
    laid: Option<Card>,
    tricks: u32,
}

enum Phase {
    /// Waiting for players to deal themselves in and start.
    Waiting,
    /// A trick: cards are laid until `deadline`.
    Trick { deadline: i64 },
    /// The trick's cards turned over until `until`.
    Shown { until: i64, line: String },
    /// The game's result until `until`.
    Over { until: i64, lines: Vec<String> },
}

pub struct Tricks {
    stake: i64,
    seconds: i64,
    seats: BTreeMap<Session, Seat>,
    phase: Phase,
    pot: i64,
    trick: usize,
    seed: u64,
}

/// "1 trick", "3 tricks".
fn tricks(n: u32) -> String {
    if n == 1 {
        "1 trick".into()
    } else {
        format!("{n} tricks")
    }
}

fn show(session: Session, screen: &Screen) {
    if let Err(e) = ui::show(session, screen) {
        log::warn(&format!("tricks could not draw: {e}"));
    }
}

fn sound(session: Session, name: &str) {
    if let Err(e) = ui::play_sound(session, name) {
        log::warn(&format!("tricks could not play {name}: {e}"));
    }
}

impl Tricks {
    /// A number below `n`: a small generator, seeded from the clock.
    fn below(&mut self, n: usize) -> usize {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.seed >> 33) % n as u64) as usize
    }

    fn players(&self) -> usize {
        self.seats.values().filter(|s| s.playing).count()
    }

    /// Deals a seat in, taking its stake.
    fn join(&mut self, session: Session) {
        if !matches!(self.phase, Phase::Waiting) || self.players() >= SEATS {
            return;
        }
        let stake = self.stake;
        let Some(seat) = self.seats.get_mut(&session) else {
            return;
        };
        if seat.playing {
            return;
        }
        if stake > 0 {
            let Some(m) = &seat.member else {
                notify::visitor(
                    session,
                    "Guests play only when the stake is 0: sign in as a member to play.",
                );
                return;
            };
            if let Err(e) = credits::give(m.id, -stake, "the stake at Five Tricks") {
                notify::visitor(session, &format!("You cannot stake {stake} credits: {e}"));
                return;
            }
        }
        seat.playing = true;
        self.pot += stake;
    }

    /// Gives a seat its stake back (it left before the game began).
    fn refund(&mut self, seat: &Seat) {
        if seat.playing && self.stake > 0 && matches!(self.phase, Phase::Waiting) {
            if let Some(m) = &seat.member
                && let Err(e) = credits::give(m.id, self.stake, "the stake back from Five Tricks")
            {
                log::warn(&format!("the stake back to {}: {e}", m.username));
            }
            self.pot -= self.stake;
        }
    }

    fn start(&mut self, now: i64) {
        if !matches!(self.phase, Phase::Waiting) || self.players() < 2 {
            return;
        }
        self.seed ^= now as u64;
        let mut deck: Vec<Card> = (0..4)
            .flat_map(|suit| (2..=14).map(move |rank| Card { rank, suit }))
            .collect();
        for i in (1..deck.len()).rev() {
            let j = self.below(i + 1);
            deck.swap(i, j);
        }
        let sessions: Vec<Session> = self
            .seats
            .iter()
            .filter(|(_, s)| s.playing)
            .map(|(k, _)| *k)
            .collect();
        for session in sessions {
            let mut hand: Vec<Card> = deck.drain(..HAND).collect();
            hand.sort();
            if let Some(seat) = self.seats.get_mut(&session) {
                seat.hand = hand;
                seat.tricks = 0;
                seat.laid = None;
            }
            sound(session, "sound/deal.wav");
        }
        self.trick = 0;
        self.phase = Phase::Trick {
            deadline: now + self.seconds,
        };
    }

    fn lay(&mut self, session: Session, i: usize, now: i64) {
        if !matches!(self.phase, Phase::Trick { .. }) {
            return;
        }
        let Some(seat) = self.seats.get_mut(&session) else {
            return;
        };
        if !seat.playing || seat.laid.is_some() || i >= seat.hand.len() {
            return;
        }
        seat.laid = Some(seat.hand.remove(i));
        sound(session, "sound/play.wav");
        if self
            .seats
            .values()
            .filter(|s| s.playing)
            .all(|s| s.laid.is_some())
        {
            self.turn_over(now);
        }
    }

    /// Every card laid (the lowest for whoever ran out of time): the
    /// highest rank takes the trick, alone.
    fn turn_over(&mut self, now: i64) {
        for seat in self.seats.values_mut().filter(|s| s.playing && s.laid.is_none()) {
            if !seat.hand.is_empty() {
                seat.laid = Some(seat.hand.remove(0));
            }
        }
        let top = self
            .seats
            .values()
            .filter_map(|s| s.laid.map(|c| c.rank))
            .max()
            .unwrap_or(0);
        let takers: Vec<Session> = self
            .seats
            .iter()
            .filter(|(_, s)| s.laid.is_some_and(|c| c.rank == top))
            .map(|(k, _)| *k)
            .collect();
        let line = match takers.as_slice() {
            [one] => {
                let seat = self.seats.get_mut(one).expect("seat");
                seat.tricks += 1;
                format!("{} takes the trick.", seat.name)
            }
            _ => "A tie for highest: nobody takes it.".to_string(),
        };
        self.phase = Phase::Shown {
            until: now + SHOW,
            line,
        };
    }

    /// Five tricks played: the pot to the most tricks.
    fn finish(&mut self, now: i64) {
        let best = self
            .seats
            .values()
            .filter(|s| s.playing)
            .map(|s| s.tricks)
            .max()
            .unwrap_or(0);
        let winners: Vec<Session> = self
            .seats
            .iter()
            .filter(|(_, s)| s.playing && s.tricks == best && best > 0)
            .map(|(k, _)| *k)
            .collect();
        let mut lines: Vec<String> = self
            .seats
            .values()
            .filter(|s| s.playing)
            .map(|s| format!("{}: {}", s.name, tricks(s.tricks)))
            .collect();
        if winners.is_empty() {
            lines.push("Nobody took a trick: the pot waits for the next game.".into());
        } else {
            self.pay(&winners, &mut lines);
        }
        for seat in self.seats.values_mut() {
            seat.playing = false;
            seat.hand.clear();
            seat.laid = None;
        }
        self.phase = Phase::Over {
            until: now + OVER,
            lines,
        };
    }

    /// Shares the pot among `winners` (the rest of an uneven share to the
    /// first), and tells the board.
    fn pay(&mut self, winners: &[Session], lines: &mut Vec<String>) {
        let share = self.pot / winners.len() as i64;
        let mut rest = self.pot % winners.len() as i64;
        let mut names = Vec::new();
        for session in winners {
            let seat = &self.seats[session];
            names.push(seat.name.clone());
            let amount = share + std::mem::take(&mut rest);
            if let Some(m) = &seat.member {
                let wins: i64 = storage::get_member(m.id, "wins").unwrap_or(0);
                if let Err(e) = storage::set_member(m.id, "wins", &(wins + 1)) {
                    log::warn(&format!("tricks could not keep a win: {e}"));
                }
                if amount > 0
                    && let Err(e) = credits::give(m.id, amount, "won at Five Tricks")
                {
                    log::warn(&format!("the pot for {}: {e}", m.username));
                }
            }
            sound(*session, "sound/win.wav");
        }
        let who = names.join(" and ");
        if self.pot > 0 {
            lines.push(format!("{who} won the pot of {} credits.", self.pot));
            notify::everyone(&format!("{who} won {} credits at Five Tricks.", self.pot));
        } else {
            lines.push(format!("{who} won."));
        }
        self.pot = 0;
    }

    /// Moves the game on; whether anything changed.
    fn tick(&mut self, now: i64) -> bool {
        match &self.phase {
            Phase::Trick { deadline } if now >= *deadline => {
                self.turn_over(now);
                true
            }
            Phase::Trick { .. } => true,
            Phase::Shown { until, .. } if now >= *until => {
                for seat in self.seats.values_mut() {
                    seat.laid = None;
                }
                self.trick += 1;
                if self.trick < HAND {
                    self.phase = Phase::Trick {
                        deadline: now + self.seconds,
                    };
                } else {
                    self.finish(now);
                }
                true
            }
            Phase::Over { until, .. } if now >= *until => {
                self.phase = Phase::Waiting;
                true
            }
            _ => false,
        }
    }

    /// The table, as one seat sees it.
    fn screen(&self, session: Session, now: i64) -> Screen {
        let mut s = Screen::new("Five Tricks", 900, 600);
        s.background_picture("img/felt.png");
        s.text_with(
            (30, 16, 600, 50),
            "Five Tricks",
            &Look::new(40, "gold").face("serif").bold().shadow(),
        );
        s.image_contained((780, 12, 56, 56), "img/chip.png");
        s.text_with(
            (640, 70, 230, 30),
            &format!("Pot: {} credits", self.pot),
            &Look::new(22, "white").right(),
        );
        let me = self.seats.get(&session);
        match &self.phase {
            Phase::Waiting => {
                let playing: Vec<&str> = self
                    .seats
                    .values()
                    .filter(|s| s.playing)
                    .map(|s| s.name.as_str())
                    .collect();
                let watching: Vec<&str> = self
                    .seats
                    .values()
                    .filter(|s| !s.playing)
                    .map(|s| s.name.as_str())
                    .collect();
                let stake = if self.stake > 0 {
                    format!("The stake is {} credits; most tricks takes the pot.", self.stake)
                } else {
                    "Played for fun: no stake.".to_string()
                };
                s.text((30, 90, 600, 60), &stake, 22, "#e0f0e0");
                s.text(
                    (30, 160, 840, 40),
                    &format!(
                        "Dealt in: {}",
                        if playing.is_empty() {
                            "nobody yet".to_string()
                        } else {
                            playing.join(", ")
                        }
                    ),
                    24,
                    "white",
                );
                if !watching.is_empty() {
                    s.text(
                        (30, 205, 840, 40),
                        &format!("At the table: {}", watching.join(", ")),
                        22,
                        "#c0e0c0",
                    );
                }
                if me.is_some_and(|m| !m.playing) && playing.len() < SEATS {
                    s.button((30, 280, 300, 60), "&Deal me in", "join");
                }
                if me.is_some_and(|m| m.playing) && playing.len() >= 2 {
                    s.button((350, 280, 300, 60), "&Start the game", "start");
                } else if me.is_some_and(|m| m.playing) {
                    s.text((350, 290, 500, 40), "Waiting for another player…", 22, "white");
                }
                if let Some(Seat { member: Some(m), .. }) = me {
                    let wins: i64 = storage::get_member(m.id, "wins").unwrap_or(0);
                    s.text(
                        (30, 380, 600, 36),
                        &format!("Games you have won: {wins}"),
                        22,
                        "#c0e0c0",
                    );
                }
            }
            Phase::Trick { .. } | Phase::Shown { .. } => {
                let status = match &self.phase {
                    Phase::Trick { deadline } => format!(
                        "Trick {} of {HAND} · {} seconds to lay a card",
                        self.trick + 1,
                        (deadline - now).max(0)
                    ),
                    Phase::Shown { line, .. } => line.clone(),
                    _ => String::new(),
                };
                s.text((30, 90, 600, 40), &status, 24, "white");
                let shown = matches!(self.phase, Phase::Shown { .. });
                for (i, (k, seat)) in self.seats.iter().filter(|(_, s)| s.playing).enumerate() {
                    let x = 30 + 215 * i as i32;
                    s.text(
                        (x, 140, 200, 30),
                        &format!("{} · {}", seat.name, tricks(seat.tricks)),
                        20,
                        if *k == session { "gold" } else { "white" },
                    );
                    match seat.laid {
                        Some(c) if shown || *k == session => s.card((x + 40, 175, 100, 140), &c.code()),
                        Some(_) => s.card((x + 40, 175, 100, 140), "BACK1"),
                        None => s.round_rect((x + 40, 175, 100, 140), 8, "#0e4a26"),
                    };
                }
                if let Some(seat) = me.filter(|s| s.playing) {
                    let can_lay = matches!(self.phase, Phase::Trick { .. }) && seat.laid.is_none();
                    for (i, c) in seat.hand.iter().enumerate() {
                        let at = (30 + 120 * i as i32, 400, 100, 140);
                        s.card(at, &c.code());
                        if can_lay {
                            s.hotspot(at, &format!("c{i}"));
                        }
                    }
                    if can_lay {
                        s.text((30, 550, 800, 30), "Click a card to lay it.", 20, "#c0e0c0");
                    }
                } else {
                    s.text((30, 420, 800, 40), "You are watching this game.", 22, "#c0e0c0");
                }
            }
            Phase::Over { lines, .. } => {
                s.text((30, 90, 600, 40), "Game over", 30, "gold");
                for (i, l) in lines.iter().take(8).enumerate() {
                    s.text((30, 150 + 40 * i as i32, 840, 36), l, 24, "white");
                }
            }
        }
        s
    }

    fn draw_all(&self, now: i64) {
        for &session in self.seats.keys() {
            show(session, &self.screen(session, now));
        }
    }
}

impl Addon for Tricks {
    fn init(settings: &Settings) -> Result<Tricks, String> {
        Ok(Tricks {
            stake: settings.number("stake", 5).clamp(0, 1000),
            seconds: settings.number("seconds", 20).clamp(5, 60),
            seats: BTreeMap::new(),
            phase: Phase::Waiting,
            pot: 0,
            trick: 0,
            seed: clock::now() as u64 | 1,
        })
    }

    /// Stakes still waiting for a game go back.
    fn shutdown(&mut self) {
        let seats: Vec<Session> = self.seats.keys().copied().collect();
        for session in seats {
            if let Some(seat) = self.seats.remove(&session) {
                self.refund(&seat);
            }
        }
    }

    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        let name = visitor
            .member
            .as_ref()
            .map_or_else(|| format!("Guest {}", visitor.session), |m| m.username.clone());
        self.seats.insert(
            visitor.session,
            Seat {
                member: visitor.member.clone(),
                name,
                playing: false,
                hand: Vec::new(),
                laid: None,
                tricks: 0,
            },
        );
        self.draw_all(clock::now());
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        let now = clock::now();
        let Input::Click(name) = input else { return };
        match name.as_str() {
            "join" => self.join(session),
            "start" => self.start(now),
            c => match c.strip_prefix('c').and_then(|n| n.parse().ok()) {
                Some(i) => self.lay(session, i, now),
                None => return,
            },
        }
        self.draw_all(now);
    }

    fn close(&mut self, session: Session) {
        let now = clock::now();
        let Some(seat) = self.seats.remove(&session) else {
            return;
        };
        self.refund(&seat);
        // A game left with one player: theirs.
        if !matches!(self.phase, Phase::Waiting | Phase::Over { .. }) && seat.playing {
            let left: Vec<Session> = self
                .seats
                .iter()
                .filter(|(_, s)| s.playing)
                .map(|(k, _)| *k)
                .collect();
            if left.len() == 1 {
                let mut lines = vec![format!("{} left the game.", seat.name)];
                self.pay(&left, &mut lines);
                for s in self.seats.values_mut() {
                    s.playing = false;
                    s.hand.clear();
                    s.laid = None;
                }
                self.phase = Phase::Over {
                    until: now + OVER,
                    lines,
                };
            } else if matches!(self.phase, Phase::Trick { .. })
                && self
                    .seats
                    .values()
                    .filter(|s| s.playing)
                    .all(|s| s.laid.is_some())
            {
                self.turn_over(now);
            }
        }
        self.draw_all(now);
    }

    fn tick(&mut self, now: i64) {
        if self.tick(now) {
            self.draw_all(now);
        }
    }

    fn value(&mut self, visitor: &Visitor, name: &str) -> Option<Value> {
        match name {
            "playing" => Some(Value::Number(self.seats.len() as i64)),
            "wins" => Some(Value::Number(
                visitor
                    .id()
                    .map_or(0, |m| storage::get_member(m, "wins").unwrap_or(0)),
            )),
            _ => None,
        }
    }
}

export!(Tricks);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::{Board, Notice};

    #[test]
    fn two_play_five_tricks_for_the_pot() {
        let mut board = Board::<Tricks>::start(&[("stake", "5"), ("seconds", "10")]).expect("starts");
        let (ann, bob) = (board.member("Ann"), board.member("Bob"));
        board.set_credits(&ann, 10);
        board.set_credits(&bob, 10);
        let (a, b) = (board.visit(&ann), board.visit(&bob));
        board.open(&a, "").expect("opens");
        board.open(&b, "").expect("opens");
        board.click(&a, "join");
        board.click(&b, "join");
        assert_eq!(board.credits(&ann), 5);
        assert!(board.screen(&a).expect("drawn").contains("Pot: 10 credits"));
        board.click(&a, "start");
        assert_eq!(board.sounds(&a), ["sound/deal.wav"]);
        for _ in 0..HAND {
            // Ann lays her first card; Bob lets the clock lay his lowest.
            board.click(&a, "c0");
            board.wait(10 + SHOW as u32);
        }
        let screen = board.screen(&a).expect("drawn");
        assert!(screen.contains("Game over"), "{screen}");
        // The pot went to the winner, or back on a tie; no credit is lost.
        assert_eq!(board.credits(&ann) + board.credits(&bob), 20);
        let won = board
            .notices()
            .iter()
            .any(|n| matches!(n, Notice::Everyone(t) if t.contains("won 10 credits at Five Tricks")));
        assert!(won || screen.contains("won the pot of 10 credits") || screen.contains("Nobody took"));
        board.wait(OVER as u32);
        assert!(board.screen(&a).expect("drawn").contains("Deal me in"));
    }

    #[test]
    fn leaving_before_the_game_gives_the_stake_back() {
        let mut board = Board::<Tricks>::start(&[("stake", "5")]).expect("starts");
        let ann = board.member("Ann");
        board.set_credits(&ann, 7);
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        board.click(&a, "join");
        assert_eq!(board.credits(&ann), 2);
        board.close(&a);
        assert_eq!(board.credits(&ann), 7);
    }

    #[test]
    fn cards_name_themselves_as_the_board_does() {
        assert_eq!(Card { rank: 12, suit: 1 }.code(), "QH");
        assert_eq!(Card { rank: 10, suit: 0 }.code(), "10S");
        assert_eq!(Card { rank: 14, suit: 2 }.code(), "AD");
    }
}
