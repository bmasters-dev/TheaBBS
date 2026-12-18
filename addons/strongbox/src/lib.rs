//! Strongbox: turn three dials to find the combination (D-120).
//!
//! The box has three dials, 0 to 39, and one combination for everybody.
//! After a try each dial says how close it is: cold, warm, hot, or right.
//! Every try costs credits, and they all go into the box, so it grows
//! until somebody opens it and takes everything inside; then a new box,
//! with a new combination, starts with the board's `start` credits.
//!
//! A member has `tries` tries in any 24 hours, and sees their own earlier
//! tries at this box, so the hints add up over the days.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};
use theabbs_addon::screen::{Look, Screen};
use theabbs_addon::{
    Addon, Input, Member, Session, Settings, Value, Visitor, clock, credits, export, log, notify, storage, ui,
};

const NUMBERS: i64 = 40;
const DIALS: usize = 3;
const DAY: i64 = 86_400;

/// The box everybody is trying.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Strongbox {
    number: i64,
    combination: [i64; DIALS],
    credits: i64,
}

/// A member's tries at one box, and when they made them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Tries {
    number: i64,
    tries: Vec<[i64; DIALS]>,
    /// The times of their tries at any box, for the 24-hour limit.
    times: Vec<i64>,
}

/// The last box opened.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Last {
    number: i64,
    opener: String,
    prize: i64,
}

struct Window {
    member: Option<Member>,
    dials: [i64; DIALS],
    said: String,
}

pub struct StrongboxGame {
    price: i64,
    tries: i64,
    start: i64,
    windows: BTreeMap<Session, Window>,
}

fn keep<T: Serialize>(key: &str, value: &T) {
    if let Err(e) = storage::set(key, value) {
        log::warn(&format!("strongbox could not keep {key}: {e}"));
    }
}

fn keep_member<T: Serialize>(member: i64, key: &str, value: &T) {
    if let Err(e) = storage::set_member(member, key, value) {
        log::warn(&format!("strongbox could not keep {key}: {e}"));
    }
}

fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A new combination, from the system's random source.
fn combination() -> [i64; DIALS] {
    let r = RandomState::new().hash_one(clock::now());
    [
        (r % NUMBERS as u64) as i64,
        ((r >> 16) % NUMBERS as u64) as i64,
        ((r >> 32) % NUMBERS as u64) as i64,
    ]
}

/// How far apart two numbers are on a dial, either way round.
fn apart(a: i64, b: i64) -> i64 {
    let d = (a - b).rem_euclid(NUMBERS);
    d.min(NUMBERS - d)
}

/// What a dial says about a guess.
fn hint(right: i64, guess: i64) -> (&'static str, &'static str) {
    match apart(right, guess) {
        0 => ("right", "#80ff80"),
        1..=3 => ("hot", "#ff7050"),
        4..=8 => ("warm", "#f0c060"),
        _ => ("cold", "#80b0ff"),
    }
}

impl StrongboxGame {
    fn current(&self) -> Strongbox {
        storage::get("box").unwrap_or_else(|| {
            let b = Strongbox {
                number: 1,
                combination: combination(),
                credits: self.start,
            };
            keep("box", &b);
            b
        })
    }

    fn tries_of(&self, member: i64, number: i64) -> Tries {
        let mut t: Tries = storage::get_member(member, "tries").unwrap_or_default();
        if t.number != number {
            t.number = number;
            t.tries.clear();
        }
        let now = clock::now();
        t.times.retain(|at| now - at < DAY);
        t
    }

    fn left(&self, t: &Tries) -> i64 {
        (self.tries - t.times.len() as i64).max(0)
    }

    fn turn(&mut self, session: Session, dial: usize, by: i64) {
        if let Some(w) = self.windows.get_mut(&session) {
            w.dials[dial] = (w.dials[dial] + by).rem_euclid(NUMBERS);
            w.said.clear();
        }
        self.show(session);
    }

