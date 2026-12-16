//! The admin tool, run as a program.

use std::io::Write;
use std::process::{Command, Stdio};

fn admin(args: &[&str], stdin: &str) -> (bool, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_thea-admin"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin.as_bytes())
        .expect("write");
    let out = child.wait_with_output().expect("wait");
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn help_is_a_command_not_a_word() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    assert!(admin(&["init", b], "").0);
    for args in [
        &["help"][..],
        &["--help"],
        &["--config", b, "help"],
        &["user", "list", "-h"],
    ] {
        let (ok, out) = admin(args, "");
        assert!(ok && out.contains("thea-admin init"), "{args:?}: {out}");
    }
    let (ok, out) = admin(&["--config", b, "profile-field", "add", "pet", "text", "Pet"], "");
    assert!(ok, "{out}");
    let (ok, out) = admin(
        &["--config", b, "profile-field", "set", "pet", "help", "help", "me"],
        "",
    );
    assert!(ok && !out.contains("thea-admin init"), "{out}");
    let (_, out) = admin(&["--config", b, "profile-field", "list"], "");
    assert!(out.contains("help me"), "the help line was set: {out}");
    let (ok, out) = admin(&["--config", b, "broadcast", "help"], "");
    assert!(!out.contains("thea-admin init"), "{ok} {out}");

    // `user field` with no value looks; only "" clears.
    assert!(
        admin(
            &["--config", b, "user", "create", "Ann"],
            "long enough pw\nlong enough pw\n"
        )
        .0
    );
    assert!(admin(&["--config", b, "user", "field", "ann", "pet", "a", "cat"], "").0);
    let (ok, out) = admin(&["--config", b, "user", "field", "ann", "pet"], "");
    assert!(ok && out.contains("Ann's Pet: a cat"), "{out}");
    let (_, out) = admin(&["--config", b, "user", "show", "ann"], "");
    assert!(out.contains("Pet: a cat"), "still there: {out}");
    assert!(admin(&["--config", b, "user", "field", "ann", "pet", ""], "").0);
    let (_, out) = admin(&["--config", b, "user", "field", "ann", "pet"], "");
    assert!(out.contains("Ann has not answered Pet"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "field", "ann", "nope"], "");
    assert!(!ok && out.contains("no profile field"), "{out}");
}

