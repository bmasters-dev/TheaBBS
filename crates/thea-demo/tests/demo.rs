//! thea-demo on a board made the way `thea-admin init` makes one: what it
//! fills, that the board's own checks stay clean, that the board starts,
//! and that a second run is refused.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use thea_server::config::Config;
use thea_store::Store;

fn starter() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for e in std::fs::read_dir(from).expect("read dir").flatten() {
        let target = to.join(e.file_name());
        if e.file_type().expect("type").is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).expect("copy");
        }
    }
}

/// A new board, as `thea-admin init` makes it (crates/thea-admin, `init`):
/// settings, screens, documents, the starter's database rows, its library
/// files, and the sample add-ons when they have been built.
async fn init(dir: &Path) -> Config {
    let toml = dir.join("thea-server.toml");
    std::fs::create_dir_all(dir).expect("mkdir");
    std::fs::write(&toml, thea_server::config::template("Cloud Nine BBS")).expect("toml");
    let config = Config::load(&toml).expect("config");
    copy_dir(&starter().join("screens"), &config.path(&config.paths.screens));
    copy_dir(
        &starter().join("documents"),
        &config.path(&config.paths.documents),
    );
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("db");
    thea_server::starter::seed(&store).await.expect("seed");
    for library in store.libraries(None).await.expect("libraries") {
        let to = thea_server::files::folder(&config, &library);
        let from = starter().join("files").join(&library.name);
        if from.is_dir() {
            copy_dir(&from, &to);
        } else {
            std::fs::create_dir_all(&to).expect("mkdir");
        }
        thea_server::files::scan(&store, &config, &library)
            .await
            .expect("scan");
    }
    if let Ok(entries) = std::fs::read_dir(starter().join("addons")) {
        for addon in entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            thea_server::addons::install(&store, &config, &addon, false)
                .await
                .expect("add-on");
        }
    }
    store.close().await;
    config
}

/// Every screen problem the board's check finds, as `screen check` does.
async fn screen_problems(config: &Config) -> BTreeSet<String> {
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("db");
    let known = thea_server::screen_check::Known::read(&store, config).await;
    store.close().await;
    let folder = thea_screen::folder::Folder::new(&config.path(&config.paths.screens));
    let mut out: BTreeSet<String> = thea_server::screen_check::check_all(&folder, known.as_ref())
        .into_iter()
        .flat_map(|c| c.problems.into_iter().map(move |p| format!("{}: {p}", c.name)))
        .collect();
    out.extend(thea_server::screen_check::setup_problems(config));
    out
}

fn options(dir: &Path, now: i64) -> thea_demo::Options {
    thea_demo::Options {
        board: dir.to_path_buf(),
        media: None,
        seed: thea_demo::SEED,
        verbose: false,
        now: Some(now),
    }
}

