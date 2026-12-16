//! Add-ons on a running board (M7 step 7.1): installed, refused until
//! granted, started, called, reloaded when nobody has them open, held back
//! when a new version asks for more, switched off and removed.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use thea_addon::{Member, Out, Visitor};
use thea_server::addons;
use thea_server::board::Board;
use thea_server::config::Config;

/// Builds `addons/hello` once; the folder holding `hello.wasm`.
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

/// A copy of hello to install, at `version`, asking for `caps`.
fn hello(version: &str, caps: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().expect("dir");
    let manifest = format!(
        "name = \"hello\"\ntitle = \"Hello\"\nversion = \"{version}\"\ncapabilities = [{caps}, \"events\"]\n\n[settings.greeting]\nkind = \"text\"\ndefault = \"Hello\"\n"
    );
    std::fs::write(d.path().join("addon.toml"), manifest).expect("manifest");
    std::fs::copy(built().join("hello.wasm"), d.path().join("hello.wasm")).expect("wasm");
    d
}

async fn board() -> (tempfile::TempDir, thea_server::Running) {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("thea-server.toml");
    std::fs::write(&path, thea_server::config::template("Test Board")).expect("write");
    let config = Config::load(&path).expect("config");
    let running = thea_server::start(config, Some(vec!["127.0.0.1:0".parse().expect("addr")]))
        .await
        .expect("start");
    running
        .board
        .store
        .create_user("Bob", "a good password", false)
        .await
        .expect("bob");
    (dir, running)
}

