//! In Between: stake credits that the third card falls between the first
//! two (D-120).
//!
//! Two cards are dealt face up, aces high. With no room between them (the
//! same rank, or next to each other) they are dealt again for nothing.
//! The member stakes credits or passes. The third card strictly between
//! the two wins; outside them it loses the stake; the same rank as either
//! of them loses double. A narrow gap pays more than a wide one, always a
//! little less than the odds, so the game can't be used to make credits.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};
use theabbs_addon::screen::{Look, Screen};
use theabbs_addon::{
    Addon, Input, Member, Session, Settings, Value, Visitor, clock, credits, export, log, storage, ui,
};

/// A card: rank 2 to 14 (ace), and suit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Card {
    rank: u8,
    suit: u8,
}

impl Card {
    /// The terminal's name for it: "10S", "QH", "AD".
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

    fn name(self) -> &'static str {
        [
            "", "", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "jack", "queen",
            "king", "ace",
        ][self.rank as usize]
    }
}

/// The ranks strictly between two cards.
fn room(a: Card, b: Card) -> i64 {
    (i64::from(a.rank) - i64::from(b.rank)).abs() - 1
}

/// What a win pays on `stake`, with `room` ranks between: nine tenths of
/// the fair odds, rounded down, and at least one credit.
fn pays(stake: i64, room: i64) -> i64 {
    (stake * (14 - room) * 9 / (10 * room)).max(1)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stats {
    hands: i64,
    net: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Best {
    credits: i64,
    by: String,
}

struct Hand {
    member: Option<Member>,
    pair: (Card, Card),
    third: Option<Card>,
    said: String,
    good: bool,
}

pub struct InBetween {
    stakes: Vec<i64>,
    hands: BTreeMap<Session, Hand>,
    dealt: u64,
}

fn keep<T: Serialize>(key: &str, value: &T) {
    if let Err(e) = storage::set(key, value) {
        log::warn(&format!("in between could not keep {key}: {e}"));
    }
}

fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl InBetween {
    /// `n` different cards, from the system's random source.
    fn draw(&mut self, n: usize) -> Vec<Card> {
        let mut deck: Vec<Card> = (0..52)
            .map(|i| Card {
                rank: 2 + (i % 13) as u8,
                suit: (i / 13) as u8,
            })
            .collect();
        let mut out = Vec::new();
        for _ in 0..n {
            self.dealt += 1;
            let r = RandomState::new().hash_one((clock::now(), self.dealt));
            out.push(deck.swap_remove((r % deck.len() as u64) as usize));
        }
        out
    }

    /// Two cards with room between them.
    fn pair(&mut self) -> (Card, Card) {
        loop {
            let c = self.draw(2);
            let (a, b) = if c[0].rank <= c[1].rank {
                (c[0], c[1])
            } else {
                (c[1], c[0])
            };
            if room(a, b) > 0 {
                return (a, b);
            }
        }
    }

    fn new_hand(&mut self, session: Session) {
        let pair = self.pair();
        if let Some(h) = self.hands.get_mut(&session) {
            h.pair = pair;
            h.third = None;
            h.said.clear();
        }
        sound(session, "sound/deal.wav");
    }

    fn stake(&mut self, session: Session, stake: i64) {
        let Some(Hand {
            member: Some(m),
            pair,
            third: None,
            ..
        }) = self.hands.get(&session)
        else {
            return;
        };
        let (m, (lo, hi)) = (m.clone(), *pair);
        // A post costs double, so the stake needs twice its credits.
        if credits::balance(m.id) < 2 * stake {
            if let Some(h) = self.hands.get_mut(&session) {
                h.said = format!(
                    "A stake of {stake} needs {} in case of a post; you have {}.",
                    plural(2 * stake, "credit", "credits"),
                    credits::balance(m.id)
                );
                h.good = false;
            }
            return;
        }
        // The third card can't be one of the two on the table.
        let third = loop {
            let c = self.draw(1)[0];
            if c != lo && c != hi {
                break c;
            }
        };
        let gap = room(lo, hi);
        let (change, said, good) = if third.rank > lo.rank && third.rank < hi.rank {
            let won = pays(stake, gap);
            (
                won,
                format!("In between! You win {}.", plural(won, "credit", "credits")),
                true,
            )
        } else if third.rank == lo.rank || third.rank == hi.rank {
            (
                -2 * stake,
                format!(
                    "A post: the {} matches. You lose double, {}.",
                    third.name(),
                    plural(2 * stake, "credit", "credits")
                ),
                false,
            )
        } else {
            (
                -stake,
                format!("Outside. You lose {}.", plural(stake, "credit", "credits")),
                false,
            )
        };
        let reason = if change > 0 { "a win" } else { "a lost stake" };
        if let Err(e) = credits::give(m.id, change, reason) {
            if let Some(h) = self.hands.get_mut(&session) {
                h.said = e;
            }
            return;
        }
        let mut st: Stats = storage::get_member(m.id, "stats").unwrap_or_default();
        st.hands += 1;
        st.net += change;
        if let Err(e) = storage::set_member(m.id, "stats", &st) {
            log::warn(&format!("in between could not keep stats: {e}"));
        }
        if change > storage::get::<Best>("best").map_or(0, |b| b.credits) {
            keep(
                "best",
                &Best {
                    credits: change,
                    by: m.username.clone(),
                },
            );
            log::activity(&format!(
                "{} won {} at In Between, the biggest win yet",
                m.username,
                plural(change, "credit", "credits")
            ));
        }
        if let Some(h) = self.hands.get_mut(&session) {
            h.third = Some(third);
            h.said = said;
            h.good = good;
        }
        if good {
            sound(session, "sound/win.wav");
        } else {
            sound(session, "sound/deal.wav");
        }
    }

    fn screen(&self, session: Session) -> Screen {
        let mut s = Screen::new("In Between", 720, 520);
        s.background_picture("img/felt.png");
        s.text_with(
            (30, 16, 660, 50),
            "In Between",
            &Look::new(36, "#f8e8b0").bold().shadow(),
        );
        let Some(h) = self.hands.get(&session) else {
            return s;
        };
        let (lo, hi) = h.pair;
        s.card((150, 80, 120, 168), &lo.code());
        s.card((450, 80, 120, 168), &hi.code());
        match h.third {
            Some(c) => s.card((300, 100, 120, 168), &c.code()),
            None => s.card((300, 100, 120, 168), "BACK1"),
        };
        let Some(m) = &h.member else {
            s.text(
                (30, 300, 660, 60),
                "Stakes are for members: sign in to play.",
                22,
                "white",
            );
            return s;
        };
        let gap = room(lo, hi);
        if !h.said.is_empty() {
            s.text_with(
                (30, 290, 660, 32),
                &h.said,
                &Look::new(22, if h.good { "#a0ff90" } else { "#ffd0a0" }).center(),
            );
        }
        if h.third.is_none() {
            s.text_with(
                (30, 326, 660, 28),
                &format!(
                    "{} between the {} and the {}. Pick a stake, or pass for new cards.",
                    plural(gap, "rank", "ranks"),
                    lo.name(),
                    hi.name()
                ),
                &Look::new(18, "white").center(),
            );
            for (i, stake) in self.stakes.iter().enumerate() {
                let x = 40 + 170 * i as i32;
                s.button(
                    (x, 370, 160, 48),
                    &format!("Stake {stake}"),
                    &format!("stake{stake}"),
                );
                s.text_with(
                    (x, 422, 160, 26),
                    &format!("wins {}", pays(*stake, gap)),
                    &Look::new(16, "#f8e8b0").center(),
                );
            }
            s.button((560, 370, 120, 48), "Pass", "pass");
        } else {
            s.button((260, 370, 200, 56), "Deal again", "deal");
        }
        let st: Stats = storage::get_member(m.id, "stats").unwrap_or_default();
        s.text(
            (30, 460, 660, 28),
            &format!(
                "You have {} · {} played · {} {} in all",
                plural(credits::balance(m.id), "credit", "credits"),
                plural(st.hands, "hand", "hands"),
                if st.net < 0 { "down" } else { "up" },
                st.net.abs()
            ),
            16,
            "#e0e8d0",
        );
        s
    }

    fn show(&self, session: Session) {
        if let Err(e) = ui::show(session, &self.screen(session)) {
            log::warn(&format!("in between could not draw: {e}"));
        }
    }
}

fn sound(session: Session, name: &str) {
    if let Err(e) = ui::play_sound(session, name) {
        log::warn(&format!("in between could not play {name}: {e}"));
    }
}

impl Addon for InBetween {
    fn init(settings: &Settings) -> Result<InBetween, String> {
        let mut stakes: Vec<i64> = settings
            .text("stakes", "5 10 25")
            .split([' ', ','])
            .filter_map(|n| n.trim().parse().ok())
            .filter(|n| (1..=100_000).contains(n))
            .collect();
        stakes.sort_unstable();
        stakes.dedup();
        stakes.truncate(3);
        if stakes.is_empty() {
            stakes = vec![5, 10, 25];
        }
        Ok(InBetween {
            stakes,
            hands: BTreeMap::new(),
            dealt: 0,
        })
    }

    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        let pair = self.pair();
        self.hands.insert(
            visitor.session,
            Hand {
                member: visitor.member.clone(),
                pair,
                third: None,
                said: String::new(),
                good: true,
            },
        );
        self.show(visitor.session);
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        let Input::Click(name) = input else {
            return;
        };
        match name.as_str() {
            "pass" | "deal" => self.new_hand(session),
            n => match n.strip_prefix("stake").and_then(|s| s.parse::<i64>().ok()) {
                Some(stake) if self.stakes.contains(&stake) => self.stake(session, stake),
                _ => return,
            },
        }
        self.show(session);
    }

    fn close(&mut self, session: Session) {
        self.hands.remove(&session);
    }

    fn value(&mut self, visitor: &Visitor, name: &str) -> Option<Value> {
        let st: Stats = visitor
            .id()
            .and_then(|m| storage::get_member(m, "stats"))
            .unwrap_or_default();
        let best: Best = storage::get("best").unwrap_or_default();
        match name {
            "hands" => Some(Value::Number(st.hands)),
            "net" => Some(Value::Number(st.net)),
            "best" => Some(Value::Number(best.credits)),
            "best_by" => Some(Value::Text(best.by)),
            _ => None,
        }
    }
}

export!(InBetween);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    fn card(rank: u8) -> Card {
        Card { rank, suit: 0 }
    }

    #[test]
    fn narrow_gaps_pay_more_and_never_above_the_odds() {
        assert_eq!(room(card(5), card(7)), 1);
        assert_eq!(room(card(2), card(14)), 11);
        assert_eq!(pays(10, 1), 117);
        assert_eq!(pays(10, 11), 2);
        assert_eq!(pays(1, 11), 1, "at least one credit");
        // With 50 cards unseen: 4 per rank between win, 6 posts lose double.
        for gap in 1..=11 {
            let stake = 100;
            let win = 4 * gap * pays(stake, gap);
            let lose = 6 * 2 * stake + (50 - 6 - 4 * gap) * stake;
            assert!(win < lose, "gap {gap}: {win} against {lose}");
        }
        assert_eq!(card(10).code(), "10S");
        assert_eq!(Card { rank: 14, suit: 1 }.code(), "AH");
    }

    #[test]
    fn a_stake_settles_and_a_new_hand_follows() {
        let mut board = Board::<InBetween>::start(&[]).expect("starts");
        let ann = board.member("Ann");
        board.set_credits(&ann, 1000);
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        let shown = board.screen(&a).expect("drawn");
        assert!(shown.contains("BACK1") && shown.contains("Stake 5"), "{shown}");
        board.click(&a, "stake10");
        let after = board.credits(&ann);
        assert_ne!(after, 1000, "the stake settled");
        let shown = board.screen(&a).expect("drawn");
        assert!(
            !shown.contains("BACK1") && shown.contains("Deal again"),
            "{shown}"
        );
        assert_eq!(board.value(&a, "hands"), Some(Value::Number(1)));
        assert_eq!(board.value(&a, "net"), Some(Value::Number(after - 1000)));
        board.click(&a, "deal");
        assert!(board.screen(&a).expect("drawn").contains("BACK1"));
        assert_eq!(board.sounds(&a).len(), 2, "the result, then the deal");
    }

    #[test]
    fn many_hands_win_and_lose_and_keep_the_best() {
        let mut board = Board::<InBetween>::start(&[("stakes", "1")]).expect("starts");
        let ann = board.member("Ann");
        board.set_credits(&ann, 100_000);
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        let (mut won, mut lost) = (0, 0);
        for _ in 0..300 {
            let before = board.credits(&ann);
            board.click(&a, "stake1");
            if board.credits(&ann) > before {
                won += 1;
            } else {
                lost += 1;
            }
            board.click(&a, "deal");
        }
        assert!(won > 20 && lost > 20, "{won} won, {lost} lost");
        assert_eq!(board.value(&a, "best_by"), Some(Value::Text("Ann".into())));
        assert!(matches!(board.value(&a, "best"), Some(Value::Number(n)) if n >= 1));
    }

    #[test]
    fn a_stake_needs_room_for_a_post() {
        let mut board = Board::<InBetween>::start(&[]).expect("starts");
        let ann = board.member("Ann");
        board.set_credits(&ann, 15);
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        board.click(&a, "stake10");
        assert_eq!(board.credits(&ann), 15);
        assert!(board.screen(&a).expect("drawn").contains("in case of a post"));
        board.click(&a, "pass");
        board.click(&a, "stake5");
        assert_ne!(board.credits(&ann), 15);
    }

    #[test]
    fn guests_watch_but_do_not_stake() {
        let mut board = Board::<InBetween>::start(&[]).expect("starts");
        let g = board.guest();
        board.open(&g, "").expect("opens");
        let shown = board.screen(&g).expect("drawn");
        assert!(shown.contains("sign in") && !shown.contains("Stake 5"), "{shown}");
    }
}
