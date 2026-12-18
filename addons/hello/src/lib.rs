//! The smallest add-on: says hello in a window, and counts the clicks.
//! Screens can show the count (`{hello.clicks}`), shout
//! (`hello.shout("hi")`), have an Again button made for them
//! (`Generated(plugin: "hello")`) and send it a form with a `name` field.
//! One instance serves every visitor, so a click shows in every open
//! window: "Clicked 3 times, last by Bob."
//! It also hears what members do (`{hello.seen}` is the last thing), and
//! has a job, `report`, that says how things stand.
//! The add-on host's tests use it, so it also misbehaves on request: the
//! arguments "spin" (a loop that never ends) and "grow" (memory without
//! end). The argument "picture" shows its picture (`img/wave.png`) and a
//! Ring button that plays its bell (`sound/bell.wav`); Wrong asks for a
//! sound it does not have.

use std::collections::BTreeMap;
use theabbs_addon::screen::{Items, Screen};
use theabbs_addon::{
    Addon, Event, Fields, Input, Reply, Session, Settings, Value, Visitor, export, log, storage, ui,
};

pub struct Hello {
    greeting: String,
    /// Who has the window open: session → username.
    open: BTreeMap<Session, String>,
}

/// Draws a window: the line, and Again.
fn draw(session: Session, line: &str) {
    let mut s = Screen::new("Hello", 640, 200);
    s.background("navy")
        .text((20, 20, 600, 40), line, 28, "white")
        .button((20, 100, 200, 56), "&Again", "again");
    if let Err(e) = ui::show(session, &s) {
        log::warn(&format!("hello could not draw: {e}"));
    }
}

/// Its picture, and a button that rings its bell (interface 1.1).
fn draw_picture(session: Session) {
    let mut s = Screen::new("Hello", 640, 200);
    s.background("navy")
        .image((20, 20, 64, 64), "img/wave.png")
        .button((20, 100, 200, 56), "&Ring", "ring")
        .button((240, 100, 200, 56), "&Wrong", "wrong");
    if let Err(e) = ui::show(session, &s) {
        log::warn(&format!("hello could not draw: {e}"));
    }
}

fn clicks() -> u64 {
    storage::get("clicks").unwrap_or(0)
}

fn sign_ins() -> u64 {
    storage::get("logins").unwrap_or(0)
}

/// Keeps a note; a refusal (too big, or the notes full) goes to the log.
fn keep(key: &str, value: &impl serde::Serialize) {
    if let Err(e) = storage::set(key, value) {
        log::warn(&format!("hello could not keep {key}: {e}"));
    }
}

impl Addon for Hello {
    fn init(settings: &Settings) -> Result<Hello, String> {
        log::info("hello is ready");
        Ok(Hello {
            greeting: settings.text("greeting", "Hello"),
            open: BTreeMap::new(),
        })
    }

    fn shutdown(&mut self) {
        log::info("hello stops");
    }

    fn open(&mut self, visitor: &Visitor, args: &str) -> Result<(), String> {
        match args {
            "spin" => {
                // black_box, or the optimizer sees through it.
                let mut n: u64 = 0;
                loop {
                    n = std::hint::black_box(n.wrapping_add(1));
                    if std::hint::black_box(false) {
                        break;
                    }
                }
                Ok(())
            }
            "grow" => {
                let mut kept: Vec<Vec<u8>> = Vec::new();
                loop {
                    kept.push(vec![1; 1 << 20]);
                    if kept.len() == usize::MAX {
                        return Ok(());
                    }
                }
            }
            "refuse" => Err("not today".into()),
            "picture" => {
                draw_picture(visitor.session);
                Ok(())
            }
            _ => {
                draw(
                    visitor.session,
                    &format!("{}, {}!", self.greeting, visitor.name()),
                );
                self.open.insert(visitor.session, visitor.name().to_string());
                Ok(())
            }
        }
    }