#[test]
fn init_then_users() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b, "--name", "Castle BBS"], "");
    assert!(ok, "{out}");
    for f in [
        "thea-server.toml",
        "board.db",
        "tls/cert.pem",
        "tls/key.pem",
        "screens/sign_in.screen/screen.ron",
    ] {
        assert!(board.join(f).exists(), "{f} missing");
    }
    let (ok, out) = admin(&["init", b], "");
    assert!(!ok && out.contains("not empty"), "{out}");

    let (ok, out) = admin(
        &["--config", b, "user", "create", "Ann", "--sysop"],
        "long enough pw\nlong enough pw\n",
    );
    assert!(ok && out.contains("Made Ann, an admin."), "{out}");
    let (ok, out) = admin(
        &["--config", b, "user", "create", "ann"],
        "long enough pw\nlong enough pw\n",
    );
    assert!(!ok && out.contains("taken"), "{out}");
    let (ok, out) = admin(
        &["--config", b, "user", "password", "ANN"],
        "another one!\nanother one!\n",
    );
    assert!(ok && out.contains("must choose a new password"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "password", "Bob"], "");
    assert!(!ok && out.contains("no member"), "{out}");
    let (ok, out) = admin(&["--config", b, "access"], "");
    assert!(
        ok && out.contains("Open to the internet"),
        "off by default: {out}"
    );
    let (ok, out) = admin(&["--config", b, "access", "local"], "");
    assert!(ok && out.contains("Local network only"), "{out}");
    let (ok, out) = admin(&["--config", b, "access"], "");
    assert!(ok && out.contains("Local network only"), "{out}");
    let (ok, out) = admin(&["--config", b, "access", "internet"], "");
    assert!(ok && out.contains("Open to the internet"), "{out}");
    let (ok, _) = admin(&["--config", b, "access", "sideways"], "");
    assert!(!ok);
    let (ok, out) = admin(&["--config", b, "time-zone"], "");
    assert!(ok && out.contains("server's time zone"), "{out}");
    let (ok, out) = admin(&["--config", b, "time-zone", "Asia/Tokyo"], "");
    assert!(ok && out.contains("now Asia/Tokyo"), "{out}");
    let (ok, out) = admin(&["--config", b, "time-zone"], "");
    assert!(ok && out.contains("is Asia/Tokyo"), "{out}");
    let (ok, out) = admin(&["--config", b, "time-zone", "Mars/Olympus_Mons"], "");
    assert!(!ok && out.contains("not a time zone"), "{out}");
    let (ok, out) = admin(&["--config", b, "time-zone", "server"], "");
    assert!(ok && out.contains("server's time zone"), "{out}");
    // Flags and templates; init made the starter ones.
    let (ok, out) = admin(&["--config", b, "template", "list"], "");
    assert!(
        ok && out.contains("new member") && out.contains("restricted") && out.contains("guest"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "flag", "list"], "");
    assert!(
        ok && out.contains("games") && out.contains("screens may set it"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "user", "flag", "ann", "+Chat", "-games"], "");
    assert!(
        ok && out.contains("Ann now has chat.") && out.contains("does not hold games"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "user", "flag", "ann", "chat"], "");
    assert!(!ok && out.contains("+flag"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "template",
            "create",
            "VIP",
            "--description",
            "paid up",
        ],
        "",
    );
    assert!(ok && out.contains("Made the template VIP"), "{out}");
    let (ok, out) = admin(&["--config", b, "template", "flags", "vip", "vip", "games"], "");
    assert!(ok && out.contains("vip, games"), "{out}");
    let (ok, out) = admin(
        &["--config", b, "template", "allow", "vip", "minutes", "day", "120"],
        "",
    );
    assert!(ok, "{out}");
    let (ok, out) = admin(
        &[
            "--config", b, "template", "allow", "vip", "minutes", "day", "lots",
        ],
        "",
    );
    assert!(!ok && out.contains("such as 30 min"), "{out}");
    let (ok, out) = admin(&["--config", b, "template", "screens", "vip", "on"], "");
    assert!(ok && out.contains("Screens may apply VIP"), "{out}");
    let (ok, out) = admin(&["--config", b, "template", "show", "vip"], "");
    assert!(
        ok && out.contains("minutes per day: 120 minutes  (minutes day)")
            && out.contains("screens may apply it: yes"),
        "{out}"
    );
    let (ok, out) = admin(
        &["--config", b, "user", "template", "ann", "vip", "--minimum"],
        "",
    );
    assert!(ok && out.contains("at least what VIP gives"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "show", "ann"], "");
    assert!(
        ok && out.contains("flags:    admin, chat, games, vip") && !out.contains("allowed"),
        "unlimited beats 120 minutes: {out}"
    );
    // Ann is the only admin: she can't be put on a template without it.
    let (ok, out) = admin(&["--config", b, "user", "template", "ann", "restricted"], "");
    assert!(!ok && out.contains("no admin"), "{out}");
    let (ok, out) = admin(
        &["--config", b, "user", "create", "Sam", "--sysop"],
        "long enough pw\nlong enough pw\n",
    );
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "user", "template", "ann", "restricted"], "");
    assert!(
        ok && out.contains("now on restricted") && out.contains("removed: admin, chat, games, vip"),
        "{out}"
    );
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "flag",
            "define",
            "Trivia",
            "--description",
            "plays trivia",
            "--screen-settable",
        ],
        "",
    );
    assert!(
        ok && out.contains("Defined the flag trivia, which screens may set"),
        "{out}"
    );
    // A change keeps what is not said; `no` turns a switch off (A20).
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "flag",
            "define",
            "trivia",
            "--description",
            "quiz night",
        ],
        "",
    );
    assert!(
        ok && out.contains("Changed the flag trivia, which screens may set"),
        "{out}"
    );
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "flag",
            "define",
            "trivia",
            "--screen-settable",
            "no",
        ],
        "",
    );
    assert!(ok && !out.contains("screens may set"), "{out}");
    let (_, out) = admin(&["--config", b, "flag", "list"], "");
    assert!(out.contains("quiz night"), "{out}");
    let (ok, out) = admin(&["--config", b, "flag", "define", "not"], "");
    assert!(!ok && out.contains("condition language"), "{out}");
    // Joining.
    let (ok, out) = admin(&["--config", b, "join"], "");
    assert!(
        ok && out.contains("Join mode: approval"),
        "the default (D-17): {out}"
    );
    let (ok, out) = admin(&["--config", b, "join", "invite"], "");
    assert!(ok && out.contains("invitation code"), "{out}");
    let (ok, out) = admin(&["--config", b, "join", "sideways"], "");
    assert!(!ok && out.contains("not a join mode"), "{out}");
    let (ok, out) = admin(
        &["--config", b, "invite", "create", "--uses", "3", "--days", "2"],
        "",
    );
    assert!(ok && out.contains("Good for 3 joins, for 2 days"), "{out}");
    let code = out.lines().next().expect("code").to_string();
    assert_eq!(code.len(), 14, "{code}");
    let (ok, out) = admin(&["--config", b, "invite", "list"], "");
    assert!(ok && out.contains("#1  3 uses left, 2 days left"), "{out}");
    let (ok, out) = admin(&["--config", b, "invite", "revoke", "#1"], "");
    assert!(ok && out.contains("no longer be used"), "{out}");
    let (ok, out) = admin(&["--config", b, "invite", "list"], "");
    assert!(ok && out.contains("No invitations"), "{out}");
    let (ok, out) = admin(&["--config", b, "guests", "on"], "");
    assert!(ok && out.contains("Guests are welcome"), "{out}");
    let (ok, out) = admin(&["--config", b, "walled-garden"], "");
    assert!(ok && out.contains("Walled garden: off"), "{out}");
    let (ok, out) = admin(&["--config", b, "walled-garden", "on"], "");
    assert!(
        ok && out.contains("Walled garden: on") && out.contains("never connects out"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "guests"], "");
    assert!(
        ok && out.contains("Guests are welcome") && out.contains("walled garden is on"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "activity", "--kind", "setting"], "");
    assert!(ok && out.contains("walled garden on"), "{out}");
    let (ok, out) = admin(&["--config", b, "walled-garden", "off"], "");
    assert!(ok && out.contains("Walled garden: off"), "{out}");
    let (ok, out) = admin(&["--config", b, "handles", "allow", "Admin"], "");
    assert!(ok && !out.contains("admin,") && out.contains("sysop"), "{out}");
    let (ok, out) = admin(&["--config", b, "handles", "reserve", "The Boss"], "");
    assert!(ok && out.contains("The Boss"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "pending"], "");
    assert!(ok && out.contains("Nobody is waiting"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "approve", "ann"], "");
    assert!(ok && out.contains("already approved"), "{out}");
    let (ok, out) = admin(&["--config", b, "two-step"], "");
    assert!(
        ok && out.contains("Two-step sign-in: none: two-step sign-in is up to each member"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "two-step", "sysops"], "");
    assert!(ok && out.contains("admins must use two-step sign-in"), "{out}");
    let (ok, out) = admin(&["--config", b, "two-step", "sometimes"], "");
    assert!(!ok && out.contains("not none, admins or everyone"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "show", "Ann"], "");
    assert!(ok && out.contains("two-step: off"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "two-step", "Ann", "off"], "");
    assert!(ok && out.contains("already off for Ann"), "{out}");
    let (ok, out) = admin(&["--config", b, "permission"], "");
    assert!(ok && out.contains("admin.users     admin  (default)"), "{out}");
    assert!(out.contains("replace         false  (default)"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "admin.forums",
            "admin or moderator",
        ],
        "",
    );
    assert!(ok && out.contains("admin.forums: admin or moderator"), "{out}");
    let (ok, out) = admin(&["--config", b, "permission", "list"], "");
    assert!(
        ok && out.contains("admin.forums    admin or moderator\n"),
        "{out}"
    );
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "admin.forums",
            "user.username > 5",
        ],
        "",
    );
    assert!(!ok && out.contains("at character"), "{out}");
    let (ok, out) = admin(&["--config", b, "permission", "set", "fly", "true"], "");
    assert!(!ok && out.contains("not a permission"), "{out}");
    let (ok, out) = admin(&["--config", b, "permission", "clear", "admin.forums"], "");
    assert!(ok && out.contains("admin.forums: admin  (default)"), "{out}");
    let (ok, out) = admin(&["--config", b, "locked"], "");
    assert!(ok && out.contains("grayed out"), "{out}");
    let (ok, out) = admin(&["--config", b, "locked", "hide"], "");
    assert!(ok && out.contains("hidden"), "{out}");
    let (ok, _) = admin(&["frobnicate"], "");
    assert!(!ok);
}