    fn try_it(&mut self, session: Session) {
        let Some(Window {
            member: Some(m),
            dials,
            ..
        }) = self.windows.get(&session)
        else {
            return;
        };
        let (m, dials) = (m.clone(), *dials);
        let mut b = self.current();
        let mut t = self.tries_of(m.id, b.number);
        let said = if self.left(&t) == 0 {
            "No tries left for now: come back later.".to_string()
        } else if credits::balance(m.id) < self.price {
            format!(
                "A try costs {}, and you have {}.",
                plural(self.price, "credit", "credits"),
                credits::balance(m.id)
            )
        } else {
            match credits::give(m.id, -self.price, &format!("a try at box number {}", b.number)) {
                Err(e) => e,
                Ok(_) => {
                    b.credits += self.price;
                    t.tries.push(dials);
                    t.times.push(clock::now());
                    keep_member(m.id, "tries", &t);
                    if dials == b.combination {
                        self.open_box(&m, &b);
                        return;
                    }
                    keep("box", &b);
                    "Not this time. The dials say how close they are.".to_string()
                }
            }
        };
        if let Some(w) = self.windows.get_mut(&session) {
            w.said = said;
        }
        // The box grew for everyone watching it.
        self.show_all();
    }

    /// `m` opened box `b`: they take it all, and a new box begins.
    fn open_box(&mut self, m: &Member, b: &Strongbox) {
        let prize = plural(b.credits, "credit", "credits");
        if let Err(e) = credits::give(m.id, b.credits, &format!("opened box number {}", b.number)) {
            log::warn(&format!("strongbox could not pay {}: {e}", m.username));
            keep("box", b);
            return;
        }
        notify::everyone(&format!("{} opened the strongbox and took {prize}!", m.username));
        log::activity(&format!(
            "{} opened box number {} and took {prize}",
            m.username, b.number
        ));
        keep(
            "last",
            &Last {
                number: b.number,
                opener: m.username.clone(),
                prize: b.credits,
            },
        );
        keep(
            "box",
            &Strongbox {
                number: b.number + 1,
                combination: combination(),
                credits: self.start,
            },
        );
        for w in self.windows.values_mut() {
            w.said = if w.member.as_ref().is_some_and(|x| x.id == m.id) {
                format!("It's open! {prize} are yours. A new box is locked.")
            } else {
                format!("{} opened the last box. A new one is locked.", m.username)
            };
        }
        self.show_all();
    }

    fn screen(&self, session: Session) -> Screen {
        let mut s = Screen::new("Strongbox", 680, 540);
        s.background("#1c1f26");
        s.text_with(
            (30, 20, 620, 50),
            "Strongbox",
            &Look::new(38, "#e0b050").bold().shadow(),
        );
        let b = self.current();
        s.text(
            (30, 72, 620, 30),
            &format!(
                "Box number {} · three dials, 0 to 39 · open it and take what's inside",
                b.number
            ),
            17,
            "#a8b0c0",
        );
        s.round_rect((30, 110, 620, 80), 10, "#2a303c");
        s.text_with(
            (30, 118, 620, 26),
            "In the box",
            &Look::new(18, "#a8b0c0").center(),
        );
        s.text_with(
            (30, 140, 620, 46),
            &plural(b.credits, "credit", "credits"),
            &Look::new(36, "#e0b050").bold().center(),
        );
        let Some(w) = self.windows.get(&session) else {
            return s;
        };
        let Some(m) = &w.member else {
            s.text(
                (30, 220, 620, 60),
                "The box is for members: sign in to try it.",
                22,
                "white",
            );
            return s;
        };
        let t = self.tries_of(m.id, b.number);
        let left = self.left(&t);
        for (i, n) in w.dials.iter().enumerate() {
            let x = 40 + 210 * i as i32;
            s.round_rect((x, 210, 180, 90), 45, "#3a4250");
            s.text_with(
                (x, 222, 180, 64),
                &format!("{n:02}"),
                &Look::new(48, "white").bold().center().face("monospace"),
            );
            if left > 0 {
                s.button((x, 310, 40, 36), "-5", &format!("d{i}-5"));
                s.button((x + 46, 310, 40, 36), "-1", &format!("d{i}-1"));
                s.button((x + 94, 310, 40, 36), "+1", &format!("d{i}+1"));
                s.button((x + 140, 310, 40, 36), "+5", &format!("d{i}+5"));
            }
        }
        if left > 0 {
            s.button(
                (40, 360, 260, 44),
                &format!("Try it ({})", plural(self.price, "credit", "credits")),
                "try",
            );
        }
        s.text(
            (320, 368, 330, 30),
            &format!("{} left for now", plural(left, "try", "tries")),
            18,
            "#a8b0c0",
        );
        if !w.said.is_empty() {
            s.text((40, 412, 610, 28), &w.said, 18, "#e0b050");
        }
        // Their last tries at this box, newest first, with the hints.
        for (row, guess) in t.tries.iter().rev().take(3).enumerate() {
            let y = 446 + 28 * row as i32;
            for (i, g) in guess.iter().enumerate() {
                let (word, color) = hint(b.combination[i], *g);
                s.text(
                    (40 + 210 * i as i32, y, 180, 26),
                    &format!("{g:02} {word}"),
                    17,
                    color,
                );
            }
        }
        s
    }

