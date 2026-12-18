//! Backups (M6 step 6.5): one file back, the board as it was restored, and
//! nothing deleted on the way.

use std::fs;
use std::path::Path;
use thea_server::backup::{self, BACKUPS_DIR};
use thea_server::config::Config;
use thea_server::lock;
use thea_store::Store;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(path, text).expect("write");
}

fn names(file: &Path) -> Vec<String> {
    let f = fs::File::open(file).expect("open");
    let zip = zip::ZipArchive::new(f).expect("zip");
    zip.file_names().map(|n| n.expect("name").into_owned()).collect()
}

#[tokio::test]
async fn backs_up_and_restores_a_board() {
    let dir = tempfile::tempdir().expect("dir");
    let d = dir.path();
    write(&d.join("thea-server.toml"), "[board]\nname = \"Test Board\"\n");
    write(&d.join("screens/welcome.txt"), "hello");
    write(&d.join("keys/secret.key"), "secret");
    write(&d.join("files/main/game.zip"), "a big file");
    write(&d.join("files/.media/thumb.png"), "a thumbnail");
    write(&d.join("before-restore-old/stale.txt"), "left from before");
    let config = Config::load(&d.join("thea-server.toml")).expect("config");
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("open");
    store
        .create_user("Ann", "a good password", true)
        .await
        .expect("ann");
    let general = store.create_forum("general", "General").await.expect("conf");
    store
        .create_library(general.id, "main", "Main", "files/main", true)
        .await
        .expect("library");

    let made = backup::back_up(&store, &config, None, false)
        .await
        .expect("backup");
    assert!(made.file.starts_with(d.join(BACKUPS_DIR)));
    assert_eq!(made.manifest.board, "Test Board");
    assert!(!made.manifest.library_files);
    let inside = names(&made.file);
    for want in [
        "backup.json",
        "database.db",
        "board/thea-server.toml",
        "board/screens/welcome.txt",
    ] {
        assert!(inside.iter().any(|n| n == want), "{want} missing from {inside:?}");
    }
    for never in [
        "board/keys/secret.key",
        "board/board.db",
        "board/files/main/game.zip",
        "board/thea-server.lock",
    ] {
        assert!(!inside.iter().any(|n| n == never), "{never} is in {inside:?}");
    }
    assert!(
        !inside
            .iter()
            .any(|n| n.starts_with("board/backups") || n.starts_with("board/before-restore"))
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&made.file).expect("meta").permissions().mode();
        assert_eq!(mode & 0o077, 0, "a backup holds secrets: owner only");
    }
    let with = backup::back_up(&store, &config, None, true)
        .await
        .expect("with files");
    assert!(names(&with.file).iter().any(|n| n == "board/files/main/game.zip"));
    fs::remove_file(&with.file).expect("remove");
    assert_eq!(backup::list(&d.join(BACKUPS_DIR)).len(), 1);

    // Life goes on: a member joins, a screen changes, a screen is added.
    store
        .create_user("Bob", "another good password", false)
        .await
        .expect("bob");
    write(&d.join("screens/welcome.txt"), "changed");
    write(&d.join("screens/new.txt"), "new");
    write(&d.join("keys/secret.key"), "the key now");
    write(&d.join("files/newlib/song.ogg"), "a library made since");

    // Not while the board runs.
    let running = lock::hold(d).expect("lock");
    let refused = backup::restore(&made.file, d).expect_err("refused");
    assert!(refused.contains("in use"), "{refused}");
    drop(running);

    store.close().await;
    let restored = backup::restore(&made.file, d).expect("restore");
    assert_eq!(restored.manifest, made.manifest);
    assert_eq!(
        fs::read_to_string(d.join("screens/welcome.txt")).expect("read"),
        "hello"
    );
    assert!(!d.join("screens/new.txt").exists());
    // The two-step key is never in a backup: the board keeps its own.
    assert_eq!(
        fs::read_to_string(d.join("keys/secret.key")).expect("read"),
        "the key now"
    );
    assert!(made.manifest.left_out.iter().any(|l| l.contains("two-step key")));
    // Library files were not in the backup, and are not touched, nor is
    // a library folder made since (the security test's S17).
    assert_eq!(
        fs::read_to_string(d.join("files/main/game.zip")).expect("read"),
        "a big file"
    );
    assert_eq!(
        fs::read_to_string(d.join("files/newlib/song.ogg")).expect("read"),
        "a library made since"
    );
    assert!(d.join("files/.media/thumb.png").exists());
    // What was replaced is set aside, not deleted.
    let aside = &restored.aside;
    assert_eq!(
        fs::read_to_string(aside.join("screens/welcome.txt")).expect("read"),
        "changed"
    );
    assert!(aside.join("screens/new.txt").exists());
    assert!(aside.join("board.db").exists());
    assert!(d.join("before-restore-old/stale.txt").exists());
    // A second restore at once (an undo right after another) sets its
    // own aside, not one into the first's.
    let again = backup::restore(&made.file, d).expect("restore again");
    assert_ne!(again.aside, restored.aside);
    assert!(aside.join("board.db").exists() && again.aside.join("board.db").exists());
    assert!(!fs::read_dir(d).expect("dir").any(|e| {
        e.expect("entry")
            .file_name()
            .to_string_lossy()
            .starts_with(".restoring-")
    }));

    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("reopen");
    assert!(store.user_by_username("Ann").await.expect("ann").is_some());
    assert!(store.user_by_username("Bob").await.expect("bob").is_none());
    assert_eq!(store.libraries(None).await.expect("libs").len(), 1);
    store.close().await;
}