#[test]
fn forums_and_their_permissions() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b], "");
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "conference", "list"], "");
    assert!(
        ok && out.contains("main") && out.contains("General"),
        "init makes General: {out}"
    );
    let (ok, out) = admin(
        &["--config", b, "conference", "create", "staff", "Staff room"],
        "",
    );
    assert!(ok && out.contains("OpenForums(forum: \"staff\""), "{out}");
    let (ok, out) = admin(&["--config", b, "conference", "create", "main", "Again"], "");
    assert!(!ok && out.contains("already"), "{out}");
    let (ok, out) = admin(&["--config", b, "conference", "order", "staff", "main"], "");
    assert!(ok && out.contains("staff, main"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "conference",
            "rename",
            "staff",
            "Back office",
            "--description",
            "Admins only",
        ],
        "",
    );
    assert!(ok, "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "read",
            "sysop",
            "--conference",
            "staff",
        ],
        "",
    );
    assert!(ok, "{out}");
    let (ok, out) = admin(
        &["--config", b, "permission", "list", "--conference", "staff"],
        "",
    );
    assert!(ok && out.contains("read") && out.contains("sysop"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "admin.users",
            "true",
            "--conference",
            "staff",
        ],
        "",
    );
    assert!(!ok && out.contains("whole board"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "read",
            "true",
            "--conference",
            "nowhere",
        ],
        "",
    );
    assert!(!ok && out.contains("no forum"), "{out}");
    // A flag nobody defined gets a note (A29).
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "read",
            "flag.nosuch or flag.games",
            "--forum",
            "staff",
        ],
        "",
    );
    assert!(
        ok && out.contains("no flag \"nosuch\"") && !out.contains("\"games\""),
        "{out}"
    );
}

#[test]
fn broadcasts_paging_hours_and_admin_messages() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b], "");
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "paging-hours"], "");
    assert!(ok && out.contains("at any hour"), "{out}");
    let (ok, out) = admin(&["--config", b, "paging-hours", "20:00-2:30"], "");
    assert!(ok && out.contains("from 20:00 to 02:30"), "{out}");
    let (ok, out) = admin(&["--config", b, "paging-hours", "teatime"], "");
    assert!(!ok && out.contains("not chat hours"), "{out}");
    let (ok, out) = admin(&["--config", b, "paging-hours"], "");
    assert!(ok && out.contains("20:00 to 02:30"), "kept: {out}");

    let (ok, out) = admin(&["--config", b, "broadcast", "Back in ten minutes"], "");
    assert!(ok && out.contains("everyone who's online"), "{out}");
    let (ok, out) = admin(&["--config", b, "broadcast", "Hi", "--to", "Nobody"], "");
    assert!(!ok && out.contains("no member called Nobody"), "{out}");
    let (ok, out) = admin(&["--config", b, "broadcast", "  "], "");
    assert!(!ok && out.contains("1 to 500"), "{out}");

    let (ok, out) = admin(&["--config", b, "sysop-messages"], "");
    assert!(ok && out.contains("No messages"), "{out}");
    let (ok, out) = admin(&["--config", b, "sysop-messages", "delete", "4"], "");
    assert!(!ok && out.contains("no message 4"), "{out}");
}