    fn show(&self, session: Session) {
        if let Err(e) = ui::show(session, &self.screen(session)) {
            log::warn(&format!("strongbox could not draw: {e}"));
        }
    }

    fn show_all(&self) {
        for session in self.windows.keys() {
            self.show(*session);
        }
    }
}

impl Addon for StrongboxGame {
    fn init(settings: &Settings) -> Result<StrongboxGame, String> {
        Ok(StrongboxGame {
            price: settings.number("price", 5).max(1),
            tries: settings.number("tries", 5).max(1),
            start: settings.number("start", 100).max(0),
            windows: BTreeMap::new(),
        })
    }

    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        self.windows.insert(
            visitor.session,
            Window {
                member: visitor.member.clone(),
                dials: [0; DIALS],
                said: String::new(),
            },
        );
        self.show(visitor.session);
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        let Input::Click(name) = input else {
            return;
        };
        if name == "try" {
            return self.try_it(session);
        }
        // "d<dial><by>", as d0-5 or d2+1.
        let Some(rest) = name.strip_prefix('d') else {
            return;
        };
        let (dial, by) = rest.split_at(1);
        if let (Ok(dial), Ok(by)) = (dial.parse::<usize>(), by.parse::<i64>())
            && dial < DIALS
        {
            self.turn(session, dial, by);
        }
    }

    fn close(&mut self, session: Session) {
        self.windows.remove(&session);
    }

    fn value(&mut self, visitor: &Visitor, name: &str) -> Option<Value> {
        let b = self.current();
        let last = storage::get::<Last>("last");
        match name {
            "box" => Some(Value::Number(b.credits)),
            "tries_left" => Some(Value::Number(
                visitor.id().map_or(0, |m| self.left(&self.tries_of(m, b.number))),
            )),
            "last_opener" => Some(Value::Text(last.map(|l| l.opener).unwrap_or_default())),
            "last_prize" => Some(Value::Number(last.map_or(0, |l| l.prize))),
            _ => None,
        }
    }
}