async fn topic_titles(store: &Store) -> Vec<String> {
    let mut out = Vec::new();
    for f in store.forums().await.expect("forums") {
        for t in store.topics(f.id, 0).await.expect("topics") {
            out.push(format!("{}/{} ({})", f.name, t.title, t.messages));
        }
    }
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_board_filled_with_cloud_nine() {
    let tmp = tempfile::tempdir().expect("dir");
    let dir = tmp.path().join("board");
    let config = init(&dir).await;
    let before = screen_problems(&config).await;
    let now = thea_store::now();
    let counts = thea_demo::run(&options(&dir, now)).await.expect("demo");
    assert!(counts["members"] >= 30, "{counts:?}");

    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("db");
    // The two well-known accounts sign in with the demo's password.
    for (name, admin) in [("Skywatcher", true), ("Visitor", false)] {
        let u = store
            .sign_in(name, thea_demo::people::PASSWORD, "127.0.0.1")
            .await
            .unwrap_or_else(|_| panic!("{name} signs in"));
        assert_eq!(u.admin, admin, "{name}");
        assert!(u.approved && u.visits > 5, "{name}: {u:?}");
    }
    assert_eq!(store.awaiting_approval().await.expect("waiting").len(), 2);

    // Forums, each with topics and threads by many.
    let forums = store.forums().await.expect("forums");
    assert_eq!(forums.len(), 6);
    let visitor = store
        .user_by_username("Visitor")
        .await
        .expect("u")
        .expect("visitor");
    let mut authors = BTreeSet::new();
    for f in &forums {
        let topics = store.topics(f.id, visitor.id).await.expect("topics");
        assert!((8..=40).contains(&topics.len()), "{}: {}", f.name, topics.len());
        assert!(topics.iter().any(|t| t.sticky), "{} has a pinned topic", f.name);
        for t in topics.iter().take(5) {
            for m in store.messages(t.id).await.expect("messages") {
                if let Some(a) = m.author {
                    authors.insert(a);
                }
                if !m.deleted {
                    let doc = thea_rtext::Doc::from_cbor(&m.body).expect("rich text");
                    assert!(thea_rtext::check(&doc).is_ok());
                }
                assert!(m.created_at <= now && m.created_at > now - 200 * 86_400);
            }
        }
    }
    assert!(authors.len() >= 15, "{} writers", authors.len());
    assert!(store.message_count().await.expect("count") > 300);
    let ids: Vec<i64> = forums.iter().map(|f| f.id).collect();
    let unread = store.unread(visitor.id, &ids).await.expect("unread");
    assert!(unread > 0 && unread < store.message_count().await.expect("count"));

    // Files: rated, downloaded, some waiting and priced.
    let mut rated = 0;
    let mut files = 0;
    for l in store.libraries(None).await.expect("libraries") {
        for f in store.files(l.id, true, None).await.expect("files") {
            files += 1;
            assert!(f.uploaded_at <= now);
            if f.ratings > 0 {
                rated += 1;
            }
        }
    }
    assert!(files >= 15, "{files} files");
    assert!(rated >= 8, "{rated} rated");
    assert_eq!(store.pending_files().await.expect("pending").len(), 2);
    assert_eq!(counts["files turned down"], 1);
    assert!(counts["file downloads"] > 50);

    // Chat, reports, mail waiting for keys, credits, activity.
    let lobby = store.room_by_name("lobby").await.expect("room").expect("lobby");
    assert!(lobby.keep_log);
    assert_eq!(store.last_lines(lobby.id, 30).await.expect("lines").len(), 30);
    assert!(counts["chat lines"] >= 200);
    let reported = store.reported().await.expect("reports");
    assert_eq!(reported.len(), 3);
    assert_eq!(reported.iter().filter(|r| r.hidden.is_some()).count(), 1);
    assert!(store.waiting_mail(visitor.id).await.expect("mail").len() >= 3);
    assert!(store.balance(visitor.id).await.expect("balance") > 0);
    let log = store
        .activity(&thea_store::activity::Filter {
            since: now - 200 * 86_400,
            user: None,
            kind: None,
            limit: 0,
            after: 0,
        })
        .await
        .expect("log");
    assert!(log.len() > 1000, "{} entries", log.len());
    if store.addon("poll").await.expect("addon").is_some() {
        assert!(store.addon("poll").await.expect("addon").expect("poll").enabled);
        assert!(counts["poll votes"] > 10);
    }
    store.close().await;

    // The board's own checks are as clean as before, and its documents read.
    assert_eq!(screen_problems(&config).await, before);
    for d in thea_server::documents::check_all(&config.path(&config.paths.documents)).expect("documents") {
        assert_eq!(d.problem, None, "{}", d.name);
    }

    // Once only.
    let again = thea_demo::run(&options(&dir, now)).await.expect_err("twice");
    assert!(again.contains("once"), "{again}");

    // The board starts on it.
    let config = Config::load(&dir.join("thea-server.toml")).expect("config");
    assert_eq!(config.board.admin, "Skywatcher");
    let running = thea_server::start(config, Some(vec!["127.0.0.1:0".parse().expect("addr")]))
        .await
        .expect("the board starts");
    assert!(running.board.store.user_count().await.expect("count") >= 30);

    // The same seed makes the same board.
    let other = tmp.path().join("other");
    let config2 = init(&other).await;
    thea_demo::run(&options(&other, now)).await.expect("demo again");
    let a = Store::open(&dir.join("board.db")).await.expect("db");
    let b = Store::open(&config2.path(&config2.paths.database))
        .await
        .expect("db");
    assert_eq!(topic_titles(&a).await, topic_titles(&b).await);
}