#[test]
fn chat_rooms() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b], "");
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "room"], "");
    assert!(
        ok && out.contains("lobby: Lobby") && out.contains("games: Games room"),
        "init makes both: {out}"
    );
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "room",
            "create",
            "staff",
            "Staff",
            "--topic",
            "Admins only",
        ],
        "",
    );
    assert!(
        ok && out.contains("Chat(\"staff\")") && out.contains("Admins only"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "room", "access", "staff", "admin or"], "");
    assert!(!ok, "a broken expression is refused: {out}");
    let (ok, out) = admin(&["--config", b, "room", "access", "staff", "admin"], "");
    assert!(ok && out.contains("[if admin; no log]"), "{out}");
    let (ok, out) = admin(&["--config", b, "room", "log", "staff", "on"], "");
    assert!(ok && out.contains("keeps a log"), "{out}");
    let (ok, out) = admin(&["--config", b, "room", "access", "staff", "everyone"], "");
    assert!(ok && out.contains("every member"), "{out}");
    let (ok, out) = admin(&["--config", b, "room", "topic", "nowhere", "x"], "");
    assert!(!ok && out.contains("no room called nowhere"), "{out}");
}

#[test]
fn libraries_and_scans() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b], "");
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "library", "list"], "");
    assert!(
        ok && out.contains("main") && out.contains("uploads allowed"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "file", "list", "main"], "");
    assert!(
        ok && out.contains("sunset.png") && out.contains("welcome.txt"),
        "{out}"
    );

    // A second scan adds nothing; changes, odd names and folders are noticed.
    let main = board.join("files/main");
    let (ok, out) = admin(&["--config", b, "library", "scan", "main"], "");
    assert!(ok && out.contains("main: 0 added, 0 changed, 0 missing"), "{out}");
    std::fs::write(main.join("new.txt"), "fresh").expect("write");
    std::fs::write(main.join("bad\u{1}name"), "x").expect("write");
    std::fs::create_dir(main.join("inside")).expect("mkdir");
    // Hidden files are not library files, and not worth a mention.
    std::fs::write(main.join(".hidden.txt"), "x").expect("write");
    std::fs::remove_file(main.join("welcome.txt")).expect("rm");
    let (ok, out) = admin(&["--config", b, "library", "scan"], "");
    assert!(
        ok && out.contains("main: 1 added, 0 changed, 1 missing, 0 back, 2 skipped"),
        "{out}"
    );
    assert!(
        out.contains("control characters") && out.contains("inside: a folder"),
        "{out}"
    );
    let (_, out) = admin(&["--config", b, "file", "list", "main"], "");
    assert!(out.contains("welcome.txt") && out.contains("[missing]"), "{out}");
    let (ok, out) = admin(&["--config", b, "library", "scan", "main"], "");
    assert!(ok && out.contains("main: 0 added, 0 changed, 0 missing"), "{out}");

    let (ok, out) = admin(
        &[
            "--config",
            b,
            "file",
            "set",
            "main",
            "new.txt",
            "--title",
            "Fresh",
            "--description",
            "Some *news*",
        ],
        "",
    );
    assert!(ok, "{out}");
    let (_, out) = admin(&["--config", b, "file", "show", "main", "new.txt"], "");
    assert!(
        out.contains("Fresh") && out.contains("| Some news") && out.contains("5 bytes"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "file", "remove", "main", "new.txt"], "");
    assert!(ok && !main.join("new.txt").exists(), "{out}");

    let (ok, out) = admin(
        &[
            "--config",
            b,
            "library",
            "create",
            "games",
            "Games",
            "--writable",
            "yes",
        ],
        "",
    );
    assert!(ok && board.join("files/games").is_dir(), "{out}");
    let (ok, out) = admin(
        &["--config", b, "library", "set", "games", "--view", "thumbnails"],
        "",
    );
    assert!(ok && out.contains("shown as thumbnails"), "{out}");
    let (ok, out) = admin(
        &["--config", b, "library", "set", "games", "--view", "slideshow"],
        "",
    );
    assert!(!ok && out.contains("details or thumbnails"), "{out}");
    let (_, out) = admin(&["--config", b, "library", "show", "games"], "");
    assert!(out.contains("shown as (--view): thumbnails"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "library",
            "create",
            "x",
            "X",
            "--conference",
            "nope",
        ],
        "",
    );
    assert!(!ok && out.contains("no forum"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "view",
            "admin",
            "--library",
            "games",
        ],
        "",
    );
    assert!(ok, "{out}");
    let (_, out) = admin(&["--config", b, "library", "show", "games"], "");
    assert!(
        out.contains("view          admin") && out.contains("view_new      false"),
        "{out}"
    );
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "permission",
            "set",
            "read",
            "sysop",
            "--library",
            "games",
        ],
        "",
    );
    assert!(!ok && out.contains("forum permission"), "{out}");
    let (ok, out) = admin(&["--config", b, "file", "pending"], "");
    assert!(ok && out.contains("No files are waiting"), "{out}");
    // A folder outside the board is asked about (A22).
    let outside = d.path().join("outside");
    let o = outside.to_str().expect("utf-8");
    let (ok, out) = admin(
        &["--config", b, "library", "create", "far", "Far", "--folder", o],
        "",
    );
    assert!(!ok && out.contains("outside the board folder"), "{out}");
    assert!(!outside.exists(), "nothing made");
    let (ok, out) = admin(
        &[
            "--config", b, "library", "create", "far", "Far", "--folder", o, "--yes",
        ],
        "",
    );
    assert!(ok && outside.is_dir(), "{out}");

    // Moving a library to another forum (the guide test's A1).
    assert!(admin(&["--config", b, "forum", "create", "puzzles", "Puzzles"], "").0);
    let (ok, out) = admin(
        &["--config", b, "library", "set", "games", "--forum", "nosuch"],
        "",
    );
    assert!(!ok && out.contains("no forum called"), "{out}");
    let (ok, out) = admin(
        &["--config", b, "library", "set", "games", "--forum", "puzzles"],
        "",
    );
    assert!(ok && out.contains("in the forum puzzles now"), "{out}");
    let (_, out) = admin(&["--config", b, "library", "show", "games"], "");
    assert!(out.contains("puzzles") || out.contains("Puzzles"), "{out}");

    // A script must say yes (the guide test's A7).
    let (ok, out) = admin(&["--config", b, "library", "remove", "games"], "");
    assert!(!ok && out.contains("Give --yes"), "{out}");
    let (ok, out) = admin(&["--config", b, "library", "remove", "games", "--yes"], "");
    assert!(ok && board.join("files/games").is_dir(), "{out}");
}

