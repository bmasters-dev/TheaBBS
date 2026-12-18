//! The sample add-ons (`addons/trivia`, `addons/poll`) on the host alone:
//! what they draw passes the item rule, and they keep their state.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use thea_addon::{Capability, Host, Input, Instance, Level, Member, Out, Services, Value, Visitor};

/// Builds the samples once; the folder holding their components.
fn built() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let target = root.join("target/addons");
        // One at a time: built together, cargo would give each the hooks
        // (features) of every other.
        for name in ["trivia", "poll"] {
            let status = Command::new(env!("CARGO"))
                .args(["build", "--release", "--quiet", "-p", name, "--target-dir"])
                .arg(&target)
                .current_dir(root.join("addons"))
                .env_remove("CARGO_TARGET_DIR")
                .env_remove("RUSTFLAGS")
                .status()
                .expect("cargo");
            assert!(status.success(), "building {name}");
        }
        target.join("wasm32-wasip2/release")
    })
}

fn folder(name: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().expect("dir");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../addons")
        .join(name);
    std::fs::copy(source.join("addon.toml"), d.path().join("addon.toml")).expect("manifest");
    let wasm = format!("{name}.wasm");
    std::fs::copy(built().join(&wasm), d.path().join(&wasm)).expect("wasm");
    d
}

type Notes = BTreeMap<(Option<i64>, String), String>;

/// A board in miniature: notes, a log, and credits.
#[derive(Default, Clone)]
struct Board {
    log: Arc<Mutex<Vec<String>>>,
    notes: Arc<Mutex<Notes>>,
    credits: Arc<Mutex<BTreeMap<i64, i64>>>,
}

impl Services for Board {
    fn log(&mut self, level: Level, text: &str) {
        self.log.lock().expect("log").push(format!("{level:?}: {text}"));
    }
    fn now(&self) -> i64 {
        1_800_000_000
    }
    fn get(&mut self, member: Option<i64>, key: &str) -> Option<String> {
        self.notes
            .lock()
            .expect("notes")
            .get(&(member, key.to_string()))
            .cloned()
    }
    fn set(&mut self, member: Option<i64>, key: &str, value: &str) -> Result<(), String> {
        self.notes
            .lock()
            .expect("notes")
            .insert((member, key.to_string()), value.to_string());
        Ok(())
    }
    fn delete(&mut self, member: Option<i64>, key: &str) {
        self.notes
            .lock()
            .expect("notes")
            .remove(&(member, key.to_string()));
    }
    fn keys(&mut self, _prefix: &str) -> Vec<String> {
        Vec::new()
    }
    fn balance(&mut self, member: i64) -> i64 {
        self.credits
            .lock()
            .expect("credits")
            .get(&member)
            .copied()
            .unwrap_or(0)
    }
    fn give(&mut self, member: i64, amount: i64, _reason: &str) -> Result<i64, String> {
        let mut c = self.credits.lock().expect("credits");
        let n = c.entry(member).or_default();
        *n += amount;
        Ok(*n)
    }
}

fn member(session: u64, id: i64, username: &str) -> Visitor {
    Visitor {
        session,
        member: Some(Member {
            id,
            username: username.into(),
            admin: false,
        }),
    }
}

fn start(name: &str, caps: &[Capability], settings: &[(&str, &str)]) -> (Instance, Board, tempfile::TempDir) {
    let d = folder(name);
    let host = Host::new().expect("host");
    let loaded = host.load(d.path(), caps).expect("load");
    let board = Board::default();
    let settings: Vec<(String, String)> = settings
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let i = Instance::start(&host, &loaded, Box::new(board.clone()), &settings).expect("start");
    (i, board, d)
}

/// The texts of the last screen shown to `session`.
fn texts(out: &[Out], session: u64) -> Vec<String> {
    let screen = out
        .iter()
        .rev()
        .find_map(|o| match o {
            Out::Show { session: s, screen } if *s == session => Some(screen.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing shown to {session}: {out:?}"));
    let parsed = thea_addon::items::check(&screen, false).expect("the item rule");
    parsed
        .items
        .iter()
        .filter_map(|i| match i {
            thea_screen::types::Item::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn trivia_plays_a_game() {
    let caps = [Capability::Ui, Capability::UsersCredits, Capability::Notify];
    let settings = [("questions", "1"), ("seconds", "10"), ("prize", "7")];
    let (mut i, board, _d) = start("trivia", &caps, &settings);
    i.open(&member(1, 10, "Ann"), "").expect("open");
    i.open(&member(2, 20, "Bob"), "").expect("open");
    let out = i.take_out();
    assert!(texts(&out, 2).iter().any(|t| t == "Playing: Ann, Bob"), "{out:?}");

    i.input(1, &Input::Callback("start".into())).expect("start");
    let out = i.take_out();
    let log = board.log.lock().expect("log").clone();
    assert!(log.is_empty(), "{log:?}");
    let shown = texts(&out, 1);
    assert!(
        shown[1].starts_with("Question 1 of 1 · 10 seconds left"),
        "{shown:?}"
    );

    // Nobody answers: time runs out, the answer shows, then the end.
    i.tick(1_800_000_010).expect("tick");
    assert!(texts(&i.take_out(), 1).iter().any(|t| t == "Nobody had it."));
    i.tick(1_800_000_020).expect("tick");
    let over = texts(&i.take_out(), 2);
    assert!(over.contains(&"Game over".to_string()), "{over:?}");
    assert!(
        board.credits.lock().expect("credits").is_empty(),
        "no prize without points"
    );
    i.tick(1_800_000_040).expect("tick");
    assert!(texts(&i.take_out(), 1).iter().any(|t| t.starts_with("Playing: ")));
    assert_eq!(
        i.value(&member(1, 10, "Ann"), "playing"),
        Ok(Some(Value::Number(2)))
    );
}

#[test]
fn the_poll_counts_votes_once() {
    let (mut i, _board, _d) = start("poll", &[], &[("question", "Tea?"), ("answers", "Yes | No")]);
    let ann = member(1, 10, "Ann");
    let form = i.generate(&ann, "0 0 800").expect("form");
    assert!(form.contains("Choice([\"Yes\", \"No\"])"), "{form}");
    thea_addon::items::check_generated(&form, "poll", false).expect("the item rule");
    let vote = |v: &str| vec![("answer".to_string(), v.to_string())];
    assert!(i.submit(&ann, &vote("Maybe")).is_err());
    assert!(i.submit(&ann, &vote("no")).is_ok());
    assert!(i.submit(&ann, &vote("Yes")).is_err(), "once");
    assert_eq!(i.value(&ann, "voted"), Ok(Some(Value::YesNo(true))));
    assert_eq!(i.value(&ann, "leading"), Ok(Some(Value::Text("No".into()))));
    let results = i.generate(&ann, "0 0 800").expect("results");
    thea_addon::items::check_generated(&results, "poll", false).expect("the item rule");
    assert!(results.contains("1 (100%)"), "{results}");
}
