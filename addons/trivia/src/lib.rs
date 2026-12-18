//! A sample add-on: trivia for everyone on at once (M7 step 7.6).
//!
//! Everyone with the window open plays the same game: anyone starts it,
//! one question at a time goes to every player with a clock, and a right
//! answer scores 10 points and a point for every second left. After the
//! last question the winner of a game with two players or more gets the
//! prize in credits, and the board hears who won. Points and wins are
//! kept for each member: `{trivia.points}`, `{trivia.wins}`, and
//! `{trivia.playing}` for how many have it open.
//!
//! What it shows: one add-on instance serves every visitor, so the game is
//! plain shared state, drawn again for each player whenever it changes,
//! and moved on by `tick`, once a second while any window is open.

mod questions;

use std::cell::RefCell;
use std::collections::BTreeMap;

use questions::{ALL, Question};

thea_addon_sdk::wit_bindgen::generate!({
    inline: "
        package thea:trivia;
        world trivia {
            include theabbs:addon/base@1.1.0;
            import theabbs:addon/ui@1.1.0;
            import theabbs:addon/users-credits@1.1.0;
            import theabbs:addon/notify@1.1.0;
            export theabbs:addon/window@1.1.0;
            export theabbs:addon/values@1.1.0;
        }
    ",
    path: "../../crates/thea-addon/wit",
    world: "thea:trivia/trivia",
    runtime_path: "thea_addon_sdk::wit_bindgen::rt",
    generate_all,
});

use exports::theabbs::addon::{lifecycle, values, window};
use theabbs::addon::types::{Input, Member, Value, Visitor};
use theabbs::addon::{clock, log, notify, storage, ui, users_credits};

/// Seconds the right answer stays up, and the final scores.
const REVEAL: i64 = 5;
const OVER: i64 = 10;
const LETTERS: [&str; 4] = ["A", "B", "C", "D"];

struct Settings {
    questions: usize,
    seconds: i64,
    prize: i64,
}

struct Player {
    member: Option<Member>,
    name: String,
    /// Points this game.
    score: i64,
    /// The answer given to this question (as shown), and what it earned.
    answer: Option<(usize, i64)>,
}

enum Phase {
    /// Waiting for someone to start a game.
    Idle,
    /// A question is up until `deadline`.
    Asking { deadline: i64 },
    /// Its answer is shown until `until`.
    Reveal { until: i64, line: String },
    /// The game's result, until `until`.
    Over { until: i64, lines: Vec<String> },
}

struct Game {
    settings: Settings,
    players: BTreeMap<u64, Player>,
    phase: Phase,
    /// The questions of this game, and which is up.
    order: Vec<usize>,
    at: usize,
    /// The answers in the order shown: `shown[i]` is an index into the
    /// question's answers, where 0 is the right one.
    shown: [usize; 4],
    seed: u64,
}

thread_local! {
    static GAME: RefCell<Game> = const { RefCell::new(Game {
        settings: Settings { questions: 5, seconds: 20, prize: 10 },
        players: BTreeMap::new(),
        phase: Phase::Idle,
        order: Vec::new(),
        at: 0,
        shown: [0, 1, 2, 3],
        seed: 1,
    }) };
}