#[test]
fn the_activity_log() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    assert!(admin(&["init", b], "").0);
    let (ok, out) = admin(&["--config", b, "activity"], "");
    assert!(ok && out.contains("Nothing in the activity log"), "{out}");

    let pw = "long enough pw\nlong enough pw\n";
    assert!(admin(&["--config", b, "user", "create", "Ann"], pw).0);
    assert!(admin(&["--config", b, "paging-hours", "18:00-23:00"], "").0);
    let (ok, out) = admin(&["--config", b, "activity"], "");
    assert!(ok, "{out}");
    assert!(
        out.contains("new_member") && out.contains("Ann: Ann made (by the admin"),
        "{out}"
    );
    assert!(
        out.contains("setting") && out.contains("chat hours set to 18:00-23:00"),
        "{out}"
    );
    let (_, out) = admin(&["--config", b, "activity", "user", "ann"], "");
    assert!(out.contains("Ann made") && !out.contains("chat hours"), "{out}");
    let (_, out) = admin(&["--config", b, "activity", "--kind", "setting"], "");
    assert!(!out.contains("Ann made") && out.contains("chat hours"), "{out}");
    let (ok, out) = admin(&["--config", b, "activity", "--kind", "lunch"], "");
    assert!(!ok && out.contains("not a kind"), "{out}");

    // Templates and what is done to a member are logged, under the
    // member (A8, A27).
    for args in [
        &["template", "create", "powerful"][..],
        &["template", "flags", "powerful", "admin"],
        &["template", "allow", "powerful", "minutes", "day", "unlimited"],
        &["user", "template", "Ann", "powerful", "--minimum"],
        &["user", "flag", "Ann", "+games"],
    ] {
        let (ok, out) = admin(&[&["--config", b][..], args].concat(), "");
        assert!(ok, "{args:?}: {out}");
    }
    let (_, out) = admin(&["--config", b, "activity", "--kind", "setting"], "");
    for want in [
        "made the template powerful",
        "the template powerful gives admin now (0 members on it)",
        "the template powerful: minutes per day is unlimited",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }
    let (_, out) = admin(&["--config", b, "activity", "user", "ann"], "");
    assert!(
        out.contains("gave Ann at least what powerful gives") && out.contains("gave the flag games to Ann"),
        "{out}"
    );

    // A member waiting for approval (as joining in approval mode leaves
    // one), then approved here.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let store = thea_store::Store::open(&board.join("board.db"))
                .await
                .expect("open");
            let u = store
                .create_user("Cal", "long enough pw", false)
                .await
                .expect("user");
            store.set_awaiting_approval(u.id, true).await.expect("waiting");
        });
    assert!(admin(&["--config", b, "user", "approve", "cal"], "").0);
    let (_, out) = admin(&["--config", b, "activity", "--kind", "approved"], "");
    assert!(out.contains("Cal: Cal approved, now on"), "{out}");

    let (ok, out) = admin(&["--config", b, "activity", "keep", "login,setting"], "");
    assert!(ok && out.contains("sign_in, setting"), "{out}");
    let (_, out) = admin(&["--config", b, "activity", "kinds"], "");
    assert!(
        out.contains("kept    sign_in") && out.contains("not kept new_member"),
        "{out}"
    );
    assert!(admin(&["--config", b, "user", "create", "Bob"], pw).0);
    let (_, out) = admin(&["--config", b, "activity", "--kind", "new_user"], "");
    assert!(!out.contains("Bob"), "a kind switched off is not written: {out}");
    assert!(admin(&["--config", b, "activity", "keep", "all"], "").0);
    let (_, out) = admin(&["--config", b, "activity", "kinds"], "");
    assert!(!out.contains("not kept"), "{out}");
}

