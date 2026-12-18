//! A sample add-on: Daily Code, one puzzle a day for every member (M12).
//!
//! Each day the lock has a new four-digit code, no digit twice. A member
//! has eight tries. After each, the lock says how many digits are in the
//! right place and how many are in the code but somewhere else. Solving
//! in fewer tries scores more (nine less the tries), and solving on days
//! in a row builds a streak.
//!
//! What it shows: a scheduled job (`new_day`, at midnight in the board's
//! time zone) that turns the day over, a window played with buttons or
//! the keyboard (`any_key`), the member's own notes and the board's, an
//! activity line, values for screens, and a picture and two sounds.
//!
//! A hobby board may be closed at midnight, so the job may not run: a day
//! also turns over when someone opens the lock a whole day after the last
//! turn.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use theabbs_addon::screen::{Look, Screen};
use theabbs_addon::{
    Addon, Input, Member, Session, Settings, Value, Visitor, clock, export, log, storage, ui,
};

const DIGITS: usize = 4;
const TRIES: usize = 8;
const DAY: i64 = 86_400;

/// The board's notes: which day it is, when it began, and the secret the
/// codes are made from.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Today {
    day: i64,
    since: i64,
    secret: u64,
}

/// A member's try at one day's code.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Attempt {
    day: i64,
    guesses: Vec<String>,
    solved: bool,
}

/// A member's record over all days.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stats {
    streak: i64,
    /// The last day solved, for the streak.
    last: i64,
    total: i64,
    solved: i64,
}

pub struct DailyCode {
    /// What each open window has typed so far.
    typing: BTreeMap<Session, (Option<Member>, String)>,
}