/// Waits until `f` holds (the board looks at its add-ons every second).
async fn until(what: &str, mut f: impl AsyncFnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !f().await {
        assert!(Instant::now() < end, "waited too long for: {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn version(b: &Board) -> Option<String> {
    b.addons
        .running()
        .into_iter()
        .find(|r| r.name == "hello")
        .map(|r| r.version)
}

async fn problem(b: &Board) -> String {
    b.store
        .addon("hello")
        .await
        .expect("read")
        .map(|r| r.problem)
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn install_grant_run_reload_and_remove() {
    let (_dir, running) = board().await;
    let b: Arc<Board> = running.board.clone();
    let (store, config) = (&b.store, &b.config);

    let i = addons::install(store, config, hello("0.1.0", "\"ui\"").path(), false)
        .await
        .expect("install");
    assert!(i.new);
    assert_eq!(i.manifest.title, "Hello");
    use thea_addon::Capability::{Events, Ui};
    assert_eq!(i.ungranted, vec![Ui, Events]);
    assert_eq!(addons::asks(&i.manifest)[0], "draw in its own windows (ui)");
    assert!(addons::asks(&i.manifest)[1].starts_with("hear what members do"));
    assert!(addons::folder(config).join("hello/hello.wasm").exists());

    // On but not granted: it waits, and says why.
    store.set_addon_enabled("hello", true).await.expect("on");
    until("the reason", async || problem(&b).await.contains("not granted")).await;
    assert!(version(&b).is_none());

    addons::grant(store, config, "hello").await.expect("grant");
    addons::set_setting(store, config, "hello", "greeting", "Howdy")
        .await
        .expect("setting");
    until("hello to start", async || version(&b).as_deref() == Some("0.1.0")).await;
    assert_eq!(problem(&b).await, "");

    let bob = Visitor {
        session: 7,
        member: Some(Member {
            id: 2,
            username: "Bob".into(),
            admin: false,
        }),
    };
    let visitor = bob.clone();
    // As the board does: the window is noted open before the add-on draws.
    b.addons.window("hello", 7, true);
    let out = b
        .addons
        .call(&b, "hello", move |i| {
            i.open(&visitor, "").expect("open");
            i.take_out()
        })
        .await
        .expect("running");
    assert!(
        matches!(&out[..], [Out::Show { screen, .. }] if screen.contains("Howdy, Bob!")),
        "{out:?}"
    );
    let log = store
        .activity(&thea_store::activity::Filter {
            kind: Some(thea_store::activity::Kind::Addon),
            ..Default::default()
        })
        .await
        .expect("log");
    assert!(
        log.iter().any(|e| e.text == "Hello: started, version 0.1.0."),
        "{:?}",
        log.iter().map(|e| &e.text).collect::<Vec<_>>()
    );

    // A new version waits while Bob has it open, then takes over.
    addons::install(store, config, hello("0.2.0", "\"ui\"").path(), false)
        .await
        .expect("again");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(version(&b).as_deref(), Some("0.1.0"), "not while it is open");
    b.addons.window("hello", 7, false);
    until("0.2.0", async || version(&b).as_deref() == Some("0.2.0")).await;

    // One that asks for more waits for the admin; the old one runs on.
    let more = addons::install(
        store,
        config,
        hello("0.3.0", "\"ui\", \"users.credits\"").path(),
        false,
    )
    .await
    .expect("more");
    assert_eq!(more.ungranted, vec![thea_addon::Capability::UsersCredits]);
    until("the reason", async || problem(&b).await.contains("users.credits")).await;
    assert!(
        problem(&b)
            .await
            .ends_with("The version that ran before keeps running.")
    );
    assert_eq!(version(&b).as_deref(), Some("0.2.0"));
    addons::grant(store, config, "hello").await.expect("grant more");
    until("0.3.0", async || version(&b).as_deref() == Some("0.3.0")).await;

    // An add-on file, its folder inside.
    let file = tempfile::tempdir().expect("dir");
    let zip_path = file.path().join("hello.theaaddon");
    {
        let src = hello("0.4.0", "\"ui\", \"users.credits\"");
        let f = std::fs::File::create(&zip_path).expect("create");
        let mut zip = zip::ZipWriter::new(f);
        for name in ["addon.toml", "hello.wasm"] {
            zip.start_file(format!("hello/{name}"), zip::write::SimpleFileOptions::default())
                .expect("start");
            zip.write_all(&std::fs::read(src.path().join(name)).expect("read"))
                .expect("write");
        }
        zip.finish().expect("finish");
    }
    let i = addons::install(store, config, &zip_path, false)
        .await
        .expect("from a file");
    assert!(!i.new);
    assert!(i.ungranted.is_empty());
    until("0.4.0", async || version(&b).as_deref() == Some("0.4.0")).await;

    // Not newer, or another author's: only when told to replace it.
    let older = addons::install(store, config, hello("0.3.0", "\"ui\"").path(), false).await;
    assert!(matches!(older, Err(addons::Refused::Replace(_))), "{older:?}");
    let theirs = hello("9.0.0", "\"ui\"");
    let m = std::fs::read_to_string(theirs.path().join("addon.toml")).expect("read");
    std::fs::write(
        theirs.path().join("addon.toml"),
        format!("author = \"Someone Else\"\n{m}"),
    )
    .expect("write");
    let other = addons::install(store, config, theirs.path(), false).await;
    assert!(
        matches!(&other, Err(addons::Refused::Replace(why)) if why.contains("Someone Else")),
        "{other:?}"
    );
    assert_eq!(version(&b).as_deref(), Some("0.4.0"));
    // The old one's settings and notes are not handed on (S5).
    store
        .set_addon_setting("hello", "greeting", "Old author's")
        .await
        .expect("set");
    store
        .set_addon_note("hello", None, "clicks", "3")
        .await
        .expect("note");
    let i = addons::install(store, config, theirs.path(), true)
        .await
        .expect("replaced");
    assert_eq!(i.replaced, Some(("0.4.0".to_string(), String::new())));
    assert_eq!(i.ungranted, vec![Ui, Events], "nothing granted");
    assert!(
        store
            .addon("hello")
            .await
            .expect("read")
            .expect("row")
            .granted
            .is_empty()
    );
    let row = store.addon("hello").await.expect("read").expect("row");
    assert!(!row.enabled, "another author's starts off");
    assert!(store.addon_settings("hello").await.expect("read").is_empty());
    assert_eq!(
        store.addon_note("hello", None, "clicks").await.expect("read"),
        None
    );

    // A broken file changes nothing.
    std::fs::write(file.path().join("bad.theaaddon"), b"not a zip").expect("write");
    assert!(
        addons::install(store, config, &file.path().join("bad.theaaddon"), false)
            .await
            .is_err()
    );

    store.set_addon_enabled("hello", false).await.expect("off");
    until("hello to stop", async || version(&b).is_none()).await;
    addons::remove(store, config, "hello").await.expect("remove");
    assert!(store.addon("hello").await.expect("read").is_none());
    assert!(!addons::folder(config).join("hello").exists());
    assert!(addons::remove(store, config, "hello").await.is_err());
}

/// Events reach an add-on that hears them; its jobs get rows the admin
/// can see, run when due or when asked, and leave with it (M7 step 7.4).
#[tokio::test(flavor = "multi_thread")]
async fn events_and_jobs() {
    use thea_server::scheduler;
    let (_dir, running) = board().await;
    let b: Arc<Board> = running.board.clone();
    let (store, config) = (&b.store, &b.config);

    let src = tempfile::tempdir().expect("dir");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../addons/hello");
    std::fs::copy(root.join("addon.toml"), src.path().join("addon.toml")).expect("manifest");
    std::fs::copy(built().join("hello.wasm"), src.path().join("hello.wasm")).expect("wasm");
    addons::install(store, config, src.path(), false)
        .await
        .expect("install");
    addons::grant(store, config, "hello").await.expect("grant");
    store.set_addon_enabled("hello", true).await.expect("on");
    until("hello to start", async || version(&b).is_some()).await;

    let bob = Member {
        id: 2,
        username: "Bob".into(),
        admin: false,
    };
    b.addons.event(&b, thea_addon::Event::SignIn(bob.clone()));
    b.addons.event(
        &b,
        thea_addon::Event::Post(bob.clone(), "General".into(), "Hi all".into()),
    );
    let visitor = Visitor {
        session: 1,
        member: Some(bob),
    };
    let ask = |name: &'static str| {
        let visitor = visitor.clone();
        let b = b.clone();
        async move {
            b.addons
                .call(&b, "hello", move |i| i.value(&visitor, name).expect("value"))
                .await
                .expect("running")
        }
    };
    until("the post to be heard", async || {
        ask("seen").await == Some(thea_addon::Value::Text("Bob wrote in General: Hi all".into()))
    })
    .await;
    assert_eq!(ask("sign_ins").await, Some(thea_addon::Value::Number(1)));

    // The job gets its row on the next tick, and shows with the board's.
    let now = thea_store::now();
    scheduler::addon_tick(&b, now).await;
    let all = scheduler::described(store, config).await;
    let report = all.iter().find(|j| j.name == "hello.report").expect("listed");
    assert!(report.addon);
    assert_eq!(report.title, "Hello: Report");
    assert!(all.iter().any(|j| j.name == "records" && !j.addon));
    let row = |rows: Vec<thea_store::jobs::JobState>| {
        rows.into_iter().find(|s| s.name == "hello.report").expect("row")
    };
    assert!(
        row(store.jobs().await.expect("jobs")).last_run.is_none(),
        "not due yet"
    );

    // Asked to run, it runs on the next tick, and says so in the log.
    let said = scheduler::ask(store, "hello.report", now).await.expect("ask");
    assert!(said.starts_with("Asked the board"), "{said}");
    assert!(scheduler::ask(store, "hello.nothing", now).await.is_err());
    scheduler::addon_tick(&b, now + 1).await;
    let s = row(store.jobs().await.expect("jobs"));
    assert_eq!((s.last_ok, s.last_text.as_str()), (true, "0 clicks, 1 sign-ins."));
    let log = store
        .activity(&thea_store::activity::Filter::default())
        .await
        .expect("log");
    assert!(
        log.iter()
            .any(|e| e.text == "Hello: Report: 0 clicks, 1 sign-ins."),
        "{:?}",
        log.iter().map(|e| &e.text).collect::<Vec<_>>()
    );

    // Removed, its jobs go with it.
    addons::remove(store, config, "hello").await.expect("remove");
    assert!(
        store
            .jobs()
            .await
            .expect("jobs")
            .iter()
            .all(|s| !s.name.starts_with("hello."))
    );
}
