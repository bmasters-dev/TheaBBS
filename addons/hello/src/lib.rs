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

use std::cell::RefCell;
use std::collections::BTreeMap;

thea_addon_sdk::wit_bindgen::generate!({
    inline: "
        package thea:hello;
        world hello {
            include theabbs:addon/base@1.1.0;
            import theabbs:addon/ui@1.1.0;
            export theabbs:addon/window@1.1.0;
            export theabbs:addon/values@1.1.0;
            export theabbs:addon/generator@1.1.0;
            export theabbs:addon/form-handler@1.1.0;
            export theabbs:addon/events@1.1.0;
            export theabbs:addon/scheduled@1.1.0;
        }
    ",
    path: "../../crates/thea-addon/wit",
    world: "thea:hello/hello",
    runtime_path: "thea_addon_sdk::wit_bindgen::rt",
    generate_all,
});

use exports::theabbs::addon::events::Event;
use exports::theabbs::addon::form_handler::Reply;
use exports::theabbs::addon::{events, form_handler, generator, lifecycle, scheduled, values, window};
use theabbs::addon::types::{Input, Value, Visitor};
use theabbs::addon::{log, storage, ui};

thread_local! {
    static GREETING: RefCell<String> = RefCell::new(String::from("Hello"));
    /// Who has the window open: session → handle.
    static OPEN: RefCell<BTreeMap<u64, String>> = const { RefCell::new(BTreeMap::new()) };
}

struct Hello;

fn draw(session: u64, line: &str) {
    let screen = format!(
        "Screen(format: 1, title: \"Hello\", canvas: (640, 200), background: Solid(\"navy\"), items: [\
         Text(rect: (20, 20, 600, 40), text: {line:?}, font: Font(face: \"sans\", size: (0, 28), style: []), color: \"white\"), \
         Button(rect: (20, 100, 200, 56), style: Raised(caption: \"&Again\"), actions: [Callback(\"again\")])])"
    );
    if let Err(e) = ui::show(session, &screen) {
        log::warn(&format!("hello could not draw: {e}"));
    }
}

/// Its picture, and a button that rings its bell (interface 1.1).
fn draw_picture(session: u64) {
    let screen = "Screen(format: 1, title: \"Hello\", canvas: (640, 200), background: Solid(\"navy\"), items: [\
         Image(rect: (20, 20, 64, 64), src: \"img/wave.png\"), \
         Button(rect: (20, 100, 200, 56), style: Raised(caption: \"&Ring\"), actions: [Callback(\"ring\")]), \
         Button(rect: (240, 100, 200, 56), style: Raised(caption: \"&Wrong\"), actions: [Callback(\"wrong\")])])";
    if let Err(e) = ui::show(session, screen) {
        log::warn(&format!("hello could not draw: {e}"));
    }
}