/// The day's code, made from the secret.
fn code(today: &Today) -> String {
    let mut seed = today.secret ^ (today.day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut digits: Vec<u8> = (0..10).collect();
    for i in (1..10).rev() {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        digits.swap(i, ((seed >> 33) % (i as u64 + 1)) as usize);
    }
    digits[..DIGITS].iter().map(|d| char::from(b'0' + d)).collect()
}

/// Right place, and right digit in the wrong place.
fn score(code: &str, guess: &str) -> (usize, usize) {
    let here = code.chars().zip(guess.chars()).filter(|(a, b)| a == b).count();
    let anywhere = guess.chars().filter(|c| code.contains(*c)).count();
    (here, anywhere - here)
}

fn today() -> Today {
    let now = clock::now();
    let mut t = storage::get::<Today>("today").unwrap_or_else(|| Today {
        day: 1,
        since: now,
        secret: (now as u64).wrapping_mul(0x2545_F491_4F6C_DD1D) | 1,
    });
    // The job did not run (the board was closed): whole days gone by.
    if now >= t.since + DAY {
        let days = (now - t.since) / DAY;
        t.day += days;
        t.since += days * DAY;
    }
    if storage::get::<Today>("today").is_none_or(|old| old.day != t.day) {
        keep("today", &t);
    }
    t
}

fn keep<T: Serialize>(key: &str, value: &T) {
    if let Err(e) = storage::set(key, value) {
        log::warn(&format!("daily code could not keep {key}: {e}"));
    }
}

fn keep_member<T: Serialize>(member: i64, key: &str, value: &T) {
    if let Err(e) = storage::set_member(member, key, value) {
        log::warn(&format!("daily code could not keep {key}: {e}"));
    }
}

/// The member's try at today's code (a fresh one on a new day).
fn attempt(member: i64, day: i64) -> Attempt {
    storage::get_member::<Attempt>(member, "today")
        .filter(|a| a.day == day)
        .unwrap_or(Attempt {
            day,
            ..Attempt::default()
        })
}

fn stats(member: i64) -> Stats {
    storage::get_member(member, "stats").unwrap_or_default()
}

/// The best score of the day on the board.
fn best(day: i64) -> i64 {
    storage::get(&format!("scores:{day}")).unwrap_or(0)
}

impl DailyCode {
    fn guess(&mut self, session: Session) {
        let Some((Some(m), typed)) = self.typing.get_mut(&session) else {
            return;
        };
        if typed.len() != DIGITS {
            return;
        }
        let guess = std::mem::take(typed);
        let t = today();
        let mut a = attempt(m.id, t.day);
        if a.solved || a.guesses.len() >= TRIES {
            return;
        }
        a.guesses.push(guess.clone());
        let secret = code(&t);
        if guess == secret {
            a.solved = true;
            let points = (TRIES + 1 - a.guesses.len()) as i64;
            let mut s = stats(m.id);
            s.streak = if s.last == t.day - 1 { s.streak + 1 } else { 1 };
            s.last = t.day;
            s.total += points;
            s.solved += 1;
            keep_member(m.id, "stats", &s);
            if points > best(t.day) {
                keep(&format!("scores:{}", t.day), &points);
            }
            log::activity(&format!(
                "{} opened the daily lock in {} tries",
                m.username,
                a.guesses.len()
            ));
            sound(session, "sound/solve.wav");
        } else {
            sound(session, "sound/miss.wav");
        }
        keep_member(m.id, "today", &a);
    }

    fn screen(&self, session: Session) -> Screen {
        let mut s = Screen::new("Daily Code", 720, 560);
        s.background("#1d2330");
        s.image_contained((600, 20, 96, 112), "img/lock.png");
        s.text_with(
            (30, 20, 560, 50),
            "Daily Code",
            &Look::new(38, "#f0c040").bold().shadow(),
        );
        let t = today();
        let Some((member, typed)) = self.typing.get(&session) else {
            return s;
        };
        let Some(m) = member else {
            s.text(
                (30, 90, 560, 80),
                "The lock is for members: sign in to try today's code.",
                22,
                "white",
            );
            return s;
        };
        let a = attempt(m.id, t.day);
        let st = stats(m.id);
        s.text(
            (30, 75, 560, 30),
            &format!("Day {} · Four digits, none twice · {} tries", t.day, TRIES),
            20,
            "#a0b0c8",
        );
        let secret = code(&t);
        for (i, g) in a.guesses.iter().enumerate() {
            let (here, elsewhere) = score(&secret, g);
            let y = 120 + 34 * i as i32;
            s.text_with((30, y, 120, 32), g, &Look::new(26, "white").face("monospace"));
            s.text(
                (160, y + 3, 400, 30),
                &format!("{here} in place · {elsewhere} elsewhere"),
                20,
                if here == DIGITS { "#80ff80" } else { "#c8d0e0" },
            );
        }
        let done = a.solved || a.guesses.len() >= TRIES;
        if a.solved {
            s.text(
                (30, 400, 660, 40),
                &format!(
                    "Open! {} points. Come back tomorrow for a new code.",
                    TRIES + 1 - a.guesses.len()
                ),
                24,
                "#80ff80",
            );
        } else if done {
            s.text(
                (30, 400, 660, 40),
                &format!("Locked out. The code was {secret}. Tomorrow brings a new one."),
                24,
                "#ff9080",
            );
        } else {
            let shown: String = (0..DIGITS)
                .map(|i| typed.chars().nth(i).unwrap_or('_'))
                .flat_map(|c| [c, ' '])
                .collect();
            s.text_with(
                (440, 150, 240, 50),
                shown.trim_end(),
                &Look::new(40, "white").face("monospace"),
            );
            for d in 0..10u8 {
                let c = char::from(b'0' + d);
                let x = 440 + 60 * (d as i32 % 4);
                let y = 220 + 56 * (d as i32 / 4);
                if typed.contains(c) {
                    s.round_rect((x, y, 52, 48), 6, "#30384a");
                } else {
                    s.button((x, y, 52, 48), &c.to_string(), &format!("d{c}"));
                }
            }
            s.button((560, 332, 112, 48), "Back", "back");
            if typed.len() == DIGITS {
                s.button((440, 392, 232, 48), "Try it", "enter");
            }
            s.any_key();
        }
        s.text(
            (30, 470, 660, 30),
            &format!(
                "Streak {} · {} solved · {} points in all · today's best {}",
                st.streak,
                st.solved,
                st.total,
                best(t.day)
            ),
            18,
            "#a0b0c8",
        );
        s
    }

    fn draw(&self, session: Session) {
        if let Err(e) = ui::show(session, &self.screen(session)) {
            log::warn(&format!("daily code could not draw: {e}"));
        }
    }
}

fn sound(session: Session, name: &str) {
    if let Err(e) = ui::play_sound(session, name) {
        log::warn(&format!("daily code could not play {name}: {e}"));
    }
}

impl Addon for DailyCode {
    fn init(_settings: &Settings) -> Result<DailyCode, String> {
        Ok(DailyCode {
            typing: BTreeMap::new(),
        })
    }

    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        self.typing
            .insert(visitor.session, (visitor.member.clone(), String::new()));
        self.draw(visitor.session);
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        let key = match input {
            Input::Click(name) => match name.as_str() {
                "back" => "Backspace".to_string(),
                "enter" => "Enter".to_string(),
                n => n.strip_prefix('d').unwrap_or("").to_string(),
            },
            Input::Key(key) => key,
        };
        match key.as_str() {
            "Enter" => self.guess(session),
            "Backspace" | "Delete" => {
                if let Some((_, typed)) = self.typing.get_mut(&session) {
                    typed.pop();
                }
            }
            k => {
                let Some((_, typed)) = self.typing.get_mut(&session) else {
                    return;
                };
                match k.chars().next() {
                    Some(c)
                        if k.len() == 1
                            && c.is_ascii_digit()
                            && !typed.contains(c)
                            && typed.len() < DIGITS =>
                    {
                        typed.push(c)
                    }
                    _ => return,
                }
            }
        }
        self.draw(session);
    }

    fn close(&mut self, session: Session) {
        self.typing.remove(&session);
    }

    fn value(&mut self, visitor: &Visitor, name: &str) -> Option<Value> {
        let t = today();
        let m = visitor.id();
        match name {
            "solved" => Some(Value::YesNo(m.is_some_and(|m| attempt(m, t.day).solved))),
            "streak" => Some(Value::Number(m.map_or(0, |m| stats(m).streak))),
            "score" => Some(Value::Number(m.map_or(0, |m| stats(m).total))),
            "today_best" => Some(Value::Number(best(t.day))),
            _ => None,
        }
    }

    /// `new_day`: midnight in the board's time zone; the next code.
    fn job(&mut self, job: &str) -> Result<String, String> {
        if job != "new_day" {
            return Err(format!("no job named {job}"));
        }
        let mut t = today();
        // A run soon after a turn the lock already made is the same day.
        if clock::now() - t.since > DAY / 2 {
            t.day += 1;
            t.since = clock::now();
            keep("today", &t);
        }
        // Scores older than a month are forgotten.
        for key in storage::keys("scores:") {
            if key[7..].parse::<i64>().is_ok_and(|d| d < t.day - 30) {
                storage::delete(&key);
            }
        }
        log::activity(&format!("A new daily code is set: day {}", t.day));
        Ok(format!("day {}", t.day))
    }
}

