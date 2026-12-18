//! The sample add-ons (`addons/trivia`, `poll`, `tricks`, `daily_code`,
//! `greeter`) on the host alone:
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
        for name in ["trivia", "poll", "tricks", "daily_code", "greeter"] {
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
    for sub in ["img", "sound"] {
        let Ok(files) = std::fs::read_dir(source.join(sub)) else {
            continue;
        };
        std::fs::create_dir(d.path().join(sub)).expect("folder");
        for f in files.flatten() {
            std::fs::copy(f.path(), d.path().join(sub).join(f.file_name())).expect("file");
        }
    }
    d
}

type Notes = BTreeMap<(Option<i64>, String), String>;

/// A board in miniature: notes, a log, and credits.
#[derive(Default, Clone)]
struct Board {
    log: Arc<Mutex<Vec<String>>>,
    notes: Arc<Mutex<Notes>>,
    credits: Arc<Mutex<BTreeMap<i64, i64>>>,
    flags: Arc<Mutex<Vec<(i64, String)>>>,
    letters: Arc<Mutex<Vec<(i64, String)>>>,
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
    fn has_flag(&mut self, member: i64, flag: &str) -> bool {
        self.flags
            .lock()
            .expect("flags")
            .contains(&(member, flag.to_string()))
    }
    fn set_flag(&mut self, member: i64, flag: &str, on: bool) -> Result<(), String> {
        let mut f = self.flags.lock().expect("flags");
        f.retain(|x| x != &(member, flag.to_string()));
        if on {
            f.push((member, flag.to_string()));
        }
        Ok(())
    }
    fn mail(&mut self, member: i64, subject: &str, _body: &str) -> Result<(), String> {
        self.letters
            .lock()
            .expect("letters")
            .push((member, subject.to_string()));
        Ok(())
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
    texts_with(out, session, &thea_addon::files::Files::default())
}

/// [`texts`] for an add-on with pictures.
fn texts_with(out: &[Out], session: u64, files: &thea_addon::files::Files) -> Vec<String> {
    let screen = out
        .iter()
        .rev()
        .find_map(|o| match o {
            Out::Show { session: s, screen } if *s == session => Some(screen.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing shown to {session}: {out:?}"));
    let parsed = thea_addon::items::check_with(&screen, false, files).expect("the item rule");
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

#[test]
fn five_tricks_deals_and_plays_to_the_end() {
    let caps = [Capability::Ui, Capability::UsersCredits, Capability::Notify];
    let (mut i, board, d) = start("tricks", &caps, &[("stake", "0"), ("seconds", "5")]);
    let files = thea_addon::files::Files::load(d.path()).expect("files");
    i.open(&member(1, 10, "Ann"), "").expect("open");
    i.open(&member(2, 20, "Bob"), "").expect("open");
    i.input(1, &Input::Callback("join".into())).expect("join");
    i.input(2, &Input::Callback("join".into())).expect("join");
    i.input(1, &Input::Callback("start".into())).expect("start");
    let out = i.take_out();
    assert!(
        out.iter()
            .any(|o| matches!(o, Out::PlaySound { session: 1, name } if name == "sound/deal.wav")),
        "{out:?}"
    );
    let shown = texts_with(&out, 1, &files);
    assert!(shown.iter().any(|t| t.starts_with("Trick 1 of 5")), "{shown:?}");
    // Nobody lays a card: the clock lays the lowest, five times over.
    let mut now = 1_800_000_000;
    for _ in 0..5 {
        now += 5;
        i.tick(now).expect("tick");
        now += 4;
        i.tick(now).expect("tick");
    }
    let over = texts_with(&i.take_out(), 2, &files);
    assert!(over.contains(&"Game over".to_string()), "{over:?}");
    let log = board.log.lock().expect("log").clone();
    assert!(log.is_empty(), "{log:?}");
}

#[test]
fn daily_code_takes_guesses_and_turns_the_day() {
    let (mut i, board, d) = start("daily_code", &[Capability::Ui], &[]);
    let files = thea_addon::files::Files::load(d.path()).expect("files");
    let ann = member(1, 10, "Ann");
    i.open(&ann, "").expect("open");
    for k in ["1", "2", "3", "4", "Enter"] {
        i.input(1, &Input::Key(k.into())).expect("key");
    }
    let shown = texts_with(&i.take_out(), 1, &files);
    assert!(shown.contains(&"1234".to_string()), "{shown:?}");
    assert_eq!(
        i.run_job("new_day"),
        Ok("day 1".to_string()),
        "the same day it began"
    );
    assert!(i.value(&ann, "streak").is_ok());
    let log = board.log.lock().expect("log").clone();
    assert!(log.is_empty(), "{log:?}");
}

#[test]
fn the_greeter_welcomes_a_new_member() {
    let caps = [
        Capability::Events,
        Capability::MailSend,
        Capability::UsersCredits,
        Capability::UsersFlags,
        Capability::Notify,
    ];
    let (mut i, board, _d) = start("greeter", &caps, &[("bonus", "25")]);
    let ann = Member {
        id: 10,
        username: "Ann".into(),
        admin: false,
    };
    i.event(&thea_addon::Event::Joined(ann)).expect("event");
    assert_eq!(
        *board.letters.lock().expect("letters"),
        [(10, "Welcome aboard".to_string())]
    );
    assert_eq!(board.credits.lock().expect("credits").get(&10), Some(&25));
    assert!(
        board
            .flags
            .lock()
            .expect("flags")
            .contains(&(10, "greeted".to_string()))
    );
    let out = i.take_out();
    assert!(
        out.iter().any(|o| matches!(o, Out::NotifyEveryone { .. })),
        "{out:?}"
    );
}