impl Game {
    /// A number below `n` (a small generator, seeded from the clock: the
    /// sandbox has no other randomness it needs).
    fn below(&mut self, n: usize) -> usize {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.seed >> 33) % n as u64) as usize
    }

    fn question(&self) -> &'static Question {
        &ALL[self.order[self.at]]
    }

    fn start(&mut self, now: i64) {
        self.seed ^= now as u64;
        let mut all: Vec<usize> = (0..ALL.len()).collect();
        for i in (1..all.len()).rev() {
            let j = self.below(i + 1);
            all.swap(i, j);
        }
        all.truncate(self.settings.questions);
        self.order = all;
        self.at = 0;
        for p in self.players.values_mut() {
            p.score = 0;
        }
        self.ask(now);
    }

    fn ask(&mut self, now: i64) {
        let mut shown = [0, 1, 2, 3];
        for i in (1..4).rev() {
            let j = self.below(i + 1);
            shown.swap(i, j);
        }
        self.shown = shown;
        for p in self.players.values_mut() {
            p.answer = None;
        }
        self.phase = Phase::Asking {
            deadline: now + self.settings.seconds,
        };
    }

    fn answer(&mut self, session: u64, choice: usize, now: i64) {
        let Phase::Asking { deadline } = self.phase else {
            return;
        };
        let right = self.shown[choice] == 0;
        let Some(p) = self.players.get_mut(&session) else {
            return;
        };
        if p.answer.is_some() {
            return;
        }
        let earned = if right { 10 + (deadline - now).max(0) } else { 0 };
        p.answer = Some((choice, earned));
        p.score += earned;
        if self.players.values().all(|p| p.answer.is_some()) {
            self.reveal(now);
        }
    }

    fn reveal(&mut self, now: i64) {
        let right: Vec<String> = self
            .players
            .values()
            .filter_map(|p| match p.answer {
                Some((_, earned)) if earned > 0 => Some(format!("{} (+{earned})", p.name)),
                _ => None,
            })
            .collect();
        let line = if right.is_empty() {
            "Nobody had it.".to_string()
        } else {
            format!("Right: {}.", right.join(", "))
        };
        self.phase = Phase::Reveal {
            until: now + REVEAL,
            line,
        };
    }

    /// The game is over: points and wins kept, the prize given, and the
    /// board told.
    fn finish(&mut self, now: i64) {
        let mut ranked: Vec<&Player> = self.players.values().collect();
        ranked.sort_by(|a, b| b.score.cmp(&a.score).then(a.name.cmp(&b.name)));
        let mut lines: Vec<String> = ranked
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}. {}: {} points", i + 1, p.name, p.score))
            .collect();
        let top = ranked.first().map_or(0, |p| p.score);
        let winners: Vec<&Player> = ranked
            .iter()
            .copied()
            .filter(|p| top > 0 && p.score == top)
            .collect();
        let contest = self.players.len() >= 2;
        for p in &ranked {
            if let Some(m) = &p.member {
                add(m.id, "points", p.score);
            }
        }
        if contest && !winners.is_empty() {
            let names: Vec<&str> = winners.iter().map(|p| p.name.as_str()).collect();
            let prize = self.settings.prize / winners.len() as i64;
            for w in &winners {
                if let Some(m) = &w.member {
                    add(m.id, "wins", 1);
                    if prize > 0
                        && let Err(e) = users_credits::give(m.id, prize, "won a game of trivia")
                    {
                        log::warn(&format!("the prize for {}: {e}", m.username));
                    }
                }
            }
            let said = format!("{} won a game of trivia with {top} points.", names.join(" and "));
            notify::everyone(&said);
            // Only members get credits: a guest has no account (S27).
            let paid: Vec<&str> = winners
                .iter()
                .filter(|p| p.member.is_some())
                .map(|p| p.name.as_str())
                .collect();
            if prize > 0 && !paid.is_empty() {
                lines.push(format!("{} credits to {}.", prize, paid.join(" and ")));
            }
            if prize > 0 && paid.len() < winners.len() {
                lines.push("Guests win no credits: they have no account.".into());
            }
        } else if !contest {
            lines.push("Play with someone else to win credits.".into());
        }
        self.phase = Phase::Over {
            until: now + OVER,
            lines,
        };
    }

    /// Moves the game on; whether anything changed.
    fn tick(&mut self, now: i64) -> bool {
        match &self.phase {
            Phase::Idle => false,
            Phase::Asking { deadline } => {
                if now >= *deadline {
                    self.reveal(now);
                }
                true
            }
            Phase::Reveal { until, .. } if now >= *until => {
                if self.at + 1 < self.order.len() {
                    self.at += 1;
                    self.ask(now);
                } else {
                    self.finish(now);
                }
                true
            }
            Phase::Over { until, .. } if now >= *until => {
                self.phase = Phase::Idle;
                true
            }
            _ => false,
        }
    }

    /// The screen for one player.
    fn screen(&self, session: u64, now: i64) -> String {
        let mut items: Vec<String> = Vec::new();
        items.push(text((30, 20, 740, 50), "Trivia", 40, "gold"));
        let names: Vec<&str> = self.players.values().map(|p| p.name.as_str()).collect();
        let me = self.players.get(&session);
        match &self.phase {
            Phase::Idle => {
                items.push(text(
                    (30, 90, 740, 36),
                    &format!("Playing: {}", names.join(", ")),
                    24,
                    "white",
                ));
                items.push(text(
                    (30, 140, 740, 70),
                    &format!(
                        "{} questions, {} seconds each. Ten points for a right answer, and a point for every second left.",
                        self.settings.questions, self.settings.seconds
                    ),
                    22,
                    "#c0d8ff",
                ));
                items.push(button((30, 240, 320, 60), "&Start a game", "start"));
                if let Some(Player { member: Some(m), .. }) = me {
                    items.push(text(
                        (30, 330, 740, 36),
                        &format!(
                            "Your points: {} · games won: {}",
                            get(m.id, "points"),
                            get(m.id, "wins")
                        ),
                        22,
                        "white",
                    ));
                }
            }
            Phase::Asking { deadline } => {
                let q = self.question();
                items.push(text(
                    (30, 80, 740, 32),
                    &format!(
                        "Question {} of {} · {} seconds left",
                        self.at + 1,
                        self.order.len(),
                        (deadline - now).max(0)
                    ),
                    22,
                    "#c0d8ff",
                ));
                items.push(text((30, 120, 740, 90), q.text, 28, "white"));
                match me.and_then(|p| p.answer) {
                    Some((choice, _)) => items.push(text(
                        (30, 240, 740, 40),
                        &format!("You answered {}. Waiting for the others…", LETTERS[choice]),
                        24,
                        "white",
                    )),
                    None => {
                        for (i, letter) in LETTERS.iter().enumerate() {
                            let caption = format!("&{letter}  {}", q.answers[self.shown[i]]);
                            let y = 220 + 66 * i as i32;
                            items.push(button((30, y, 740, 56), &caption, &format!("a{i}")));
                        }
                    }
                }
            }
            Phase::Reveal { line, .. } => {
                let q = self.question();
                let right = self.shown.iter().position(|&a| a == 0).unwrap_or(0);
                items.push(text((30, 80, 740, 90), q.text, 26, "white"));
                items.push(text(
                    (30, 190, 740, 40),
                    &format!("The answer: {} {}", LETTERS[right], q.answers[0]),
                    28,
                    "gold",
                ));
                items.push(text((30, 250, 740, 70), line, 24, "white"));
                items.push(text((30, 340, 740, 36), &self.scores(), 22, "#c0d8ff"));
            }
            Phase::Over { lines, .. } => {
                items.push(text((30, 80, 740, 40), "Game over", 30, "gold"));
                for (i, l) in lines.iter().take(8).enumerate() {
                    items.push(text((30, 140 + 40 * i as i32, 740, 36), l, 24, "white"));
                }
            }
        }
        format!(
            "Screen(format: 1, title: \"Trivia\", canvas: (800, 520), background: Solid(\"#102040\"), items: [{}])",
            items.join(", ")
        )
    }

    fn scores(&self) -> String {
        let all: Vec<String> = self
            .players
            .values()
            .map(|p| format!("{} {}", p.name, p.score))
            .collect();
        format!("Scores: {}", all.join(" · "))
    }

    fn draw_all(&self, now: i64) {
        for &session in self.players.keys() {
            show(session, &self.screen(session, now));
        }
    }
}