#[test]
fn amounts_with_units_end_dates_and_the_waiting_room() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    assert!(admin(&["init", b], "").0);
    let pw = "long enough pw\nlong enough pw\n";
    assert!(admin(&["--config", b, "user", "create", "Ann"], pw).0);
    assert!(admin(&["--config", b, "template", "create", "Short"], "").0);

    let (ok, out) = admin(
        &[
            "--config", b, "template", "allow", "Short", "minutes", "day", "1.5 h",
        ],
        "",
    );
    assert!(ok && out.contains("minutes per day is 90 minutes"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "template",
            "allow",
            "Short",
            "download_bytes",
            "week",
            "5 MB",
        ],
        "",
    );
    assert!(ok && out.contains("is 5.0 MB"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "template",
            "allow",
            "Short",
            "ratio_bytes",
            "ever",
            "3:1",
        ],
        "",
    );
    assert!(ok && out.contains("is 3:1"), "{out}");
    let (ok, out) = admin(
        &[
            "--config", b, "template", "allow", "Short", "minutes", "day", "5 MB",
        ],
        "",
    );
    assert!(!ok && out.contains("30 min"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "template",
            "allow",
            "Short",
            "ratio_files",
            "day",
            "2",
        ],
        "",
    );
    assert!(!ok && out.contains("ever"), "{out}");

    assert!(admin(&["--config", b, "user", "template", "Ann", "Short"], "").0);
    let (_, out) = admin(&["--config", b, "user", "show", "Ann"], "");
    assert!(
        out.contains("minutes per day: 90 minutes allowed, 0 minutes used, 90 minutes left"),
        "{out}"
    );
    assert!(
        out.contains("bytes downloaded per week: 5.0 MB allowed, 0 bytes used, 5.0 MB left"),
        "{out}"
    );
    assert!(out.contains("download ratio (bytes): 3:1"), "{out}");

    let (ok, out) = admin(&["--config", b, "user", "expires", "Ann", "2030-06-30"], "");
    assert!(ok && out.contains("works through 2030-06-30"), "{out}");
    let (_, out) = admin(&["--config", b, "user", "show", "Ann"], "");
    assert!(
        out.contains("last day: 2030-06-30\n"),
        "the day itself, not the midnight after: {out}"
    );
    let (ok, out) = admin(&["--config", b, "user", "expires", "Ann", "June"], "");
    assert!(!ok && out.contains("not a date"), "{out}");
    assert!(admin(&["--config", b, "user", "expires", "Ann", "never"], "").0);
    let (_, out) = admin(&["--config", b, "user", "show", "Ann"], "");
    assert!(!out.contains("last day:"), "{out}");

    let (_, out) = admin(&["--config", b, "expired"], "");
    assert!(out.contains("carry on"), "{out}");
    let (ok, out) = admin(&["--config", b, "expired", "short"], "");
    assert!(ok && out.contains("template Short"), "{out}");
    let (_, out) = admin(&["--config", b, "expired", "refuse"], "");
    assert!(out.contains("refused at sign-in"), "{out}");
    let (ok, out) = admin(&["--config", b, "expired", "Nonesuch"], "");
    assert!(!ok, "{out}");

    let (ok, out) = admin(&["--config", b, "user", "list"], "");
    assert!(
        ok && out.contains("Ann") && out.contains("Short") && out.contains("never visited"),
        "{out}"
    );
    let (_, out) = admin(&["--config", b, "user", "list", "zz"], "");
    assert!(out.contains("No members match"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "wait", "ann"], "");
    assert!(ok && out.contains("waiting room"), "{out}");
    let (_, out) = admin(&["--config", b, "user", "pending"], "");
    assert!(out.contains("Ann"), "{out}");
}

#[test]
fn credits_prices_and_starting_balances() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    assert!(admin(&["init", b], "").0);
    let pw = "long enough pw\nlong enough pw\n";
    assert!(admin(&["--config", b, "user", "create", "Ann"], pw).0);

    let (ok, out) = admin(
        &[
            "--config",
            b,
            "credits",
            "give",
            "ann",
            "30",
            "--reason",
            "contest prize",
        ],
        "",
    );
    assert!(ok && out.contains("Ann now has 30 credits"), "{out}");
    let (ok, out) = admin(&["--config", b, "credits", "take", "ann", "50"], "");
    assert!(
        ok && out.contains("Ann now has 0 credits"),
        "never below 0: {out}"
    );
    assert!(out.contains("Ann had only 30 credits"), "{out}");
    let (_, out) = admin(&["--config", b, "activity", "--kind", "credit"], "");
    assert!(
        out.contains("took 30 credits from Ann") && !out.contains("took 50"),
        "the log says what was really taken: {out}"
    );
    assert!(admin(&["--config", b, "guests", "on"], "").0);
    assert!(admin(&["--config", b, "user", "flag", "ann", "+Chat"], "").0);
    let (_, out) = admin(&["--config", b, "activity", "--kind", "setting"], "");
    assert!(
        out.contains("guests on") && out.contains("gave the flag chat to Ann"),
        "{out}"
    );
    let (_, out) = admin(&["--config", b, "credits", "ann"], "");
    assert!(
        out.contains("Ann has 0 credits")
            && out.contains("+30  given    contest prize")
            && out.contains("-30  taken"),
        "{out}"
    );
    let (_, out) = admin(&["--config", b, "user", "show", "ann"], "");
    assert!(out.contains("credits:  0"), "{out}");
    let (ok, out) = admin(&["--config", b, "credits", "give", "ann", "-5"], "");
    assert!(!ok && out.contains("whole number"), "{out}");

    assert!(admin(&["--config", b, "template", "create", "Rich"], "").0);
    let (ok, out) = admin(&["--config", b, "template", "balance", "rich", "100"], "");
    assert!(ok && out.contains("start with 100 credits"), "{out}");
    let (_, out) = admin(&["--config", b, "template", "show", "rich"], "");
    assert!(out.contains("starting balance: 100 credits"), "{out}");

    // A waiting member approved onto a template with a starting balance.
    assert!(admin(&["--config", b, "join", "approval"], "").0);
    assert!(admin(&["--config", b, "user", "create", "Cal"], pw).0);
    assert!(admin(&["--config", b, "user", "wait", "cal"], "").0);
    // The joining template, chosen with a command (A13).
    let (ok, out) = admin(&["--config", b, "join", "template"], "");
    assert!(ok && out.contains("template new member"), "{out}");
    let (ok, out) = admin(&["--config", b, "join", "template", "rich"], "");
    assert!(ok && out.contains("template Rich"), "{out}");
    // Names and amounts with spaces need no quotes at the end (A11).
    let (ok, out) = admin(&["--config", b, "template", "show", "new", "member"], "");
    assert!(ok && out.starts_with("new member"), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "template",
            "allow",
            "rich",
            "ratio_free_bytes",
            "ever",
            "10",
            "MB",
        ],
        "",
    );
    assert!(ok && out.contains("10.0 MB"), "{out}");
    let (ok, out) = admin(&["--config", b, "template", "remove", "rich", "--yes"], "");
    assert!(!ok && out.contains("join template"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "approve", "cal"], "");
    assert!(ok && out.contains("They start with 100 credits"), "{out}");

    let (ok, out) = admin(&["--config", b, "library", "price", "main", "5"], "");
    assert!(ok && out.contains("costs 5 credits"), "{out}");
}