export!(StrongboxGame);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    /// Turns the window's dials to `want` with the +1 and +5 buttons.
    fn set_dials(board: &mut Board<StrongboxGame>, v: &Visitor, now: [i64; DIALS], want: [i64; DIALS]) {
        for i in 0..DIALS {
            let mut steps = (want[i] - now[i]).rem_euclid(NUMBERS);
            while steps >= 5 {
                board.click(v, &format!("d{i}+5"));
                steps -= 5;
            }
            for _ in 0..steps {
                board.click(v, &format!("d{i}+1"));
            }
        }
    }

    #[test]
    fn hints_count_round_the_dial() {
        assert_eq!(apart(1, 39), 2);
        assert_eq!(hint(10, 10).0, "right");
        assert_eq!(hint(10, 12).0, "hot");
        assert_eq!(hint(0, 34).0, "warm");
        assert_eq!(hint(0, 20).0, "cold");
    }

    #[test]
    fn tries_feed_the_box_and_the_right_one_opens_it() {
        let mut board = Board::<StrongboxGame>::start(&[("start", "50")]).expect("starts");
        let ann = board.member("Ann");
        let bob = board.member("Bob");
        board.set_credits(&ann, 100);
        board.set_credits(&bob, 100);
        let a = board.visit(&ann);
        let b = board.visit(&bob);
        board.open(&a, "").expect("opens");
        board.open(&b, "").expect("opens");
        let right = board.addon().current().combination;
        let wrong = [(right[0] + 20) % NUMBERS, right[1], right[2]];
        set_dials(&mut board, &a, [0; DIALS], wrong);
        board.click(&a, "try");
        assert_eq!(board.credits(&ann), 95);
        assert_eq!(board.value(&a, "box"), Some(Value::Number(55)));
        assert_eq!(board.value(&a, "tries_left"), Some(Value::Number(4)));
        let shown = board.screen(&a).expect("drawn");
        assert!(shown.contains("cold") && shown.contains("right"), "{shown}");
        // Bob's window saw the box grow.
        assert!(board.screen(&b).expect("drawn").contains("55 credits"));

        set_dials(&mut board, &b, [0; DIALS], right);
        board.click(&b, "try");
        assert_eq!(board.credits(&bob), 95 + 60);
        assert!(board.screen(&b).expect("drawn").contains("are yours"));
        assert!(
            board
                .screen(&a)
                .expect("drawn")
                .contains("Bob opened the last box")
        );
        assert_eq!(board.value(&a, "last_opener"), Some(Value::Text("Bob".into())));
        assert_eq!(board.value(&a, "last_prize"), Some(Value::Number(60)));
        assert_eq!(board.value(&a, "box"), Some(Value::Number(50)));
        assert_eq!(board.notices().len(), 1);
        assert!(
            board
                .activity()
                .iter()
                .any(|l| l.contains("Bob opened box number 1"))
        );
        assert!(board.screen(&a).expect("drawn").contains("Box number 2"));
    }

    #[test]
    fn tries_run_out_and_come_back_a_day_later() {
        let mut board = Board::<StrongboxGame>::start(&[("tries", "2"), ("price", "1")]).expect("starts");
        let ann = board.member("Ann");
        board.set_credits(&ann, 100);
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        let right = board.addon().current().combination;
        let wrong = [(right[0] + 1) % NUMBERS, right[1], right[2]];
        set_dials(&mut board, &a, [0; DIALS], wrong);
        board.click(&a, "try");
        board.click(&a, "try");
        assert_eq!(board.value(&a, "tries_left"), Some(Value::Number(0)));
        assert!(!board.screen(&a).expect("drawn").contains("Try it"));
        let now = board.now();
        board.set_now(now + DAY);
        assert_eq!(board.value(&a, "tries_left"), Some(Value::Number(2)));
    }

    #[test]
    fn no_credits_no_try() {
        let mut board = Board::<StrongboxGame>::start(&[]).expect("starts");
        let ann = board.member("Ann");
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        board.click(&a, "try");
        assert!(board.screen(&a).expect("drawn").contains("you have 0"));
        assert_eq!(board.value(&a, "tries_left"), Some(Value::Number(5)));
    }

    #[test]
    fn guests_are_asked_to_sign_in() {
        let mut board = Board::<StrongboxGame>::start(&[]).expect("starts");
        let g = board.guest();
        board.open(&g, "").expect("opens");
        assert!(board.screen(&g).expect("drawn").contains("sign in"));
    }
}
