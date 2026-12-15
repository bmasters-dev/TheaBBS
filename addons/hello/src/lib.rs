//! The smallest add-on: says hello in a window, and counts the clicks.
//! The add-on host's tests use it, so it also misbehaves on request: the
//! arguments "spin" (a loop that never ends) and "grow" (memory without
//! end).

use std::cell::RefCell;

thea_addon_sdk::wit_bindgen::generate!({
    inline: "
        package thea:hello;
        world hello {
            include theabbs:addon/base@1.0.0;
            import theabbs:addon/ui@1.0.0;
            export theabbs:addon/window@1.0.0;
        }
    ",
    path: "../../crates/thea-addon/wit",
    world: "thea:hello/hello",
    runtime_path: "thea_addon_sdk::wit_bindgen::rt",
    generate_all,
});

use exports::theabbs::addon::{lifecycle, window};
use theabbs::addon::types::{Caller, Input};
use theabbs::addon::{log, storage, ui};

thread_local! {
    static GREETING: RefCell<String> = RefCell::new(String::from("Hello"));
}

struct Hello;

fn draw(session: u64, line: &str) {
    let items = format!(
        "[Text(rect: (20, 20, 600, 40), text: {line:?}), Button(rect: (20, 80, 200, 40), style: Flat(caption: \"Again\"), actions: [Callback(\"again\")])]"
    );
    if let Err(e) = ui::show(session, "Hello", &items) {
        log::warn(&format!("hello could not draw: {e}"));
    }
}

fn count() -> u64 {
    let n = storage::get("clicks")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0_u64)
        + 1;
    storage::set("clicks", &n.to_string());
    n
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
                Ok(())
            }
        }
    }

    fn on_input(session: u64, input: Input) {
        if let Input::Callback(name) = input
            && name == "again"
        {
            draw(session, &format!("Clicked {} times.", count()));
        }
    }

    fn close(_session: u64) {}

    fn tick(_now: i64) {}
}

export!(Hello);