#[test]
fn refuses_what_is_not_a_backup() {
    let dir = tempfile::tempdir().expect("dir");
    let file = dir.path().join("x.zip");
    fs::write(&file, "not a zip").expect("write");
    assert!(
        backup::check(&file)
            .expect_err("no")
            .contains("not even a zip file")
    );
    let f = fs::File::create(&file).expect("create");
    let mut zip = zip::ZipWriter::new(f);
    zip.start_file("../evil.txt", zip::write::SimpleFileOptions::default())
        .expect("start");
    zip.finish().expect("finish");
    assert!(
        backup::check(&file)
            .expect_err("no")
            .contains("not a TheaBBS backup")
    );
    let board = dir.path().join("board");
    fs::create_dir_all(&board).expect("dir");
    assert!(backup::restore(&file, &board).is_err());
    assert!(!dir.path().join("evil.txt").exists());
}

#[tokio::test]
async fn a_backup_with_a_damaged_database_is_refused_and_nothing_changes() {
    let dir = tempfile::tempdir().expect("dir");
    let d = dir.path();
    write(&d.join("thea-server.toml"), "[board]\nname = \"Test Board\"\n");
    let config = Config::load(&d.join("thea-server.toml")).expect("config");
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("open");
    store
        .create_user("Ann", "a good password", true)
        .await
        .expect("ann");
    let made = backup::back_up(&store, &config, None, false)
        .await
        .expect("backup");
    store.close().await;

    // The same backup, with garbage for its database.
    let bad = d.join("bad.zip");
    {
        let mut from = zip::ZipArchive::new(fs::File::open(&made.file).expect("open")).expect("zip");
        let mut to = zip::ZipWriter::new(fs::File::create(&bad).expect("create"));
        for i in 0..from.len() {
            let entry = from.by_index_raw(i).expect("entry");
            if entry.name().expect("name") != "database.db" {
                to.raw_copy_file(entry).expect("copy");
            }
        }
        to.start_file("database.db", zip::write::SimpleFileOptions::default())
            .expect("start");
        std::io::Write::write_all(&mut to, &[0x5a; 2200]).expect("garbage");
        to.finish().expect("finish");
    }
    let e = backup::restore(&bad, d).expect_err("refused");
    assert!(e.contains("damaged"), "{e}");
    assert!(!fs::read_dir(d).expect("dir").any(|e| {
        e.expect("entry")
            .file_name()
            .to_string_lossy()
            .starts_with("before-restore-")
    }));
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("the board's own database is untouched");
    assert!(store.user_by_username("Ann").await.expect("ann").is_some());
    store.close().await;
}