#[test]
fn backup_list_and_restore() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b], "");
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "backup", "list"], "");
    assert!(ok && out.contains("No backups"), "{out}");
    let (ok, out) = admin(&["--config", b, "backup"], "");
    assert!(ok && out.contains("Backed up to"), "{out}");
    let elsewhere = d.path().join("elsewhere");
    let e = elsewhere.to_str().expect("utf-8");
    let (ok, out) = admin(&["--config", b, "backup", "--folder", e, "--library-files"], "");
    assert!(ok && out.contains("elsewhere"), "{out}");
    let (ok, out) = admin(&["--config", b, "backup", "list", "--folder", e], "");
    assert!(ok && out.contains("with library files"), "{out}");
    let file = std::fs::read_dir(&elsewhere)
        .expect("dir")
        .next()
        .expect("a backup")
        .expect("entry")
        .path();
    let (ok, out) = admin(&["--config", b, "restore", file.to_str().expect("utf-8")], "");
    assert!(ok && out.contains("before-restore-"), "{out}");
    let (ok, out) = admin(&["--config", b, "restore", "/nonexistent.zip"], "");
    assert!(!ok, "{out}");
}

#[test]
fn removing_a_member() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b], "");
    assert!(ok, "{out}");
    let pw = "a good password\na good password\n";
    for (who, is_admin) in [("Sam", true), ("Ann", false)] {
        let mut args = vec!["--config", b, "user", "create", who];
        if is_admin {
            args.push("--sysop");
        }
        let (ok, out) = admin(&args, pw);
        assert!(ok, "{out}");
    }
    let (ok, out) = admin(&["--config", b, "user", "remove", "Sam"], "");
    assert!(!ok && out.contains("only admin"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "remove", "Ann"], "");
    assert!(!ok && out.contains("--yes"), "a script must say yes: {out}");
    let (ok, out) = admin(&["--config", b, "user", "remove", "Ann", "--yes"], "");
    assert!(ok && out.starts_with("Removed Ann."), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "remove", "Ann", "--yes"], "");
    assert!(!ok && out.contains("no member called"), "{out}");
    let (_, out) = admin(&["--config", b, "handles"], "");
    assert!(out.contains("Held after removals: ann (until "), "{out}");
    let (ok, out) = admin(&["--config", b, "handles", "allow", "Ann"], "");
    assert!(ok && out.contains("anyone may join with it now"), "{out}");
    let (_, out) = admin(&["--config", b, "handles"], "");
    assert!(!out.contains("Held after removals"), "{out}");
    let (ok, out) = admin(&["--config", b, "user", "create", "Ann"], pw);
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "user", "remove", "Ann", "--erase"], "");
    assert!(!ok && out.contains("--yes"), "a script must say yes: {out}");
    let (ok, out) = admin(&["--config", b, "user", "remove", "Ann", "--erase", "--yes"], "");
    assert!(ok && out.contains("erased what they wrote"), "{out}");

    // Making a held username is allowed, but said (the guide test's A18).
    let (ok, out) = admin(&["--config", b, "user", "create", "Ann"], pw);
    assert!(ok && out.contains("removed in the last 90 days"), "{out}");
    let (_, out) = admin(&["--config", b, "handles"], "");
    assert!(!out.contains("Held after removals"), "taken now: {out}");
    let (ok, out) = admin(&["--config", b, "user", "create", "sysop"], pw);
    assert!(ok && out.contains("reserved username"), "{out}");

    // A profile field someone answered asks first (A7).
    assert!(
        admin(
            &["--config", b, "profile-field", "add", "age", "number", "Age"],
            ""
        )
        .0
    );
    assert!(admin(&["--config", b, "user", "field", "Ann", "age", "40"], "").0);
    let (ok, out) = admin(&["--config", b, "profile-field", "remove", "age"], "");
    assert!(!ok && out.contains("1 member's answer"), "{out}");
    let (ok, out) = admin(&["--config", b, "profile-field", "remove", "age", "--yes"], "");
    assert!(ok, "{out}");
}