fn text(r: (i32, i32, i32, i32), t: &str, size: i32, color: &str) -> String {
    format!(
        "Text(rect: ({}, {}, {}, {}), text: {t:?}, font: Font(face: \"sans\", size: (0, {size}), style: []), color: {color:?}, wrap: true)",
        r.0, r.1, r.2, r.3
    )
}

fn button(r: (i32, i32, i32, i32), caption: &str, callback: &str) -> String {
    format!(
        "Button(rect: ({}, {}, {}, {}), style: Raised(caption: {caption:?}), actions: [Callback({callback:?})])",
        r.0, r.1, r.2, r.3
    )
}

fn show(session: u64, screen: &str) {
    if let Err(e) = ui::show(session, screen) {
        log::warn(&format!("trivia could not draw: {e}"));
    }
}

/// A member's kept number.
fn get(member: i64, key: &str) -> i64 {
    storage::get_member(member, key)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn add(member: i64, key: &str, by: i64) {
    if by != 0
        && let Err(e) = storage::set_member(member, key, &(get(member, key) + by).to_string())
    {
        log::warn(&format!("trivia could not keep {key}: {e}"));
    }
}

struct Trivia;

impl lifecycle::Guest for Trivia {
    fn init(settings: Vec<(String, String)>) -> Result<(), String> {
        let number = |key: &str, default: i64| {
            settings
                .iter()
                .find(|(k, _)| k == key)
                .and_then(|(_, v)| v.parse::<i64>().ok())
                .unwrap_or(default)
        };
        GAME.with(|g| {
            let mut g = g.borrow_mut();
            g.settings = Settings {
                questions: number("questions", 5).clamp(1, 20) as usize,
                seconds: number("seconds", 20).clamp(5, 60),
                prize: number("prize", 10).clamp(0, 1000),
            };
            g.seed = clock::now() as u64 | 1;
        });
        Ok(())
    }

    fn shutdown() {}
}

impl window::Guest for Trivia {
    fn open(visitor: Visitor, _args: String) -> Result<(), String> {
        let name = visitor
            .member
            .as_ref()
            .map_or_else(|| format!("Guest {}", visitor.session), |m| m.username.clone());
        GAME.with(|g| {
            let mut g = g.borrow_mut();
            let asking = matches!(g.phase, Phase::Asking { .. });
            g.players.insert(
                visitor.session,
                Player {
                    member: visitor.member,
                    name,
                    score: 0,
                    // A player who comes in during a question waits for the next.
                    answer: asking.then_some((0, 0)),
                },
            );
            g.draw_all(clock::now());
        });
        Ok(())
    }

    fn on_input(session: u64, input: Input) {
        let now = clock::now();
        let pressed = match input {
            Input::Callback(name) => name,
            Input::Key(_) => return,
        };
        GAME.with(|g| {
            let mut g = g.borrow_mut();
            match pressed.as_str() {
                "start" if matches!(g.phase, Phase::Idle) => g.start(now),
                a => match a.strip_prefix('a').and_then(|n| n.parse::<usize>().ok()) {
                    Some(i) if i < 4 => g.answer(session, i, now),
                    _ => return,
                },
            }
            g.draw_all(now);
        });
    }

    fn close(session: u64) {
        GAME.with(|g| {
            let mut g = g.borrow_mut();
            g.players.remove(&session);
            if g.players.is_empty() {
                // Everyone left: the game ends without a winner.
                g.phase = Phase::Idle;
            } else if matches!(g.phase, Phase::Asking { .. })
                && g.players.values().all(|p| p.answer.is_some())
            {
                let now = clock::now();
                g.reveal(now);
            }
            g.draw_all(clock::now());
        });
    }

    fn tick(now: i64) {
        GAME.with(|g| {
            let mut g = g.borrow_mut();
            if g.tick(now) {
                g.draw_all(now);
            }
        });
    }
}

impl values::Guest for Trivia {
    fn get(visitor: Visitor, name: String) -> Option<Value> {
        match name.as_str() {
            "playing" => Some(Value::Number(GAME.with(|g| g.borrow().players.len() as i64))),
            "points" | "wins" => Some(Value::Number(visitor.member.map_or(0, |m| get(m.id, &name)))),
            _ => None,
        }
    }

    fn call(_visitor: Visitor, name: String, _args: Vec<Value>) -> Result<Value, String> {
        Err(format!("no function {name}"))
    }
}

export!(Trivia);