fn clicks() -> u64 {
    storage::get("clicks").and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Keeps a note; a refusal (too big, or the notes full) goes to the log.
fn keep(key: &str, value: &str) {
    if let Err(e) = storage::set(key, value) {
        log::warn(&format!("hello could not keep {key}: {e}"));
    }
}

fn count() -> u64 {
    let n = clicks() + 1;
    if let Err(e) = storage::set("clicks", &n.to_string()) {
        log::warn(&format!("hello could not keep the count: {e}"));
    }
    n
}

impl values::Guest for Hello {
    fn get(_visitor: Visitor, name: String) -> Option<Value> {
        match name.as_str() {
            "clicks" => Some(Value::Number(clicks() as i64)),
            "greeting" => Some(Value::Text(GREETING.with(|g| g.borrow().clone()))),
            "sign_ins" => Some(Value::Number(sign_ins() as i64)),
            "seen" => Some(Value::Text(storage::get("seen").unwrap_or_default())),
            _ => None,
        }
    }

    fn call(_visitor: Visitor, name: String, args: Vec<Value>) -> Result<Value, String> {
        match (name.as_str(), args.as_slice()) {
            ("shout", [Value::Text(t)]) => Ok(Value::Text(format!("{}!", t.to_uppercase()))),
            _ => Err(format!("no function {name} for those values")),
        }
    }
}

fn sign_ins() -> u64 {
    storage::get("logins").and_then(|v| v.parse().ok()).unwrap_or(0)
}

impl events::Guest for Hello {
    fn happened(event: Event) {
        let seen = match event {
            Event::SignIn(m) => {
                keep("logins", &(sign_ins() + 1).to_string());
                format!("{} came in", m.username)
            }
            Event::SignOut(m) => format!("{} left", m.username),
            Event::Joined(m) => format!("{} joined", m.username),
            Event::Flag((m, flag, on)) => {
                format!(
                    "{}'s {flag} was {}",
                    m.username,
                    if on { "set" } else { "cleared" }
                )
            }
            Event::Credits((m, by, left)) => format!("{} got {by} credits, {left} left", m.username),
            Event::Upload((m, library, file)) => format!("{} sent {file} to {library}", m.username),
            Event::Download((m, file)) => format!("{} fetched {file}", m.username),
            Event::Post((m, forum, topic)) => {
                format!("{} wrote in {forum}: {topic}", m.username)
            }
            Event::Mail(m) => format!("{} got mail", m.username),
            Event::Chat((m, room)) => format!("{} talked in {room}", m.username),
        };
        keep("seen", &seen);
    }
}

impl scheduled::Guest for Hello {
    fn run(job: String) -> Result<String, String> {
        match job.as_str() {
            "report" => Ok(format!("{} clicks, {} sign-ins.", clicks(), sign_ins())),
            _ => Err(format!("no job {job}")),
        }
    }
}

impl generator::Guest for Hello {
    fn generate(_visitor: Visitor, args: String) -> Result<String, String> {
        Ok(format!(
            "[Button(rect: (20, 20, 260, 56), style: Raised(caption: \"&Again {args}\"), actions: [Callback(\"again\")])]"
        ))
    }
}

impl form_handler::Guest for Hello {
    fn submit(_visitor: Visitor, fields: Vec<(String, String)>) -> Result<Reply, String> {
        let name = fields
            .iter()
            .find(|(k, _)| k == "name")
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            return Err("Say who you are.".into());
        }
        Ok(Reply::Say(format!("Hello, {name}.")))
    }
}

impl lifecycle::Guest for Hello {
    fn init(settings: Vec<(String, String)>) -> Result<(), String> {
        for (k, v) in settings {
            if k == "greeting" {
                GREETING.with(|g| *g.borrow_mut() = v);
            }
        }
        log::info("hello is ready");
        Ok(())
    }

    fn shutdown() {
        log::info("hello stops");
    }
}

impl window::Guest for Hello {
    fn open(visitor: Visitor, args: String) -> Result<(), String> {
        match args.as_str() {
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
                let who = visitor.member.map_or_else(|| "guest".to_string(), |m| m.username);
                let greeting = GREETING.with(|g| g.borrow().clone());
                draw(visitor.session, &format!("{greeting}, {who}!"));
                OPEN.with(|o| o.borrow_mut().insert(visitor.session, who));
                Ok(())
            }
        }
    }

    fn on_input(session: u64, input: Input) {
        if let Input::Callback(name) = &input {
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
        }
        if let Input::Callback(name) = input
            && name == "again"
        {
            let n = count();
            let open = OPEN.with(|o| o.borrow().clone());
            let who = open.get(&session).cloned().unwrap_or_default();
            for s in open.keys() {
                draw(*s, &format!("Clicked {n} times, last by {who}."));
            }
        }
    }

    fn close(session: u64) {
        OPEN.with(|o| o.borrow_mut().remove(&session));
    }

    fn tick(_now: i64) {}
}

export!(Hello);