export!(DailyCode);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    fn type_in(board: &mut Board<DailyCode>, v: &Visitor, guess: &str) {
        for c in guess.chars() {
            board.key(v, &c.to_string());
        }
        board.key(v, "Enter");
    }

    #[test]
    fn codes_have_four_different_digits() {
        for day in 1..200 {
            let c = code(&Today {
                day,
                since: 0,
                secret: 77,
            });
            let mut d: Vec<char> = c.chars().collect();
            d.sort();
            d.dedup();
            assert_eq!(d.len(), DIGITS, "{c}");
        }
        assert_eq!(score("1234", "1243"), (2, 2));
        assert_eq!(score("1234", "5678"), (0, 0));
    }

    #[test]
    fn a_member_solves_the_code_and_the_day_turns_over() {
        let mut board = Board::<DailyCode>::start(&[]).expect("starts");
        let ann = board.member("Ann");
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        type_in(&mut board, &a, "5555");
        // Repeated digits are not taken: nothing to try yet.
        assert!(board.screen(&a).expect("drawn").contains("5 _ _ _"));
        board.key(&a, "Backspace");
        let secret = code(&today());
        let wrong: String = secret.chars().rev().collect();
        type_in(&mut board, &a, &wrong);
        assert_eq!(board.sounds(&a), ["sound/miss.wav"]);
        type_in(&mut board, &a, &secret);
        assert!(board.screen(&a).expect("drawn").contains("Open! 7 points"));
        assert_eq!(board.value(&a, "solved"), Some(Value::YesNo(true)));
        assert_eq!(board.value(&a, "streak"), Some(Value::Number(1)));
        assert_eq!(board.value(&a, "today_best"), Some(Value::Number(7)));
        assert!(
            board
                .activity()
                .iter()
                .any(|l| l.contains("Ann opened the daily lock in 2 tries"))
        );

        // Midnight: a new code, and solving it again keeps the streak.
        let now = board.now();
        board.set_now(now + DAY);
        assert_eq!(board.job("new_day"), Ok("day 2".to_string()));
        assert_eq!(board.value(&a, "solved"), Some(Value::YesNo(false)));
        let secret = code(&today());
        type_in(&mut board, &a, &secret);
        assert_eq!(board.value(&a, "streak"), Some(Value::Number(2)));
        assert_eq!(board.value(&a, "score"), Some(Value::Number(15)));
    }

    #[test]
    fn a_closed_board_still_turns_the_day() {
        let mut board = Board::<DailyCode>::start(&[]).expect("starts");
        let ann = board.member("Ann");
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        let now = board.now();
        board.set_now(now + 3 * DAY + 60);
        board.open(&a, "").expect("opens");
        assert!(board.screen(&a).expect("drawn").contains("Day 4"));
        // The midnight job just after a catch-up does not skip a day.
        assert_eq!(board.job("new_day"), Ok("day 4".to_string()));
    }

    #[test]
    fn guests_are_asked_to_sign_in() {
        let mut board = Board::<DailyCode>::start(&[]).expect("starts");
        let g = board.guest();
        board.open(&g, "").expect("opens");
        assert!(board.screen(&g).expect("drawn").contains("sign in"));
    }
}
