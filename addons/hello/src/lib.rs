//! The smallest add-on: says hello in a window, and counts the clicks.
//! Screens can show the count (`{hello.clicks}`), shout
//! (`hello.shout("hi")`), have an Again button made for them
//! (`Generated(plugin: "hello")`) and send it a form with a `name` field.
//! One instance serves every caller, so a click shows in every open
//! window: "Clicked 3 times, last by Bob."
//! The add-on host's tests use it, so it also misbehaves on request: the
//! arguments "spin" (a loop that never ends) and "grow" (memory without
//! end).

use std::cell::RefCell;
use std::collections::BTreeMap;

thea_addon_sdk::wit_bindgen::generate!({
    inline: "
        package thea:hello;
        world hello {
            include theabbs:addon/base@1.0.0;
            import theabbs:addon/ui@1.0.0;
            export theabbs:addon/window@1.0.0;
            export theabbs:addon/values@1.0.0;
            export theabbs:addon/generator@1.0.0;
            export theabbs:addon/form-handler@1.0.0;
        }
    ",
    path: "../../crates/thea-addon/wit",
    world: "thea:hello/hello",
    runtime_path: "thea_addon_sdk::wit_bindgen::rt",
    generate_all,
});

use exports::theabbs::addon::form_handler::Reply;
use exports::theabbs::addon::{form_handler, generator, lifecycle, values, window};
use theabbs::addon::types::{Caller, Input, Value};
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

fn clicks() -> u64 {
    storage::get("clicks").and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn count() -> u64 {
    let n = clicks() + 1;
    storage::set("clicks", &n.to_string());
    n
}

impl values::Guest for Hello {
    fn get(_caller: Caller, name: String) -> Option<Value> {
        match name.as_str() {
            "clicks" => Some(Value::Number(clicks() as i64)),
            "greeting" => Some(Value::Text(GREETING.with(|g| g.borrow().clone()))),
            _ => None,
        }
    }

    fn call(_caller: Caller, name: String, args: Vec<Value>) -> Result<Value, String> {
        match (name.as_str(), args.as_slice()) {
            ("shout", [Value::Text(t)]) => Ok(Value::Text(format!("{}!", t.to_uppercase()))),
            _ => Err(format!("no function {name} for those values")),
        }
    }
}

impl generator::Guest for Hello {
    fn generate(_caller: Caller, args: String) -> Result<String, String> {
        Ok(format!(
            "[Button(rect: (20, 20, 260, 56), style: Raised(caption: \"&Again {args}\"), actions: [Callback(\"again\")])]"
        ))
    }
}

impl form_handler::Guest for Hello {
    fn submit(_caller: Caller, fields: Vec<(String, String)>) -> Result<Reply, String> {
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
    fn open(caller: Caller, args: String) -> Result<(), String> {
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
            _ => {
                let who = caller.member.map_or_else(|| "guest".to_string(), |m| m.handle);
                let greeting = GREETING.with(|g| g.borrow().clone());
                draw(caller.session, &format!("{greeting}, {who}!"));
                OPEN.with(|o| o.borrow_mut().insert(caller.session, who));
                Ok(())
            }
        }
    }

    fn on_input(session: u64, input: Input) {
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