#[tokio::test]
async fn the_scheduled_backup_keeps_the_newest_and_never_a_hand_made_one() {
    let dir = tempfile::tempdir().expect("dir");
    let d = dir.path();
    write(&d.join("thea-server.toml"), "[board]\nname = \"Test Board\"\n");
    let config = Config::load(&d.join("thea-server.toml")).expect("config");
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("open");
    let now = thea_store::now();

    // At first: daily at 04:00, on, keeping 7 in the board's backups folder.
    thea_server::scheduler::ensure(&store, now).await;
    let job = store.job("backup").await.expect("job").expect("a row");
    assert!(job.enabled);
    assert_eq!(job.timetable.to_string(), "daily at 04:00");
    let s = backup::schedule(&store).await.expect("schedule");
    assert_eq!((s.keep, s.library_files, s.folder.as_str()), (7, false, ""));

    let by_hand = backup::back_up(&store, &config, None, false)
        .await
        .expect("by hand");
    backup::set_keep(&store, 2).await.expect("keep");
    assert!(backup::set_keep(&store, 0).await.is_err());
    backup::set_folder(&store, "nightly").await.expect("folder");
    let mut said = Vec::new();
    for _ in 0..3 {
        said.push(
            thea_server::scheduler::run_job(&store, &config, "backup", now)
                .await
                .expect("run"),
        );
    }
    assert!(said[0].starts_with("Made theabbs-auto-"), "{said:?}");
    assert!(said[2].ends_with("Deleted 1 older one."), "{said:?}");
    let nightly = backup::list(&d.join("nightly"));
    assert_eq!(nightly.len(), 2, "the newest two are kept");
    let made: Vec<String> = said
        .iter()
        .map(|s| s["Made ".len()..s.find(" (").expect("size")].to_string())
        .collect();
    let kept: Vec<String> = nightly
        .iter()
        .map(|f| f.file.file_name().expect("name").to_string_lossy().into_owned())
        .collect();
    assert_eq!(kept, vec![made[2].clone(), made[1].clone()], "newest first");
    assert!(by_hand.file.exists(), "a backup made by hand stays");
    let again = backup::back_up(&store, &config, None, false)
        .await
        .expect("by hand again");
    assert!(
        !names(&again.file).iter().any(|n| n.starts_with("board/nightly")),
        "a backup made by hand leaves the scheduled ones out"
    );
    fs::remove_file(&again.file).expect("tidy");

    // In the same folder as hand-made ones, those are never counted.
    backup::set_folder(&store, "").await.expect("folder");
    backup::set_keep(&store, 1).await.expect("keep");
    for _ in 0..2 {
        thea_server::scheduler::run_job(&store, &config, "backup", now)
            .await
            .expect("run");
    }
    let here = backup::list(&d.join(BACKUPS_DIR));
    assert_eq!(here.len(), 2, "{here:?}");
    assert!(by_hand.file.exists());
    let job = store.job("backup").await.expect("job").expect("a row");
    assert!(job.last_ok);
    assert!(job.last_text.starts_with("Made "), "{}", job.last_text);
}

#[tokio::test]
async fn two_backups_at_once_each_get_a_file() {
    let dir = tempfile::tempdir().expect("dir");
    let d = dir.path();
    write(&d.join("thea-server.toml"), "[board]\nname = \"Test Board\"\n");
    let config = Config::load(&d.join("thea-server.toml")).expect("config");
    let store = Store::open(&config.path(&config.paths.database))
        .await
        .expect("open");
    // The guide test's A9: the second failed with a raw database error.
    let (a, b) = tokio::join!(
        backup::back_up(&store, &config, None, false),
        backup::back_up(&store, &config, None, false)
    );
    let (a, b) = (a.expect("first"), b.expect("second"));
    assert_ne!(a.file, b.file);
    assert_eq!(backup::list(&d.join(BACKUPS_DIR)).len(), 2);
    let left: Vec<String> = fs::read_dir(d.join(BACKUPS_DIR))
        .expect("dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|n| !n.ends_with(".zip"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    store.close().await;
}