    fn input(&mut self, session: Session, input: Input) {
        let Input::Click(name) = input else { return };
        let sound = match name.as_str() {
            "ring" => Some("sound/bell.wav"),
            "wrong" => Some("sound/none.ogg"),
            _ => None,
        };
        if let Some(sound) = sound
            && let Err(e) = ui::play_sound(session, sound)
        {
            log::warn(&format!("hello could not ring: {e}"));
        }
        if name == "again" {
            let n = clicks() + 1;
            keep("clicks", &n);
            let who = self.open.get(&session).cloned().unwrap_or_default();
            for s in self.open.keys() {
                draw(*s, &format!("Clicked {n} times, last by {who}."));
            }
        }
    }

    fn close(&mut self, session: Session) {
        self.open.remove(&session);
    }

    fn value(&mut self, _visitor: &Visitor, name: &str) -> Option<Value> {
        match name {
            "clicks" => Some(Value::Number(clicks() as i64)),
            "greeting" => Some(Value::Text(self.greeting.clone())),
            "sign_ins" => Some(Value::Number(sign_ins() as i64)),
            "seen" => Some(Value::Text(storage::get_text("seen").unwrap_or_default())),
            _ => None,
        }
    }

    fn call(&mut self, _visitor: &Visitor, name: &str, args: &[Value]) -> Result<Value, String> {
        match (name, args) {
            ("shout", [Value::Text(t)]) => Ok(Value::Text(format!("{}!", t.to_uppercase()))),
            _ => Err(format!("no function {name} for those values")),
        }
    }

    fn generate(&mut self, _visitor: &Visitor, args: &str) -> Result<Items, String> {
        let mut items = Items::new();
        items.button((20, 20, 260, 56), &format!("&Again {args}"), "again");
        Ok(items)
    }

    fn submit(&mut self, _visitor: &Visitor, fields: &Fields) -> Result<Reply, String> {
        let name = fields.get("name").unwrap_or("").trim();
        if name.is_empty() {
            return Err("Say who you are.".into());
        }
        Ok(Reply::Say(format!("Hello, {name}.")))
    }

    fn event(&mut self, event: Event) {
        let seen = match event {
            Event::SignIn(m) => {
                keep("logins", &(sign_ins() + 1));
                format!("{} came in", m.username)
            }
            Event::SignOut(m) => format!("{} left", m.username),
            Event::Joined(m) => format!("{} joined", m.username),
            Event::Flag { member, flag, on } => format!(
                "{}'s {flag} was {}",
                member.username,
                if on { "set" } else { "cleared" }
            ),
            Event::Credits {
                member,
                change,
                balance,
            } => {
                format!("{} got {change} credits, {balance} left", member.username)
            }
            Event::Upload {
                member,
                library,
                file,
            } => format!("{} sent {file} to {library}", member.username),
            Event::Download { member, file } => format!("{} fetched {file}", member.username),
            Event::Post { member, forum, topic } => format!("{} wrote in {forum}: {topic}", member.username),
            Event::Mail(m) => format!("{} got mail", m.username),
            Event::Chat { member, room } => format!("{} talked in {room}", member.username),
        };
        if let Err(e) = storage::set_text("seen", &seen) {
            log::warn(&format!("hello could not keep seen: {e}"));
        }
    }

    fn job(&mut self, job: &str) -> Result<String, String> {
        match job {
            "report" => Ok(format!("{} clicks, {} sign-ins.", clicks(), sign_ins())),
            _ => Err(format!("no job {job}")),
        }
    }
}

export!(Hello);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    #[test]
    fn says_hello_counts_and_rings() {
        let mut board = Board::<Hello>::start(&[("greeting", "Howdy")]).expect("starts");
        let bob = board.member("Bob");
        let visit = board.visit(&bob);
        board.open(&visit, "").expect("opens");
        assert!(board.screen(&visit).expect("drawn").contains("Howdy, Bob!"));
        board.click(&visit, "again");
        assert!(
            board
                .screen(&visit)
                .expect("drawn")
                .contains("Clicked 1 times, last by Bob.")
        );

        let other = board.visit(&bob);
        board.open(&other, "picture").expect("opens");
        board.click(&other, "ring");
        board.click(&other, "wrong");
        assert_eq!(board.sounds(&other), ["sound/bell.wav"]);
        assert!(board.log().iter().any(|l| l.contains("hello could not ring")));
    }
}
