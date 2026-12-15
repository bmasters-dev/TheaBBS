//! The host with a real add-on (`addons/hello`, built here for
//! wasm32-wasip2): loaded, called, refused, and stopped when it misbehaves.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use thea_addon::{Capability, Error, Hook, Host, Input, Instance, Level, Member, Out, Services, Visitor};

/// Builds `hello` once, and gives the folder holding it.
fn built() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let target = root.join("target/addons");
        let status = Command::new(env!("CARGO"))
            .args(["build", "--release", "--quiet", "-p", "hello", "--target-dir"])
            .arg(&target)
            .current_dir(root.join("addons"))
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("RUSTFLAGS")
            .status()
            .expect("cargo");
        assert!(status.success(), "building addons/hello");
        target.join("wasm32-wasip2/release")
    })
}

/// The add-on's folder as a board has it: its `addon.toml` (as given)
/// and its component.
fn folder(manifest: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().expect("dir");
    std::fs::write(d.path().join("addon.toml"), manifest).expect("manifest");
    std::fs::copy(built().join("hello.wasm"), d.path().join("hello.wasm")).expect("wasm");
    d
}

fn hello() -> tempfile::TempDir {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../addons/hello/addon.toml");
    folder(&std::fs::read_to_string(manifest).expect("addon.toml"))
}

/// The add-on's notes: the board's (no member) and each member's.
type Notes = BTreeMap<(Option<i64>, String), String>;

#[derive(Default, Clone)]
struct Seen {
    log: Arc<Mutex<Vec<String>>>,
    notes: Arc<Mutex<Notes>>,
}

impl Services for Seen {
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
    fn keys(&mut self, prefix: &str) -> Vec<String> {
        self.notes
            .lock()
            .expect("notes")
            .keys()
            .filter(|(m, k)| m.is_none() && k.starts_with(prefix))
            .map(|(_, k)| k.clone())
            .collect()
    }
}

fn bob() -> Visitor {
    Visitor {
        session: 7,
        member: Some(Member {
            id: 2,
            username: "Bob".into(),
            admin: false,
        }),
    }
}