#[test]
fn scheduled_jobs() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    let (ok, out) = admin(&["init", b], "");
    assert!(ok, "{out}");
    let (ok, out) = admin(&["--config", b, "job", "list"], "");
    assert!(
        ok && out.contains("activity-log") && out.contains("not run yet"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "job", "off", "records"], "");
    assert!(ok && out.contains("The job records is off."), "{out}");
    let (ok, out) = admin(
        &[
            "--config",
            b,
            "job",
            "at",
            "attachments",
            "weekly",
            "on",
            "Sunday",
            "at",
            "04:00",
        ],
        "",
    );
    assert!(ok && out.contains("runs weekly on Sunday at 04:00"), "{out}");
    let (ok, out) = admin(
        &["--config", b, "job", "at", "attachments", "now", "and", "then"],
        "",
    );
    assert!(!ok && out.contains("Write it like"), "{out}");
    // Jobs run only inside the running board: refused while it's stopped,
    // asked of it while it runs (here, the board's lock held as it would be).
    let (ok, out) = admin(&["--config", b, "job", "run", "records"], "");
    assert!(!ok && out.contains("isn't running"), "{out}");
    {
        let _running = thea_server::lock::hold(std::path::Path::new(b)).expect("lock");
        let (ok, out) = admin(&["--config", b, "job", "run", "records"], "");
        assert!(ok && out.contains("Asked the board to run it"), "{out}");
    }
    let (ok, out) = admin(&["--config", b, "job", "list"], "");
    assert!(ok && out.contains("off (daily at 03:40)"), "{out}");
    let (ok, out) = admin(&["--config", b, "job", "run", "nothing"], "");
    assert!(!ok && out.contains("the jobs are"), "{out}");
    let (ok, out) = admin(&["--config", b, "activity", "days", "30"], "");
    assert!(ok && out.contains("30 days"), "{out}");
    let (ok, out) = admin(&["--config", b, "activity", "days"], "");
    assert!(ok && out.contains("keeps entries for 30 days"), "{out}");
    let (ok, out) = admin(&["--config", b, "activity", "days", "0"], "");
    assert!(!ok, "{out}");
}

#[test]
fn forums_rooms_templates_and_flags_can_be_removed() {
    let d = tempfile::tempdir().expect("dir");
    let board = d.path().join("board");
    let b = board.to_str().expect("utf-8");
    assert!(admin(&["init", b], "").0);
    let pw = "long enough pw\nlong enough pw\n";
    assert!(admin(&["--config", b, "user", "create", "Ann"], pw).0);

    // A forum with libraries stays until they are moved or removed.
    let (ok, out) = admin(&["--config", b, "forum", "remove", "main"], "");
    assert!(!ok && out.contains("2 file libraries"), "{out}");
    assert!(admin(&["--config", b, "forum", "create", "talk", "Talk"], "").0);
    let (ok, out) = admin(&["--config", b, "forum", "remove", "talk"], "");
    assert!(ok && out.contains("Removed the forum talk."), "{out}");
    let (_, out) = admin(&["--config", b, "forum", "list"], "");
    assert!(!out.contains("talk"), "{out}");

    let (ok, out) = admin(&["--config", b, "room", "remove", "games"], "");
    assert!(
        !ok && out.contains("put out") && out.contains("Give --yes"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "room", "remove", "games", "--yes"], "");
    assert!(ok && out.contains("Removed the chat room games"), "{out}");
    let (_, out) = admin(&["--config", b, "room", "list"], "");
    assert!(out.contains("lobby") && !out.contains("games:"), "{out}");

    // The board's own templates stay.
    for t in ["guest", "new member", "restricted"] {
        let (ok, out) = admin(&["--config", b, "template", "remove", t], "");
        assert!(
            !ok && out.contains(&format!("The template {t} is the one")),
            "{out}"
        );
    }
    assert!(admin(&["--config", b, "template", "create", "vip"], "").0);
    assert!(admin(&["--config", b, "template", "flags", "vip", "games"], "").0);
    assert!(admin(&["--config", b, "user", "template", "Ann", "vip"], "").0);
    let (ok, out) = admin(&["--config", b, "template", "remove", "vip"], "");
    assert!(
        !ok && out.contains("1 member on it loses") && out.contains("--yes"),
        "{out}"
    );
    let (ok, out) = admin(&["--config", b, "template", "remove", "vip", "--yes"], "");
    assert!(ok && out.contains("1 member on it no longer has"), "{out}");

    assert!(admin(&["--config", b, "user", "flag", "Ann", "+games"], "").0);
    let (ok, out) = admin(&["--config", b, "flag", "remove", "games"], "");
    assert!(!ok && out.contains("1 member and 0 templates have it"), "{out}");
    let (ok, out) = admin(&["--config", b, "flag", "remove", "games", "--yes"], "");
    assert!(ok && out.contains("from 1 member and 0 templates"), "{out}");
    let (_, out) = admin(&["--config", b, "flag", "list"], "");
    assert!(!out.contains("games"), "{out}");
    let (ok, out) = admin(&["--config", b, "flag", "remove", "admin", "--yes"], "");
    assert!(!ok && out.contains("cannot be removed"), "{out}");
}