fn shown(out: &[Out]) -> Vec<&str> {
    out.iter()
        .filter_map(|o| match o {
            Out::Show { screen, .. } => Some(screen.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn loads_draws_and_keeps_notes() {
    let d = hello();
    let host = Host::new().expect("host");
    let loaded = host
        .load(d.path(), &[Capability::Ui, Capability::Events])
        .expect("load");
    assert_eq!(loaded.manifest.name, "hello");
    assert_eq!(loaded.uses, vec![Capability::Ui]);
    assert_eq!(
        loaded.hooks,
        vec![
            Hook::Window,
            Hook::Values,
            Hook::Generator,
            Hook::FormHandler,
            Hook::Events,
            Hook::Scheduled
        ]
    );

    let mut seen = Seen::default();
    let settings = vec![("greeting".to_string(), "Howdy".to_string())];
    let mut i = Instance::start(&host, &loaded, Box::new(seen.clone()), &settings).expect("start");
    assert_eq!(*seen.log.lock().expect("log"), vec!["Info: hello is ready"]);

    i.open(&bob(), "").expect("open");
    let out = i.take_out();
    assert!(
        matches!(&out[..], [Out::Show { session: 7, screen }] if screen.contains("Howdy, Bob!")),
        "{out:?}"
    );
    for _ in 0..2 {
        i.input(7, &Input::Callback("again".into())).expect("input");
    }
    let out = i.take_out();
    assert!(
        shown(&out)[1].contains("Clicked 2 times, last by Bob."),
        "{out:?}"
    );
    assert_eq!(seen.get(None, "clicks").as_deref(), Some("2"));

    // What screens ask of it (M7 step 7.3).
    assert_eq!(i.value(&bob(), "clicks"), Ok(Some(thea_addon::Value::Number(2))));
    assert_eq!(i.value(&bob(), "nothing"), Ok(None));
    assert_eq!(
        i.function(&bob(), "shout", &[thea_addon::Value::Text("hi".into())]),
        Ok(thea_addon::Value::Text("HI!".into()))
    );
    assert!(i.function(&bob(), "whisper", &[]).is_err());
    let made = i.generate(&bob(), "now").expect("generate");
    assert!(
        thea_addon::items::check_generated(&made, "hello", false).is_ok(),
        "{made}"
    );
    assert_eq!(
        i.submit(&bob(), &[("name".into(), "Ann".into())]),
        Ok(thea_addon::Reply::Say("Hello, Ann.".into()))
    );
    assert_eq!(i.submit(&bob(), &[]), Err(Error::Said("Say who you are.".into())));

    assert_eq!(i.open(&bob(), "refuse"), Err(Error::Said("not today".into())));
    assert!(i.broken().is_none(), "an add-on saying no is not broken");
    let ann = thea_addon::Member {
        id: 3,
        username: "Ann".into(),
        admin: false,
    };
    i.event(&thea_addon::Event::SignIn(ann.clone())).expect("login");
    i.event(&thea_addon::Event::Chat(ann, "Lobby".into()))
        .expect("chat");
    assert_eq!(
        i.value(&bob(), "seen"),
        Ok(Some(thea_addon::Value::Text("Ann talked in Lobby".into())))
    );
    assert_eq!(
        i.value(&bob(), "sign_ins"),
        Ok(Some(thea_addon::Value::Number(1)))
    );
    let report = i.run_job("report").expect("report");
    assert!(report.ends_with(" clicks, 1 sign-ins."), "{report}");
    assert_eq!(i.run_job("nightly"), Err(Error::Said("no job nightly".into())));
    i.shutdown().expect("shutdown");
    assert_eq!(
        seen.log.lock().expect("log").last().map(String::as_str),
        Some("Info: hello stops")
    );
}

#[test]
fn refuses_what_was_not_granted_or_asked_for() {
    let d = hello();
    let host = Host::new().expect("host");
    assert_eq!(
        host.load(d.path(), &[]).map(|_| ()),
        Err(Error::NotGranted(vec![Capability::Ui, Capability::Events]))
    );
    // Hearing members is asked for too: an add-on with the events hook
    // whose addon.toml doesn't say so is refused (the guide test's B8).
    let deaf = folder("name = \"hello\"\nversion = \"0.1.0\"\ncapabilities = [\"ui\"]\n");
    assert_eq!(
        host.load(deaf.path(), &Capability::ALL).map(|_| ()),
        Err(Error::NotAsked(vec![Capability::Events]))
    );
    let quiet = folder("name = \"hello\"\nversion = \"0.1.0\"\n");
    assert_eq!(
        host.load(quiet.path(), &Capability::ALL).map(|_| ()),
        Err(Error::NotAsked(vec![Capability::Ui])),
        "addon.toml cannot hide what it uses"
    );
    let bad = folder("name = \"user\"\nversion = \"0.1.0\"\n");
    assert!(matches!(host.load(bad.path(), &[]), Err(Error::Manifest(_))));
}

#[test]
fn stops_a_loop_and_a_memory_hog() {
    let d = hello();
    let host = Host::with_fuel(200_000_000).expect("host");
    let loaded = host
        .load(d.path(), &[Capability::Ui, Capability::Events])
        .expect("load");

    let mut i = Instance::start(&host, &loaded, Box::new(Seen::default()), &[]).expect("start");
    let began = Instant::now();
    assert_eq!(i.open(&bob(), "spin"), Err(Error::TooLong));
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    assert!(
        matches!(i.open(&bob(), ""), Err(Error::Broken(_))),
        "it stays stopped"
    );

    let mut i = Instance::start(&host, &loaded, Box::new(Seen::default()), &[]).expect("start");
    // Said plainly, not as a wasm backtrace (the guide test's A17).
    assert_eq!(i.open(&bob(), "grow"), Err(Error::TooBig));
    assert_eq!(
        Error::TooBig.to_string(),
        "it used more memory than add-ons may (64 MB) and was stopped"
    );
    assert!(i.broken().is_some());
}
