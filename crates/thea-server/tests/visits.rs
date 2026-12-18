//! Calls to an in-process server over real TLS, with a headless terminal
//! (plan-m2.md §2.3 "done when").

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;
use thea_net::{Connection, connect};
use thea_proto::bookmarks::{BookmarkAsk, Place};
use thea_proto::files::{FileAsk, FileInfo, FileNews, LibraryInfo};
use thea_proto::msg::{CONTROL, FieldValue, Nav, PROTOCOL, Patch, SCREEN, ScreenHash, ToServer, ToTerminal};
use thea_proto::transfer::{TransferAsk, TransferNews};
use thea_screen::resolve::{RItem, RKey, ResolvedScreen};
use thea_server::config::Config;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

const WAIT: Duration = Duration::from_secs(10);

/// A board in a temp folder with a copy of the starter screens.
struct TestBoard {
    _dir: tempfile::TempDir,
    port: u16,
    running: thea_server::Running,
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

async fn board() -> TestBoard {
    board_with(|_| {}).await
}

/// A board whose settings `change` adjusts first.
async fn board_with(change: impl FnOnce(&mut Config)) -> TestBoard {
    let dir = tempfile::tempdir().expect("dir");
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/screens");
    copy_dir(&starter, &dir.path().join("screens"));
    copy_dir(
        &starter.with_file_name("documents"),
        &dir.path().join("documents"),
    );
    let path = dir.path().join("thea-server.toml");
    std::fs::write(&path, thea_server::config::template("Test Board")).expect("write");
    let mut config = Config::load(&path).expect("config");
    change(&mut config);
    let running = thea_server::start(config, Some(vec!["127.0.0.1:0".parse().expect("addr")]))
        .await
        .expect("start");
    let port = running.addresses[0].port();
    thea_server::starter::seed(&running.board.store)
        .await
        .expect("seed");
    running
        .board
        .store
        .create_user("Night Owl", "correct horse battery", true)
        .await
        .expect("user");
    TestBoard {
        _dir: dir,
        port,
        running,
    }
}

/// A terminal without a window.
struct Term {
    conn: Connection<TlsStream<TcpStream>>,
    screens: HashMap<ScreenHash, ResolvedScreen>,
    hash: Option<ScreenHash>,
    /// Field values the server sent back with the last screen.
    values: Vec<(u32, FieldValue)>,
    dialogs: Vec<String>,
    /// Screens shown in slot windows (add-ons), by channel.
    slots: HashMap<u32, (ScreenHash, ResolvedScreen)>,
}

impl Term {
    async fn dial(port: u16, token: Option<String>, resume: Option<String>) -> (Term, ToTerminal) {
        Term::dial_as(port, token, resume, PROTOCOL).await
    }

    /// Calls as a terminal of protocol `protocol` (an older one, say).
    async fn dial_as(
        port: u16,
        token: Option<String>,
        resume: Option<String>,
        protocol: (u16, u16),
    ) -> (Term, ToTerminal) {
        let d = connect("localhost", port, None)
            .await
            .map_err(|e| e.0)
            .expect("connect");
        let mut t = Term {
            conn: d.connection,
            screens: HashMap::new(),
            hash: None,
            values: Vec::new(),
            dialogs: Vec::new(),
            slots: HashMap::new(),
        };
        let hello = ToServer::Hello {
            protocol,
            terminal: "test 0.1.0".into(),
            os: "linux".into(),
            languages: vec!["en".into()],
            window: (1920, 1080),
            scale: 1.0,
            token,
            resume,
        };
        t.conn.send(CONTROL, &hello, false).await.expect("hello");
        let welcome = t.next().await;
        (t, welcome)
    }

    async fn next(&mut self) -> ToTerminal {
        let (ch, bytes) = tokio::time::timeout(WAIT, self.conn.recv())
            .await
            .expect("timed out")
            .expect("recv")
            .expect("closed");
        let m: ToTerminal = thea_proto::decode(&bytes).expect("decode");
        match &m {
            ToTerminal::ShowScreen { hash, screen } if ch != SCREEN => {
                self.slots.insert(ch, (*hash, (**screen).clone()));
            }
            ToTerminal::ShowScreen { hash, screen } => {
                self.screens.insert(*hash, (**screen).clone());
                self.hash = Some(*hash);
                self.values.clear();
            }
            ToTerminal::ShowCached { hash } => {
                assert!(
                    self.screens.contains_key(hash),
                    "ShowCached for a screen never sent"
                );
                self.hash = Some(*hash);
                self.values.clear();
            }
            ToTerminal::PatchScreen { patches, .. } => {
                for p in patches {
                    if let Patch::Value { control, value } = p {
                        self.values.push((*control, value.clone()));
                    }
                }
            }
            ToTerminal::Dialog { kind, .. } => self.dialogs.push(format!("{kind:?}")),
            _ => {}
        }
        m
    }

    /// Reads until a screen is on display; returns its title.
    async fn screen(&mut self) -> String {
        loop {
            match self.next().await {
                ToTerminal::ShowScreen { .. } | ToTerminal::ShowCached { .. } => {
                    return self.shown().title.clone();
                }
                ToTerminal::Bye { reason } => panic!("bye: {reason}"),
                _ => {}
            }
        }
    }

    fn shown(&self) -> &ResolvedScreen {
        &self.screens[&self.hash.expect("a screen")]
    }

    fn texts(&self) -> Vec<String> {
        self.shown()
            .items
            .iter()
            .filter_map(|i| match i {
                RItem::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn has_button(&self, key: &str) -> bool {
        self.shown().items.iter().any(
            |i| matches!(i, RItem::Button { key: Some(RKey::Key(k)), .. } if k.eq_ignore_ascii_case(key)),
        )
    }

    fn button(&self, key: &str) -> u32 {
        self.shown()
            .items
            .iter()
            .find_map(|i| match i {
                RItem::Button {
                    control,
                    key: Some(RKey::Key(k)),
                    ..
                } if k.eq_ignore_ascii_case(key) => Some(*control),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no button {key} on {}", self.shown().title))
    }

    fn field(&self, label: &str) -> u32 {
        self.shown()
            .items
            .iter()
            .find_map(|i| match i {
                RItem::Field {
                    control, label: l, ..
                } if l == label => Some(*control),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no field {label}"))
    }

    async fn send(&mut self, m: ToServer) {
        let compress = !m.secret();
        self.conn.send(SCREEN, &m, compress).await.expect("send");
    }

    async fn press(&mut self, key: &str) -> String {
        let control = self.button(key);
        let hash = self.hash.expect("screen");
        self.send(ToServer::Pressed { hash, control }).await;
        self.screen().await
    }

    async fn submit(&mut self, button: &str, fields: Vec<(&str, FieldValue)>) {
        let control = self.button(button);
        let fields = fields.into_iter().map(|(l, v)| (self.field(l), v)).collect();
        let hash = self.hash.expect("screen");
        self.send(ToServer::Submit {
            hash,
            control,
            fields,
        })
        .await;
    }

    async fn sign_in(&mut self, username: &str, password: &str, remember: bool) {
        self.submit(
            "S",
            vec![
                ("Your username", FieldValue::Text(username.into())),
                ("Your password", FieldValue::Text(password.into())),
                ("Remember this computer", FieldValue::On(remember)),
            ],
        )
        .await;
    }

    /// Fills in and sends the starter `new_member` form (the two password
    /// fields share nothing but their position).
    async fn join(&mut self, username: &str, password2: &str, code: Option<&str>, agree: bool) {
        let mut fields = vec![
            (self.field("Username"), text(username)),
            (self.field("Only if you want"), text("")),
            (self.passwords()[0], text("a good password")),
            (self.passwords()[1], text(password2)),
            (
                self.field("I agree to the house rules (on the right)"),
                FieldValue::On(agree),
            ),
        ];
        if let Some(c) = code {
            fields.push((self.field("Code"), text(c)));
        }
        let hash = self.hash.expect("hash");
        let control = self.button("J");
        self.send(ToServer::Submit {
            hash,
            control,
            fields,
        })
        .await;
    }

    /// Reads past patches, dialogs and powers to the next other message.
    async fn next_main(&mut self) -> ToTerminal {
        loop {
            match self.next().await {
                // Powers can come first when the board's check for
                // account changes lands in the middle of joining.
                ToTerminal::PatchScreen { .. } | ToTerminal::Dialog { .. } | ToTerminal::Powers(_) => {}
                m => return m,
            }
        }
    }

    /// Sends a ping and returns everything that came before the pong.
    async fn sync(&mut self) -> Vec<ToTerminal> {
        self.conn
            .send(CONTROL, &ToServer::Ping, false)
            .await
            .expect("ping");
        let mut before = Vec::new();
        loop {
            match self.next().await {
                ToTerminal::Pong => return before,
                m => before.push(m),
            }
        }
    }
}

fn text(s: &str) -> FieldValue {
    FieldValue::Text(s.into())
}

/// The activity log's entries of one kind, as "handle: text", waiting up
/// to a second for `want` of them (logoffs and lost lines are written as
/// the session ends).
/// A second admin, so a test may take Night Owl's away (the board always
/// keeps one, the guide test's A6).
async fn second_admin(b: &TestBoard) {
    b.running
        .board
        .store
        .create_user("Keeper", "correct horse battery", true)
        .await
        .expect("second admin");
}

async fn logged(b: &TestBoard, kind: &str, want: usize) -> Vec<String> {
    use thea_store::activity::{Filter, Kind};
    let kind = Kind::from_name(kind).expect("a kind");
    let filter = Filter {
        since: 0,
        user: None,
        kind: Some(kind),
        limit: 0,

        ..Filter::default()
    };
    let mut rows = Vec::new();
    for _ in 0..20 {
        rows = b.running.board.store.activity(&filter).await.expect("activity");
        if rows.len() >= want {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    rows.into_iter()
        .map(|r| format!("{}: {}", r.username.as_deref().unwrap_or("-"), r.text))
        .collect()
}

#[tokio::test]
async fn sign_in_click_through_and_sign_out() {
    let b = board().await;
    let (mut t, welcome) = Term::dial(b.port, None, None).await;
    assert!(matches!(welcome, ToTerminal::Welcome { ref board, .. } if board == "Test Board"));
    assert!(matches!(t.next().await, ToTerminal::OpenSlot { channel: 1, .. }));
    assert_eq!(t.screen().await, "Sign in");
    assert!(t.texts().contains(&"Test Board".to_string()), "{:?}", t.texts());
    let sign_in_hash = t.hash.expect("hash");

    // A wrong password: the sign-in screen again, with the error and the handle kept.
    t.sign_in("Night Owl", "not the password", false).await;
    assert_eq!(t.screen().await, "Sign in");
    assert!(
        t.texts().iter().any(|s| s == "Wrong username or password."),
        "{:?}",
        t.texts()
    );
    // The values come on the screen's channel, the Pong on the control
    // one: under load the Pong can come first.
    let end = std::time::Instant::now() + WAIT;
    while t.values.is_empty() && std::time::Instant::now() < end {
        t.sync().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let username_field = t.field("Your username");
    assert!(
        t.values.contains(&(username_field, text("Night Owl"))),
        "{:?}",
        t.values
    );
    assert!(
        !t.values.iter().any(|(_, v)| *v == text("not the password")),
        "passwords are never sent back"
    );

    // An unknown handle reads the same.
    t.sign_in("Nobody", "whatever it is", false).await;
    t.screen().await;
    assert!(t.texts().iter().any(|s| s == "Wrong username or password."));

    // The right one, remembered.
    t.sign_in("night owl", "correct horse battery", true).await;
    let ToTerminal::SignedIn { user, token, .. } = t.next_main().await else {
        panic!("expected LoggedIn")
    };
    assert_eq!(user, "Night Owl");
    assert!(token.is_some());
    assert_eq!(t.screen().await, "Welcome");
    assert!(
        t.texts().iter().any(|s| s.contains("Night Owl")),
        "{:?}",
        t.texts()
    );

    // Buttons from a screen no longer on display are ignored.
    t.send(ToServer::Pressed {
        hash: sign_in_hash,
        control: 3,
    })
    .await;
    assert!(t.sync().await.is_empty(), "a stale press must do nothing");

    assert_eq!(t.press("C").await, "Main menu");
    assert_eq!(t.press("F").await, "Forums");
    t.send(ToServer::Navigate(Nav::Back)).await;
    assert_eq!(t.screen().await, "Main menu");
    t.send(ToServer::Navigate(Nav::Forward)).await;
    assert_eq!(t.screen().await, "Forums");
    assert_eq!(t.press("F2").await, "Main menu");
    assert_eq!(t.press("W").await, "Who's online");
    assert_eq!(t.press("F2").await, "Main menu");

    // Bookmarks (D-118): this screen, kept in a category, opened again
    // from elsewhere.
    let marks = |got: Vec<ToTerminal>| {
        got.into_iter()
            .rev()
            .find_map(|m| match m {
                ToTerminal::Bookmarks(c) => Some(c),
                _ => None,
            })
            .expect("bookmarks")
    };
    t.send(ToServer::Navigate(Nav::Bookmark)).await;
    let got = marks(t.sync().await);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].id, None, "Unsorted comes first");
    assert_eq!(got[0].bookmarks.len(), 1);
    assert_eq!(got[0].bookmarks[0].label, "Main menu");
    let id = got[0].bookmarks[0].id;
    t.send(ToServer::Navigate(Nav::Bookmark)).await;
    t.sync().await;
    assert!(t.dialogs.last().expect("dialog").contains("already"));
    t.control(ToServer::Bookmarks(BookmarkAsk::NewCategory("Places".into())))
        .await;
    let places = marks(t.sync().await)[1].id;
    t.control(ToServer::Bookmarks(BookmarkAsk::Move {
        id,
        category: places,
        index: 0,
    }))
    .await;
    let got = marks(t.sync().await);
    assert!(got[0].bookmarks.is_empty());
    assert_eq!(got[1].name, "Places");
    assert_eq!(got[1].bookmarks[0].place, Place::Screen("main".into()));
    assert_eq!(t.press("W").await, "Who's online");
    t.control(ToServer::Bookmarks(BookmarkAsk::Open(id))).await;
    assert_eq!(t.screen().await, "Main menu");
    t.send(ToServer::Navigate(Nav::Bookmarks)).await;
    assert!(t.sync().await.contains(&ToTerminal::ShowBookmarks));
    // Someone else's bookmark is not theirs to open.
    t.control(ToServer::Bookmarks(BookmarkAsk::Open(id + 1000))).await;
    assert!(marks(t.sync().await)[1].bookmarks.len() == 1);

    assert_eq!(t.press("F10").await, "Sign out");
    let control = t.button("S");
    let hash = t.hash.expect("hash");
    t.send(ToServer::Pressed { hash, control }).await;
    match t.next().await {
        ToTerminal::Bye { reason } => assert!(reason.contains("Goodbye"), "{reason}"),
        other => panic!("expected Bye, got {other:?}"),
    }
    let n = b
        .running
        .board
        .store
        .user_by_username("Night Owl")
        .await
        .expect("db");
    assert_eq!(n.expect("user").visits, 1);
    // The activity log (M6 6.1): one sign-in, one sign-out, and the two
    // wrong tries, which name no member.
    assert_eq!(logged(&b, "sign_in", 1).await, ["Night Owl: from 127.0.0.1"]);
    assert_eq!(logged(&b, "sign_out", 1).await, ["Night Owl: signed out"]);
    let bad = logged(&b, "bad_sign_in", 2).await;
    assert_eq!(bad.len(), 2, "{bad:?}");
    assert!(bad.iter().all(|e| e.starts_with("-: as \"")), "{bad:?}");
}

#[tokio::test]
async fn tokens_sign_in_once_each() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", true).await;
    let ToTerminal::SignedIn {
        token: Some(token), ..
    } = t.next_main().await
    else {
        panic!("expected a token")
    };
    drop(t);

    let (mut t, _) = Term::dial(b.port, Some(token.clone()), None).await;
    t.next().await; // OpenSlot
    let ToTerminal::SignedIn {
        token: Some(fresh), ..
    } = t.next_main().await
    else {
        panic!("expected a token sign-in")
    };
    assert_ne!(fresh, token);
    assert_eq!(t.screen().await, "Welcome");
    drop(t);

    // "Connect again" after the board forgot the session: the resume token
    // is stale, and the remembered computer still signs in without asking.
    let (mut t, _) = Term::dial(b.port, Some(fresh), Some("stale".into())).await;
    t.next().await; // OpenSlot
    let ToTerminal::SignedIn { token: Some(_), .. } = t.next_main().await else {
        panic!("expected a token sign-in after a stale resume")
    };

    let (mut t, _) = Term::dial(b.port, Some(token), None).await;
    assert_eq!(t.screen().await, "Sign in", "a used token does not work twice");
}

#[tokio::test]
async fn a_dropped_line_resumes_within_the_minute() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    let ToTerminal::SignedIn {
        resume, token: None, ..
    } = t.next_main().await
    else {
        panic!("expected LoggedIn")
    };
    t.screen().await;
    assert_eq!(t.press("C").await, "Main menu");
    assert_eq!(t.press("M").await, "Mail");
    drop(t); // the line drops
    tokio::time::sleep(Duration::from_millis(200)).await;

    let (mut t, _) = Term::dial(b.port, None, Some(resume.clone())).await;
    let ToTerminal::Resumed { resume: again } = t.next_main().await else {
        panic!("expected Resumed")
    };
    assert_ne!(again, resume);
    assert_eq!(t.screen().await, "Mail", "back where the member was");
    t.send(ToServer::Navigate(Nav::Back)).await;
    assert_eq!(t.screen().await, "Main menu", "with the history kept");
    drop(t);
    tokio::time::sleep(Duration::from_millis(200)).await;

    // The old token does not work twice; the member gets a fresh sign-in.
    let (mut t, _) = Term::dial(b.port, None, Some(resume)).await;
    assert_eq!(t.screen().await, "Sign in");

    // A resumed call is not a lost line; one never resumed is, once.
    assert!(logged(&b, "lost_connection", 0).await.is_empty());
    b.running
        .board
        .sweep_at(tokio::time::Instant::now() + Duration::from_secs(61));
    assert_eq!(
        logged(&b, "lost_connection", 1).await,
        ["Night Owl: the line dropped and they did not come back"]
    );
    assert_eq!(
        logged(&b, "sign_in", 1).await.len(),
        1,
        "a resume is no new sign-in"
    );
}

#[tokio::test]
async fn joining_checks_the_form() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    assert_eq!(t.press("N").await, "Join");
    t.join("Ann", "something else", None, true).await;
    t.screen().await;
    assert!(
        t.texts()
            .iter()
            .any(|s| s == "The two passwords are not the same."),
        "{:?}",
        t.texts()
    );
    // The handle comes back; the passwords, being the problem, do not.
    assert!(!t.patches().await.contains(&Patch::KeepSecrets));
    t.join("Ann", "a good password", None, false).await;
    t.screen().await;
    assert!(
        t.texts().iter().any(|s| s.starts_with("Please tick")),
        "{:?}",
        t.texts()
    );
    // Refused for something else: the terminal keeps the passwords (#58).
    assert!(t.patches().await.contains(&Patch::KeepSecrets));
    t.join("Night Owl", "a good password", None, true).await;
    t.screen().await;
    assert!(
        t.texts().iter().any(|s| s.starts_with("That username is taken")),
        "{:?}",
        t.texts()
    );
    assert!(t.patches().await.contains(&Patch::KeepSecrets));
    t.join("Ann", "a good password", None, true).await;
    assert!(matches!(t.next_main().await, ToTerminal::SignedIn { ref user, .. } if user == "Ann"));
    assert_eq!(t.screen().await, "Welcome");
    let ann = b
        .running
        .board
        .store
        .user_by_username("Ann")
        .await
        .expect("db")
        .expect("Ann");
    assert_eq!(
        ann.template.as_deref(),
        Some("restricted"),
        "approval mode by default (D-17)"
    );
    assert!(!ann.approved);
    assert!(t.texts().iter().any(|s| s == "Welcome, Ann!"), "{:?}", t.texts());
    assert!(
        t.texts()
            .iter()
            .any(|s| s.starts_with("This is your first visit")),
        "session.new_member holds"
    );
    assert_eq!(
        logged(&b, "new_member", 1).await,
        ["Ann: Ann joined from 127.0.0.1 (approval)"]
    );
}

impl Term {
    /// The patches sent with the screen just shown.
    async fn patches(&mut self) -> Vec<Patch> {
        self.until(|m| match m {
            ToTerminal::PatchScreen { patches, .. } => Some(patches.clone()),
            _ => None,
        })
        .await
    }

    fn passwords(&self) -> Vec<u32> {
        self.shown()
            .items
            .iter()
            .filter_map(|i| match i {
                RItem::Field {
                    control,
                    kind: thea_screen::types::FieldKind::Password,
                    ..
                } => Some(*control),
                _ => None,
            })
            .collect()
    }
}

#[tokio::test]
async fn a_kind_switched_off_is_not_written() {
    use thea_store::activity::Kind;
    let b = board().await;
    let keep: Vec<Kind> = Kind::ALL.into_iter().filter(|k| *k != Kind::BadSignIn).collect();
    b.running
        .board
        .store
        .set_activity_kinds(&keep)
        .await
        .expect("kinds");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "wrong wrong wrong", false).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.screen().await;
    assert_eq!(logged(&b, "sign_in", 1).await, ["Night Owl: from 127.0.0.1"]);
    assert!(logged(&b, "bad_sign_in", 0).await.is_empty());
}

#[tokio::test]
async fn time_runs_out_with_two_warnings_then_sign_out() {
    let b = board().await;
    second_admin(&b).await;
    // A fast clock: a board minute every 100 ms.
    b.running.board.set_minute(Duration::from_millis(100));
    let store = &b.running.board.store;
    let t = store
        .create_template("Short", "seven minutes a call")
        .await
        .expect("template");
    store
        .set_template_allowance(t.id, "minutes", "call", Some(7))
        .await
        .expect("allowance");
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("read")
        .expect("owl");
    store
        .apply_template(owl.id, t.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");

    let (mut term, _) = Term::dial(b.port, None, None).await;
    term.sign_in_to_main("Night Owl", "correct horse battery").await;
    let mut notices = Vec::new();
    loop {
        match term.next().await {
            ToTerminal::Notify(n) => notices.push(n.text.clone()),
            ToTerminal::ShowScreen { .. } | ToTerminal::ShowCached { .. }
                if term.shown().title == "Out of time" =>
            {
                break;
            }
            ToTerminal::Bye { reason } => panic!("bye too soon: {reason}"),
            _ => {}
        }
    }
    assert_eq!(
        notices,
        [
            "5 minutes left on the board.",
            "1 minute left on the board.",
            "Your time is up. You have 2 minutes to finish."
        ]
    );
    // Nowhere to go but sign-out.
    term.send(ToServer::Navigate(Nav::Back)).await;
    assert_eq!(term.screen().await, "Out of time");
    let bye = loop {
        if let ToTerminal::Bye { reason } = term.next().await {
            break reason;
        }
    };
    assert_eq!(bye, "Your time is up. Thanks for visiting.");
    assert_eq!(logged(&b, "out_of_time", 1).await, ["Night Owl: ran out of time"]);
    let used = store.time_used_since(owl.id, 0).await.expect("used");
    assert!(used >= 9 * 60, "the minutes to finish count too: {used}");

    // A day's time used up: the next call goes straight to out of time.
    store
        .set_template_allowance(t.id, "minutes", "day", Some(5))
        .await
        .expect("allowance");
    let (mut term, _) = Term::dial(b.port, None, None).await;
    term.screen().await;
    term.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(term.screen().await, "Out of time");

    // More time while they are there: the visit goes on (the guide
    // test's A17).
    store
        .set_template_allowance(t.id, "minutes", "day", None)
        .await
        .expect("allowance");
    store
        .set_template_allowance(t.id, "minutes", "call", None)
        .await
        .expect("allowance");
    let told = loop {
        match term.next().await {
            ToTerminal::Notify(n) => break n.text.clone(),
            ToTerminal::Bye { reason } => panic!("signed out: {reason}"),
            _ => {}
        }
    };
    assert_eq!(told, "You have more time on the board now: carry on.");
    assert_ne!(term.screen().await, "Out of time");
}

#[tokio::test]
async fn a_visitor_starting_with_little_time_is_told_at_once() {
    let b = board().await;
    second_admin(&b).await;
    let store = &b.running.board.store;
    let t = store
        .create_template("Short", "one minute")
        .await
        .expect("template");
    store
        .set_template_allowance(t.id, "minutes", "call", Some(1))
        .await
        .expect("allowance");
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("read")
        .expect("owl");
    store
        .apply_template(owl.id, t.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    let (mut term, _) = Term::dial(b.port, None, None).await;
    term.screen().await;
    term.sign_in("Night Owl", "correct horse battery", false).await;
    // The board's minute is a real one here: this comes from the sign-in.
    let said = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let ToTerminal::Notify(n) = term.next().await {
                break n.text;
            }
        }
    })
    .await
    .expect("a notice");
    assert_eq!(said, "1 minute left on the board.");
}

#[tokio::test]
async fn out_of_time_closes_the_windows_and_a_chat_with_the_admin_goes_on() {
    let b = board().await;
    member(&b, "Pat").await;
    // A fast clock: a board minute every 100 ms.
    b.running.board.set_minute(Duration::from_millis(100));
    let store = &b.running.board.store;
    let t = store
        .create_template("Short", "short calls")
        .await
        .expect("template");
    store
        .set_template_allowance(t.id, "minutes", "call", Some(10_000))
        .await
        .expect("allowance");
    let pat_id = store.user_by_username("Pat").await.expect("db").expect("pat").id;
    store
        .apply_template(pat_id, t.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    owl.make_keys().await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    pat.make_keys().await;
    let search = pat.open_search().await;
    // Now the time is up.
    store
        .set_template_allowance(t.id, "minutes", "call", Some(0))
        .await
        .expect("allowance");

    // Time runs out: the Search window closes, and nothing else opens.
    let mut closed = false;
    loop {
        match pat.next().await {
            ToTerminal::CloseSlot { channel } if channel == search => closed = true,
            ToTerminal::ShowScreen { .. } | ToTerminal::ShowCached { .. }
                if pat.shown().title == "Out of time" =>
            {
                break;
            }
            ToTerminal::Bye { reason } => panic!("bye too soon: {reason}"),
            _ => {}
        }
    }
    assert!(closed, "the Search window closed");
    pat.control(ToServer::OpenTransfers).await;
    let said = match pat.dialog().await.1 {
        thea_proto::msg::DialogKind::Message(text) => text,
        other => panic!("{other:?}"),
    };
    assert!(said.starts_with("Your time is up"), "{said}");

    // Pat pages the admin from the screen; the admin takes it.
    let (hash, control) = (pat.hash.expect("screen"), pat.button("A"));
    pat.send(ToServer::Pressed { hash, control }).await;
    let (page, ..) = owl.chat_requested().await;
    owl.answer_chat_request(page, ChatAnswer::Accept).await;
    let (_, peer, ..) = pat.private_window().await;
    assert_eq!(peer, "Night Owl");
    let (oc, ..) = owl.private_window().await;

    // Well past the two minutes on the screen, the chat goes on.
    let early = tokio::time::timeout(Duration::from_millis(800), async {
        loop {
            if let ToTerminal::Bye { reason } = pat.next().await {
                break reason;
            }
        }
    })
    .await;
    assert!(early.is_err(), "hung up during the chat: {early:?}");

    // The admin closes the chat: the call ends a minute later.
    owl.control(ToServer::CloseSlot { channel: oc }).await;
    let bye = loop {
        if let ToTerminal::Bye { reason } = pat.next().await {
            break reason;
        }
    };
    assert_eq!(bye, "Your time is up. Thanks for visiting.");
}

#[tokio::test]
async fn an_expired_account_gets_the_boards_template_or_is_refused() {
    let b = board().await;
    second_admin(&b).await;
    let store = &b.running.board.store;
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("owl");
    store
        .create_template("Lapsed", "after the end date")
        .await
        .expect("template");
    store
        .set_expires(owl.id, Some(thea_store::now() - 60))
        .await
        .expect("expires");

    // Unset: the account carries on; screens can tell.
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.sign_in_to_main("Night Owl", "correct horse battery").await;
    drop(t);

    // A template: put on it at sign-in, told so, and no longer expiring.
    store
        .set_setting(thea_server::session::EXPIRED, "\"Lapsed\"")
        .await
        .expect("setting");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    let told = t
        .until(|m| match m {
            ToTerminal::Notify(n) => Some(n.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(told, "Your account reached its end date: it is now on Lapsed.");
    let owl = store.user(owl.id).await.expect("db").expect("owl");
    assert_eq!(owl.template.as_deref(), Some("Lapsed"));
    assert_eq!(owl.expires_at, None);
    assert_eq!(
        logged(&b, "expired", 1).await,
        ["Night Owl: Night Owl expired, now on Lapsed"]
    );
    drop(t);

    // Refuse: the call ends at the door.
    store
        .set_expires(owl.id, Some(thea_store::now() - 60))
        .await
        .expect("expires");
    store
        .set_setting(thea_server::session::EXPIRED, "\"refuse\"")
        .await
        .expect("setting");
    // An admin on hears of the refused call (C19): it has no other way.
    let (mut keeper, _) = Term::dial(b.port, None, None).await;
    keeper.sign_in_to_main("Keeper", "correct horse battery").await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    let bye = loop {
        match t.next().await {
            ToTerminal::Bye { reason } => break reason,
            ToTerminal::SignedIn { .. } => panic!("an expired account got in"),
            _ => {}
        }
    };
    assert_eq!(
        bye,
        "Your account has expired. The admin is told you came by, and can renew it."
    );
    let heard = keeper
        .until(|m| match m {
            ToTerminal::Notify(n) if n.text.contains("tried to sign in") => Some(n.text.clone()),
            _ => None,
        })
        .await;
    assert!(
        heard.starts_with("Night Owl tried to sign in, but their account has expired."),
        "{heard}"
    );
}

impl Term {
    /// Presses a button that answers with a dialog; the dialog.
    async fn press_for_dialog(&mut self, key: &str) -> (u32, thea_proto::msg::DialogKind) {
        let control = self.button(key);
        let hash = self.hash.expect("screen");
        self.send(ToServer::Pressed { hash, control }).await;
        self.dialog().await
    }

    async fn answer(&mut self, dialog: u32, yes: bool) {
        self.send(ToServer::Answer { dialog, yes }).await;
    }
}

/// A shop in place of the welcome screen: the balance, and two things to buy.
async fn shop_screen(b: &TestBoard) {
    let screen = r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        Text(rect: (0, 0, 900, 40), text: "balance={user.balance}", font: Font(face: "sans", size: (0, 20)), color: "white"),
        Button(rect: (0, 100, 300, 60), style: Raised(caption: "&VIP"), actions: [
            Purchase(item: "VIP for a month", price: 50, then: [ApplyTemplate(id: "VIP", mode: Absolute), Message("You are VIP now.")]),
        ]),
        Button(rect: (0, 200, 300, 60), style: Raised(caption: "&Gold"), actions: [
            Purchase(item: "Gold", price: 500, then: [ApplyTemplate(id: "Gold", mode: Absolute)]),
        ]),
    ])"#;
    put_screen(b, "welcome", screen).await;
}

#[tokio::test]
async fn a_purchase_button_buys_a_template_and_too_few_credits_change_nothing() {
    use thea_proto::msg::DialogKind;
    let b = board().await;
    second_admin(&b).await;
    shop_screen(&b).await;
    let store = &b.running.board.store;
    for name in ["VIP", "Gold"] {
        let t = store.create_template(name, "").await.expect("template");
        store
            .set_template_screen_applicable(t.id, true)
            .await
            .expect("screens");
    }
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("owl");
    store
        .add_credits(owl.id, 120, thea_store::credits::Source::Grant, "test")
        .await
        .expect("credits");

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(t.screen().await, "Welcome");
    assert!(t.texts().contains(&"balance=120".to_string()), "{:?}", t.texts());

    // Too dear: refused before anything changes, without a question.
    let (_, kind) = t.press_for_dialog("G").await;
    assert_eq!(
        kind,
        DialogKind::Message("Gold costs 500 credits, and you have 120 credits.".into())
    );
    assert_eq!(store.balance(owl.id).await.expect("balance"), 120);

    // Asked first; no keeps the credits.
    let (id, kind) = t.press_for_dialog("V").await;
    assert_eq!(
        kind,
        DialogKind::Confirm("Buy VIP for a month for 50 credits? You have 120 credits.".into())
    );
    t.answer(id, false).await;
    let (id, _) = t.press_for_dialog("V").await;
    t.answer(id, true).await;
    // The screen is drawn again first, then the purchase's message, which
    // a later screen would close (the guide test's A17).
    let mut drawn = false;
    let mut told = None;
    let after = t
        .until(|m| match m {
            ToTerminal::Notify(n) if n.text.starts_with("You bought") => {
                told = Some(n.text.clone());
                None
            }
            ToTerminal::PatchScreen { .. }
            | ToTerminal::ShowScreen { .. }
            | ToTerminal::ShowCached { .. } => {
                drawn = true;
                None
            }
            ToTerminal::Dialog {
                kind: DialogKind::Message(text),
                ..
            } => Some((drawn, text.clone())),
            _ => None,
        })
        .await;
    assert_eq!(after, (true, "You are VIP now.".to_string()));
    // Said, whatever the purchase does (C2).
    assert_eq!(
        told.as_deref(),
        Some("You bought VIP for a month for 50 credits. You have 70 credits left.")
    );
    assert_eq!(store.balance(owl.id).await.expect("balance"), 70);
    let owl = store.user(owl.id).await.expect("db").expect("owl");
    assert_eq!(owl.template.as_deref(), Some("VIP"));
    assert_eq!(
        logged(&b, "credit", 1).await,
        ["Night Owl: bought VIP for a month for 50 credits"]
    );

    // What they have already is not sold again (C2).
    let (_, kind) = t.press_for_dialog("V").await;
    assert_eq!(
        kind,
        DialogKind::Message("You have VIP for a month already. Nothing was spent.".into())
    );
    assert_eq!(store.balance(owl.id).await.expect("balance"), 70);

    // Credits the admin gives show on the screen at once (C2).
    store
        .add_credits(owl.id, 10, thea_store::credits::Source::Grant, "gift")
        .await
        .expect("credits");
    store
        .log_activity(&thea_store::activity::Entry::new(
            thea_store::activity::Kind::Credit,
            Some(owl.id),
            "gave 10 credits to Night Owl (gift)",
        ))
        .await
        .expect("log");
    loop {
        t.screen().await;
        if t.texts().contains(&"balance=80".to_string()) {
            break;
        }
    }

    // What can't be given is not sold (the guide test's A10).
    let vip = store.template("VIP").await.expect("db").expect("vip");
    store
        .set_template_screen_applicable(vip.id, false)
        .await
        .expect("screens");
    let (_, kind) = t.press_for_dialog("V").await;
    assert_eq!(
        kind,
        DialogKind::Message(
            "VIP for a month can't be bought just now: the admin hasn't finished setting it up. \
             Nothing was spent."
                .into()
        )
    );
    assert_eq!(store.balance(owl.id).await.expect("balance"), 80);
}

#[tokio::test]
async fn too_many_wrong_passwords_wait() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    // Each try must be refused as a wrong password: anything else (a
    // store error under load, #111) isn't counted, and the test can't
    // pass for the right reason.
    for n in 1..=5 {
        t.sign_in("Night Owl", "wrong wrong wrong", false).await;
        t.screen().await;
        assert!(
            t.texts().iter().any(|s| s == "Wrong username or password."),
            "try {n}: {:?}",
            t.texts()
        );
    }
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.screen().await;
    assert!(
        t.texts().iter().any(|s| s.starts_with("Too many tries")),
        "{:?}",
        t.texts()
    );
}

/// An account change elsewhere on the board refreshes every screen; the
/// sign-in screen keeps its error and isn't sent again (#111).
#[tokio::test]
async fn a_refresh_keeps_the_sign_in_error() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "wrong wrong wrong", false).await;
    t.screen().await;
    let wrong = "Wrong username or password.".to_string();
    assert!(t.texts().contains(&wrong), "{:?}", t.texts());
    b.running
        .board
        .store
        .set_setting("accounts.version", "\"999\"")
        .await
        .expect("bump");
    // The board looks for account changes once a second.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let came = t.sync().await;
    assert!(
        !came
            .iter()
            .any(|m| matches!(m, ToTerminal::ShowScreen { .. } | ToTerminal::ShowCached { .. })),
        "{came:?}"
    );
    assert!(t.texts().contains(&wrong), "{:?}", t.texts());
}

#[tokio::test]
async fn plain_visitors_get_the_greeting() {
    let b = board().await;
    let mut tcp = TcpStream::connect(("127.0.0.1", b.port)).await.expect("connect");
    tcp.write_all(b"GET / HTTP/1.0\r\n\r\n").await.expect("write");
    let mut got = String::new();
    tokio::time::timeout(WAIT, tcp.read_to_string(&mut got))
        .await
        .expect("timed out")
        .expect("read");
    assert_eq!(got, "This board needs the TheaBBS terminal.\r\n");
}

#[tokio::test]
async fn saved_screens_reach_visitors_and_timers_run() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.next_main().await;
    assert_eq!(t.screen().await, "Welcome");

    // The admin saves a new welcome screen while the member is on it.
    tokio::time::sleep(Duration::from_millis(1100)).await; // a newer mtime
    let file = b._dir.path().join("screens/welcome.screen/screen.ron");
    std::fs::write(
        &file,
        r#"Screen(format: 1, title: "Welcome again", background: Solid("navy"), timers: [Timer(after: 1, actions: [Goto("main")])])"#,
    )
    .expect("write");
    assert_eq!(t.screen().await, "Welcome again");
    // ...and its timer runs on the server.
    assert_eq!(t.screen().await, "Main menu");
}

#[tokio::test]
async fn a_temporary_password_must_be_changed_first() {
    let b = board().await;
    let store = &b.running.board.store;
    let u = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("user");
    store
        .set_password(u.id, "temporary pass", true)
        .await
        .expect("reset");

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "temporary pass", true).await;
    assert_eq!(t.screen().await, "New password");
    // Keeping the temporary password is refused.
    let pw = t.passwords();
    let hash = t.hash.expect("hash");
    let control = t.button("S");
    t.send(ToServer::Submit {
        hash,
        control,
        fields: vec![(pw[0], text("temporary pass")), (pw[1], text("temporary pass"))],
    })
    .await;
    assert_eq!(t.screen().await, "New password");
    assert!(
        t.texts().iter().any(|s| s.contains("the password you have now")),
        "{:?}",
        t.texts()
    );
    let pw = t.passwords();
    let hash = t.hash.expect("hash");
    let control = t.button("S");
    t.send(ToServer::Submit {
        hash,
        control,
        fields: vec![(pw[0], text("my own new one")), (pw[1], text("my own new one"))],
    })
    .await;
    let ToTerminal::SignedIn { token, .. } = t.next_main().await else {
        panic!("expected LoggedIn")
    };
    assert!(
        token.is_some(),
        "remember me carries over from the sign-in screen"
    );
    assert_eq!(t.screen().await, "Welcome");
    let u = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("user");
    assert!(!u.must_change_password);
}

#[tokio::test]
async fn local_only_still_takes_local_calls() {
    let b = board().await;
    let board = &b.running.board;
    assert!(!board.local_only(), "open by default");
    board
        .store
        .set_setting(thea_server::access::LOCAL_ONLY, "true")
        .await
        .expect("set");
    board.refresh_access().await;
    assert!(board.local_only());
    let (mut t, welcome) = Term::dial(b.port, None, None).await;
    assert!(matches!(welcome, ToTerminal::Welcome { .. }));
    assert_eq!(t.screen().await, "Sign in");
}

/// The fixed names of expressions.md §3, written in backticks there.
fn doc_names() -> Vec<String> {
    let doc = include_str!("../../../docs/expressions.md");
    let section = &doc[doc.find("## 3. Names").expect("§3")..doc.find("## 4.").expect("§4")];
    let mut out: Vec<String> = Vec::new();
    for piece in section.split('`').skip(1).step_by(2) {
        let first = piece.split('.').next().unwrap_or("");
        if ["user", "session", "client", "bbs", "time", "date"].contains(&first)
            && piece.contains('.')
            && !piece.contains(['(', ' ', '"', '~', '<', '*'])
            && !out.iter().any(|o| o == piece)
        {
            out.push(piece.to_string());
        }
    }
    let line = section
        .lines()
        .find(|l| l.starts_with("- `bbs.*`"))
        .expect("bbs line");
    out.extend(
        line.split('`')
            .skip(3)
            .step_by(2)
            .filter(|s| s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            .map(|s| format!("bbs.{s}")),
    );
    out
}

#[tokio::test]
async fn every_name_reaches_a_screen() {
    let b = board().await;
    let names = doc_names();
    assert!(names.len() > 50, "{names:?}");
    let mut items: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            format!(
                r#"Text(rect: (0, {y}, 900, 10), text: "{n}={{{n}}}", font: Font(face: "sans", size: (0, 9)), color: "white")"#,
                y = i * 12
            )
        })
        .collect();
    items.push(
        r#"If(when: "sysop and client.current and user.username == \"night owl\" and user.visits >= 1 and date.today <= time.now", then: [Text(rect: (0, 0, 9, 9), text: "conditions hold", font: Font(face: "sans", size: (0, 9)), color: "white")])"#
            .into(),
    );
    let screen = format!(
        r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [{}])"#,
        items.join(",\n")
    );
    put_screen(&b, "welcome", &screen).await;

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.next_main().await;
    assert_eq!(t.screen().await, "Welcome");
    let texts = t.texts();
    let unknown: Vec<_> = texts.iter().filter(|s| s.contains('{')).collect();
    assert!(unknown.is_empty(), "unknown placeholders: {unknown:#?}");
    assert!(texts.iter().any(|s| s == "conditions hold"), "{texts:#?}");
    for want in [
        "user.username=Night Owl",
        "user.flags=admin",
        "client.version=0.1.0",
        "client.os=linux",
        "client.current=yes",
        "bbs.name=Test Board",
        "user.left.minutes=\u{221e}",
        "session.address=127.0.0.1",
    ] {
        assert!(texts.iter().any(|s| s == want), "no {want:?} in {texts:#?}");
    }
}

#[tokio::test]
async fn flags_change_what_an_online_visitor_sees() {
    let b = board().await;
    let store = &b.running.board.store;
    store
        .define_flag(&thea_store::FlagDefinition {
            name: "games".into(),
            description: "shows the games menu".into(),
            granted_to_all: false,
            screen_settable: true,
        })
        .await
        .expect("define");
    let label = |t: &str| {
        format!(
            r#"Text(rect: (0, 0, 9, 9), text: "{t}", font: Font(face: "sans", size: (0, 9)), color: "white")"#
        )
    };
    let screen = format!(
        r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
            If(when: "games", then: [{on}], else: [{off}]),
            If(when: "vip", then: [{vip}]),
            Button(rect: (0, 0, 9, 9), style: Hotspot, key: Some(Key("G")), actions: [ToggleFlag("games")]),
            Button(rect: (0, 9, 9, 9), style: Hotspot, key: Some(Key("S")), actions: [SetFlag("vip")]),
        ])"#,
        on = label("games on"),
        off = label("games off"),
        vip = label("a vip"),
    );
    put_screen(&b, "welcome", &screen).await;

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.next_main().await;
    assert_eq!(t.screen().await, "Welcome");
    assert!(t.texts().contains(&"games off".to_string()), "{:?}", t.texts());

    // A screen-settable flag: the button turns it on and the screen changes.
    // A screen shown again from before the press may come first.
    t.press("G").await;
    while !t.texts().contains(&"games on".to_string()) {
        t.screen().await;
    }
    t.press("G").await;
    while !t.texts().contains(&"games off".to_string()) {
        t.screen().await;
    }
    t.sync().await;

    // "vip" is not screen-settable: the press changes nothing.
    let hash = t.hash.expect("screen");
    let control = t.button("S");
    t.send(ToServer::Pressed { hash, control }).await;
    let before = t.sync().await;
    assert!(
        !before
            .iter()
            .any(|m| matches!(m, ToTerminal::ShowScreen { .. } | ToTerminal::ShowCached { .. })),
        "{before:?}"
    );
    let u = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("user");
    assert!(!u.flags.contains(&"vip".to_string()));

    // The admin gives the flag (as thea-admin would): it shows at once.
    store.add_flag(u.id, "vip").await.expect("add");
    assert_eq!(t.screen().await, "Welcome");
    assert!(t.texts().contains(&"a vip".to_string()), "{:?}", t.texts());
}

/// A screen the terminal keeps holds no minute: its ticking text comes
/// steady, then patched, so the same screen is kept once (#143).
#[tokio::test]
async fn a_kept_screen_is_the_same_whatever_the_minute() {
    let b = board().await;
    put_screen(
        &b,
        "welcome",
        r#"Screen(format: 1, title: "Kept", background: Solid("navy"), cache: Persistent, items: [
            Text(rect: (0, 0, 600, 40), text: "{user.username} · on for {session.minutes_on} min", font: Font(face: "sans", size: (0, 20)), color: "white"),
        ])"#,
    )
    .await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.next_main().await;
    assert_eq!(t.screen().await, "Kept");
    assert!(
        t.texts().contains(&"Night Owl · on for  min".to_string()),
        "{:?}",
        t.texts()
    );
    let patched = loop {
        if let ToTerminal::PatchScreen { patches, .. } = t.next().await {
            break patches;
        }
    };
    assert!(
        patched.iter().any(|p| matches!(p, Patch::SetText { text, .. }
            if text.starts_with("Night Owl · on for ") && text != "Night Owl · on for  min")),
        "{patched:?}"
    );
}

/// Joins as `username` on a fresh connection; returns the terminal and
/// whatever came after the form was sent (the first main message).
/// Writes a board screen and waits until the board has read it: the
/// screen watcher reloads within a second or so, and a reload that came
/// late would show the screen again in the middle of a test.
async fn put_screen(b: &TestBoard, name: &str, text: &str) {
    let board = &b.running.board;
    let mut reload = board.reload.subscribe();
    reload.mark_unchanged();
    let dir = b._dir.path().join(format!("screens/{name}.screen"));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("screen.ron"), text).expect("write");
    // No reload within 3 seconds: the watcher's first look came after the
    // write, so none will come; forgetting the cache is enough.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(3), reload.changed()).await;
    board.screens.forget();
}

async fn try_join(b: &TestBoard, username: &str, code: Option<&str>) -> (Term, ToTerminal) {
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    assert_eq!(t.press("N").await, "Join");
    t.join(username, "a good password", code, true).await;
    let m = t.next_main().await;
    (t, m)
}

fn error_on(t: &Term) -> String {
    t.texts()
        .into_iter()
        .find(|s| s.ends_with('.') && !s.starts_with("Pick a username"))
        .unwrap_or_default()
}

#[tokio::test]
async fn each_join_mode() {
    use thea_server::join::{JoinMode, set_join_mode};
    let b = board().await;
    let store = &b.running.board.store;

    // Open: the new-user template, at once.
    set_join_mode(store, JoinMode::Open).await.expect("mode");
    let (_t, m) = try_join(&b, "Olive", None).await;
    assert!(matches!(m, ToTerminal::SignedIn { .. }), "{m:?}");
    let u = store.user_by_username("Olive").await.expect("db").expect("Olive");
    assert_eq!(u.template.as_deref(), Some("new member"));
    assert!(u.approved);

    // Invite: no code, a wrong code, a good one, and the same one again.
    set_join_mode(store, JoinMode::Invite).await.expect("mode");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.press("N").await;
    t.field("Code"); // shown in invite mode
    t.join("Ivy", "a good password", Some(""), true).await;
    t.screen().await;
    assert!(
        t.texts()
            .iter()
            .any(|s| s.contains("fill in") && s.contains("Code")),
        "{:?}",
        t.texts()
    );
    t.join("Ivy", "a good password", Some("WXYZ-WXYZ-WXYZ"), true)
        .await;
    t.screen().await;
    assert!(error_on(&t).contains("not right"), "{:?}", t.texts());
    let code = store.create_invite(1, Some(7), None).await.expect("invite");
    t.join("Ivy", "a good password", Some(&code.to_lowercase()), true)
        .await;
    assert!(matches!(t.next_main().await, ToTerminal::SignedIn { .. }));
    let (t2, m) = try_join(&b, "Ivan", Some(&code)).await;
    assert!(
        matches!(m, ToTerminal::ShowScreen { .. } | ToTerminal::ShowCached { .. }),
        "{m:?}"
    );
    assert!(error_on(&t2).contains("used up"), "{:?}", t2.texts());

    // Closed: no form at all, and a direct submit is refused too.
    set_join_mode(store, JoinMode::Closed).await.expect("mode");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.press("N").await;
    assert!(
        t.texts()
            .iter()
            .any(|s| s.starts_with("This board is not taking new members")),
        "{:?}",
        t.texts()
    );
    assert!(store.user_by_username("Ivan").await.expect("db").is_none());

    // Reserved handles are a setting.
    set_join_mode(store, JoinMode::Open).await.expect("mode");
    thea_server::join::set_reserved(store, &["Olga".into()])
        .await
        .expect("reserve");
    let (t, m) = try_join(&b, "olga", None).await;
    assert!(!matches!(m, ToTerminal::SignedIn { .. }));
    assert!(error_on(&t).contains("kept for the board"), "{:?}", t.texts());
    let (_t, m) = try_join(&b, "Admin", None).await;
    assert!(
        matches!(m, ToTerminal::SignedIn { .. }),
        "no longer reserved: {m:?}"
    );
    // Names that pass for the board itself are kept whatever the list
    // says (S3).
    for name in ["Board", "a former member", "The  Admin", "Guest 2"] {
        let (t, m) = try_join(&b, name, None).await;
        assert!(!matches!(m, ToTerminal::SignedIn { .. }), "{name}: {m:?}");
        assert!(
            error_on(&t).contains("kept for the board"),
            "{name}: {:?}",
            t.texts()
        );
    }
}

#[tokio::test]
async fn approval_opens_the_board_while_the_visitor_is_on() {
    let b = board().await;
    let store = &b.running.board.store;
    let text_item = |t: &str| {
        format!(
            r#"Text(rect: (0, 0, 9, 9), text: "{t}", font: Font(face: "sans", size: (0, 9)), color: "white")"#
        )
    };
    let screen = format!(
        r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
            If(when: "user.approved", then: [{yes}], else: [{no}]),
        ])"#,
        yes = text_item("everything open"),
        no = text_item("waiting for the admin"),
    );
    put_screen(&b, "welcome", &screen).await;
    let (mut t, m) = try_join(&b, "Pat", None).await;
    assert!(matches!(m, ToTerminal::SignedIn { .. }), "{m:?}");
    assert_eq!(t.screen().await, "Welcome");
    assert!(
        t.texts().contains(&"waiting for the admin".to_string()),
        "{:?}",
        t.texts()
    );
    assert_eq!(store.awaiting_approval().await.expect("list"), ["Pat"]);

    // What `thea-admin user approve` does.
    let u = store.user_by_username("Pat").await.expect("db").expect("Pat");
    let new_member = store.template("new member").await.expect("db").expect("template");
    store
        .apply_template(u.id, new_member.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    store.set_awaiting_approval(u.id, false).await.expect("approve");
    assert_eq!(t.screen().await, "Welcome");
    assert!(
        t.texts().contains(&"everything open".to_string()),
        "{:?}",
        t.texts()
    );
}

#[tokio::test]
async fn guests_when_the_board_takes_them() {
    let b = board().await;
    let store = &b.running.board.store;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    assert!(!t.has_button("G"), "no guest button while guests are off");
    drop(t);

    thea_server::join::set_guests(store, true).await.expect("guests");
    let users = store.user_count().await.expect("count");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    let hash = t.hash.expect("screen");
    let control = t.button("G");
    let asks_for_fields = t
        .shown()
        .items
        .iter()
        .any(|i| matches!(i, RItem::Button { control: c, submit: true, .. } if *c == control));
    assert!(
        !asks_for_fields,
        "the guest button must not need the username and password"
    );
    t.send(ToServer::Pressed { hash, control }).await;
    let m = t.next_main().await;
    let ToTerminal::SignedIn { user, token, .. } = m else {
        panic!("expected LoggedIn, got {m:?} and dialogs {:?}", t.dialogs)
    };
    assert_eq!(user, "Guest");
    assert!(token.is_none(), "guests are never remembered");
    assert_eq!(t.screen().await, "Welcome");
    let texts = t.texts();
    assert!(texts.iter().any(|s| s == "Welcome, Guest!"), "{texts:?}");
    assert!(!texts.iter().any(|s| s.starts_with("Visit number")), "{texts:?}");
    assert_eq!(store.user_count().await.expect("count"), users, "no account made");

    // A second guest at the same time.
    let (mut t2, _) = Term::dial(b.port, None, None).await;
    t2.screen().await;
    let (hash, control) = (t2.hash.expect("screen"), t2.button("G"));
    t2.send(ToServer::Pressed { hash, control }).await;
    assert!(matches!(t2.next_main().await, ToTerminal::SignedIn { ref user, .. } if user == "Guest"));
}

#[tokio::test]
async fn the_walled_garden_closes_joining_and_guests_and_gives_them_back() {
    use thea_server::join::{self, JoinMode};
    let b = board().await;
    let store = &b.running.board.store;
    join::set_join_mode(store, JoinMode::Open).await.expect("mode");
    join::set_guests(store, true).await.expect("guests");
    join::set_walled_garden(store, true).await.expect("walled");

    // While it is on: no guest button, and joining is refused.
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    assert!(!t.has_button("G"), "no guests in the walled garden");
    t.press("N").await;
    assert!(
        t.texts()
            .iter()
            .any(|s| s.starts_with("This board is not taking new members")),
        "{:?}",
        t.texts()
    );
    assert!(store.user_by_username("Wes").await.expect("db").is_none());
    // The settings themselves are untouched.
    assert_eq!(join::join_mode(store).await, JoinMode::Open);
    assert!(join::guests(store).await);
    assert_eq!(join::joining_now(store).await, JoinMode::Closed);
    assert!(!join::guests_now(store).await);

    // Off again: joining and guests are back as they were.
    join::set_walled_garden(store, false).await.expect("walled");
    let (t, m) = try_join(&b, "Wes", None).await;
    assert!(matches!(m, ToTerminal::SignedIn { .. }), "{m:?} {:?}", t.texts());
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    assert!(t.has_button("G"), "guests are back");
}

// ----- two-step sign-in (plan-m3.md §3.6) ---------------------------------

use thea_server::twostep;

/// Base32 back to bytes (the key the set-up screen shows, spaces and all).
fn unbase32(s: &str) -> Vec<u8> {
    let (mut out, mut buffer, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        let v = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".find(c).expect("base32") as u32;
        buffer = (buffer << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

/// The code an authenticator app shows now, `ahead` steps on.
fn code_now(secret: &[u8], ahead: i64) -> String {
    twostep::code(secret, twostep::step_at(thea_store::now()) + ahead)
}

/// A code that is not any of the three the server accepts now.
fn wrong_code(secret: &[u8]) -> String {
    let right: Vec<String> = (-1..=1).map(|d| code_now(secret, d)).collect();
    (0..)
        .map(|n| format!("{:06}", n * 111_111 % 1_000_000))
        .find(|c| !right.contains(c))
        .expect("a wrong code")
}

/// Turns two-step sign-in on for a user, as set-up would; returns the secret.
async fn give_two_step(b: &TestBoard, username: &str) -> Vec<u8> {
    let board = &b.running.board;
    let u = board
        .store
        .user_by_username(username)
        .await
        .expect("db")
        .expect("user");
    let secret = twostep::new_secret().expect("secret");
    let sealed = board.secret_key.seal(u.id, &secret).expect("seal");
    board
        .store
        .set_totp_secret(u.id, Some((&sealed, 0)))
        .await
        .expect("store");
    secret.to_vec()
}

impl Term {
    /// Sends a two-step code from the `totp` or `totp_setup` screen.
    async fn code(&mut self, button: &str, code: &str) {
        self.submit(button, vec![("123456", text(code))]).await;
    }

    fn error_text(&self) -> String {
        self.texts()
            .into_iter()
            .find(|s| s.starts_with("That code") || s.starts_with("Too many"))
            .unwrap_or_default()
    }
}

#[tokio::test]
async fn compulsory_two_step_set_up() {
    let b = board().await;
    let board = &b.running.board;
    twostep::set_required(&board.store, twostep::Required::Everyone)
        .await
        .expect("setting");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", true).await;
    assert_eq!(t.screen().await, "Set up two-step sign-in");
    assert!(
        t.has_button("S"),
        "before sign-in is done, the way out is to sign out"
    );
    assert!(
        t.shown().items.iter().any(|i| matches!(
            i,
            RItem::Image {
                rect: (770, 360, 380, 380),
                ..
            }
        )),
        "the server's QR code is on the screen"
    );
    let line = t
        .texts()
        .into_iter()
        .find_map(|s| {
            s.strip_prefix("Or type this key into the app: ")
                .map(str::to_string)
        })
        .expect("the key as text");
    let secret = unbase32(&line);
    assert_eq!(secret.len(), twostep::SECRET_LEN);

    // Nothing else can be reached until it is done.
    t.send(ToServer::Navigate(thea_proto::msg::Nav::Home)).await;
    // Under load the set-up screen can be sent again (a refresh) before
    // Home is answered.
    let mut after_home = t.screen().await;
    for _ in 0..3 {
        if after_home != "Set up two-step sign-in" {
            break;
        }
        after_home = t.screen().await;
    }
    assert_eq!(
        after_home, "Sign in",
        "Home before sign-in is done is the sign-in screen"
    );
    t.sign_in("Night Owl", "correct horse battery", true).await;
    assert_eq!(t.screen().await, "Set up two-step sign-in");
    let line2 = t
        .texts()
        .into_iter()
        .find_map(|s| {
            s.strip_prefix("Or type this key into the app: ")
                .map(str::to_string)
        })
        .expect("the key as text");
    assert_ne!(line2, line, "signing in again starts set-up afresh");
    let secret = unbase32(&line2);

    // A wrong code keeps the same key on screen.
    t.code("T", &wrong_code(&secret)).await;
    assert_eq!(t.screen().await, "Set up two-step sign-in");
    assert!(
        t.error_text().starts_with("That code is not right"),
        "{:?}",
        t.texts()
    );
    assert!(
        t.texts()
            .contains(&format!("Or type this key into the app: {line2}"))
    );

    t.code("T", &code_now(&secret, 0)).await;
    let ToTerminal::SignedIn {
        token: Some(token), ..
    } = t.next_main().await
    else {
        panic!("expected LoggedIn with a token")
    };
    assert_eq!(t.screen().await, "Welcome");
    let u = board
        .store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("user");
    assert!(u.two_step);
    let sealed = board.store.totp_secret(u.id).await.expect("db").expect("sealed");
    assert!(
        !sealed.windows(secret.len()).any(|w| w == secret.as_slice()),
        "stored sealed"
    );
    drop(t);

    // The token was issued after a two-step sign-in: a trusted device.
    let (mut t, _) = Term::dial(b.port, Some(token), None).await;
    t.next().await; // OpenSlot
    assert!(matches!(t.next_main().await, ToTerminal::SignedIn { .. }));
    assert_eq!(t.screen().await, "Welcome");
}

#[tokio::test]
async fn two_step_codes_after_the_password() {
    let b = board().await;
    let board = &b.running.board;
    let secret = give_two_step(&b, "Night Owl").await;

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", true).await;
    assert_eq!(t.screen().await, "Two-step sign-in");

    // A wrong code.
    t.code("C", &wrong_code(&secret)).await;
    assert_eq!(t.screen().await, "Two-step sign-in");
    assert!(
        t.error_text().starts_with("That code is not right"),
        "{:?}",
        t.texts()
    );

    // The right one.
    let first = code_now(&secret, 0);
    t.code("C", &first).await;
    let ToTerminal::SignedIn {
        token: Some(trusted), ..
    } = t.next_main().await
    else {
        panic!("expected LoggedIn with a token")
    };
    assert_eq!(t.screen().await, "Welcome");
    drop(t);

    // The same code again: used.
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(t.screen().await, "Two-step sign-in");
    t.code("C", &first).await;
    assert_eq!(t.screen().await, "Two-step sign-in");
    assert!(
        t.error_text().starts_with("That code has been used"),
        "{:?}",
        t.texts()
    );
    // The next one works.
    t.code("C", &code_now(&secret, 1)).await;
    let ToTerminal::SignedIn { token, .. } = t.next_main().await else {
        panic!("expected LoggedIn")
    };
    assert!(token.is_none(), "not remembered this time");
    drop(t);

    // A trusted device skips the code.
    let (mut t, _) = Term::dial(b.port, Some(trusted), None).await;
    t.next().await; // OpenSlot
    assert!(matches!(t.next_main().await, ToTerminal::SignedIn { .. }));
    assert_eq!(t.screen().await, "Welcome");
    drop(t);

    // A token from before two-step sign-in was on does not.
    let u = board
        .store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("user");
    let plain = board.store.issue_token(u.id, "old", false).await.expect("token");
    let (mut t, _) = Term::dial(b.port, Some(plain), None).await;
    assert_eq!(t.screen().await, "Two-step sign-in");
    drop(t);

    // Turned off (a lost phone): the password alone, and no device is trusted.
    let fresh = board.store.issue_token(u.id, "t", true).await.expect("token");
    board.store.set_totp_secret(u.id, None).await.expect("off");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    assert!(matches!(t.next_main().await, ToTerminal::SignedIn { .. }));
    drop(t);
    let (_, trusted) = board.store.use_token(&fresh).await.expect("db").expect("token");
    assert!(!trusted);
}

#[tokio::test]
async fn wrong_codes_count_toward_the_sign_in_limit() {
    let b = board().await;
    let secret = give_two_step(&b, "Night Owl").await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(t.screen().await, "Two-step sign-in");
    for _ in 0..5 {
        t.code("C", &wrong_code(&secret)).await;
        t.screen().await;
    }
    t.code("C", &code_now(&secret, 0)).await;
    t.screen().await;
    assert!(t.error_text().starts_with("Too many tries"), "{:?}", t.texts());
}

// ----- permissions (plan-m3.md §3.7) ------------------------------------

/// A welcome screen that shows every admin power and the address.
async fn powers_screen(b: &TestBoard) {
    let items: Vec<String> = thea_store::permissions::ADMIN_POWERS
        .iter()
        .map(|p| format!("user.may.{p}"))
        .chain(["session.address".to_string()])
        .enumerate()
        .map(|(i, n)| {
            format!(
                r#"Text(rect: (0, {y}, 900, 10), text: "{n}={{{n}}}", font: Font(face: "sans", size: (0, 9)), color: "white")"#,
                y = i * 12
            )
        })
        .collect();
    let screen = format!(
        r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [{}])"#,
        items.join(",\n")
    );
    put_screen(b, "welcome", &screen).await;
}

async fn powers_of(b: &TestBoard, username: &str, password: &str) -> (Term, Vec<String>) {
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in(username, password, false).await;
    assert!(matches!(t.next_main().await, ToTerminal::SignedIn { .. }));
    assert_eq!(t.screen().await, "Welcome");
    let texts = t.texts();
    (t, texts)
}

#[tokio::test]
async fn a_fresh_board_gives_admin_powers_only_to_admins() {
    let b = board().await;
    let store = &b.running.board.store;
    store
        .create_user("Ann", "a good password", false)
        .await
        .expect("Ann");
    powers_screen(&b).await;

    let (_, ann) = powers_of(&b, "Ann", "a good password").await;
    for p in thea_store::permissions::ADMIN_POWERS {
        assert!(ann.contains(&format!("user.may.{p}=no")), "{p}: {ann:#?}");
    }
    assert!(ann.contains(&"session.address=".to_string()), "{ann:#?}");

    let (_, owl) = powers_of(&b, "Night Owl", "correct horse battery").await;
    for p in thea_store::permissions::ADMIN_POWERS {
        assert!(owl.contains(&format!("user.may.{p}=yes")), "{p}: {owl:#?}");
    }
    assert!(owl.contains(&"session.address=127.0.0.1".to_string()), "{owl:#?}");

    // A co-admin trusted with the monitor: it reaches Ann while she is on.
    let (mut t, _) = powers_of(&b, "Ann", "a good password").await;
    let ann_id = store.user_by_username("Ann").await.expect("db").expect("Ann").id;
    store.add_flag(ann_id, "coadmin").await.expect("flag");
    store
        .set_permission(
            thea_store::permissions::Scope::System,
            "admin.monitor",
            "admin or coadmin",
        )
        .await
        .expect("set");
    loop {
        t.screen().await;
        let texts = t.texts();
        if texts.contains(&"user.may.admin.monitor=yes".to_string()) {
            assert!(
                texts.contains(&"user.may.admin.users=no".to_string()),
                "{texts:#?}"
            );
            assert!(
                texts.contains(&"session.address=127.0.0.1".to_string()),
                "{texts:#?}"
            );
            break;
        }
    }
}

// ----- the starter board (plan-m3.md §3.8) ------------------------------

#[tokio::test]
async fn the_settings_screen_turns_games_on_and_off() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.next_main().await;
    assert_eq!(t.screen().await, "Welcome");
    assert_eq!(t.press("C").await, "Main menu");
    assert!(t.has_button("I"), "an approved member has Files");
    assert!(!t.has_button("G"), "no games corner until it is on");
    assert_eq!(t.press("E").await, "Your settings");
    assert!(t.texts().contains(&"Games corner: off".to_string()));
    assert!(t.texts().contains(&"Two-step sign-in is off".to_string()));

    assert_eq!(t.press("G").await, "Your settings");
    assert!(
        t.texts().contains(&"Games corner: on".to_string()),
        "{:?}",
        t.texts()
    );
    assert_eq!(t.press("F2").await, "Main menu");
    assert!(t.has_button("G"), "the games corner button");
    assert_eq!(t.press("G").await, "Games corner");
    assert_eq!(t.press("F2").await, "Main menu");
    let store = &b.running.board.store;
    let u = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("user");
    assert!(u.flags.contains(&"games".to_string()));

    // Two-step from the settings screen, by choice.
    assert_eq!(t.press("E").await, "Your settings");
    assert_eq!(t.press("T").await, "Set up two-step sign-in");
    assert!(t.has_button("N"), "a member who is in can say not now");
    let line = t
        .texts()
        .into_iter()
        .find_map(|s| {
            s.strip_prefix("Or type this key into the app: ")
                .map(str::to_string)
        })
        .expect("the key as text");
    t.code("T", &code_now(&unbase32(&line), 0)).await;
    assert_eq!(t.screen().await, "Main menu");
    // The message comes after the screen, so it stays up on it.
    t.dialogs.clear();
    t.sync().await;
    assert!(
        t.dialogs.iter().any(|d| d.contains("Two-step sign-in is on")),
        "{:?}",
        t.dialogs
    );
    assert_eq!(t.press("E").await, "Your settings");
    assert!(
        t.texts().contains(&"Two-step sign-in is on".to_string()),
        "{:?}",
        t.texts()
    );
}

#[tokio::test]
async fn new_members_see_the_restricted_menu_until_approved() {
    let b = board().await;
    let (mut t, m) = try_join(&b, "Pat", None).await;
    assert!(matches!(m, ToTerminal::SignedIn { .. }), "{m:?}");
    assert_eq!(t.screen().await, "Welcome");
    assert_eq!(t.press("C").await, "Main menu");
    assert!(!t.has_button("I") && !t.has_button("M") && !t.has_button("C"));
    assert!(t.texts().contains(&"after approval".to_string()));
    let store = &b.running.board.store;
    let u = store.user_by_username("Pat").await.expect("db").expect("Pat");
    let new_member = store.template("new member").await.expect("db").expect("template");
    store
        .apply_template(u.id, new_member.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    store.set_awaiting_approval(u.id, false).await.expect("approve");
    // The member is told (#61), and the tiles open without signing in again.
    let said = t
        .until(|m| match m {
            ToTerminal::Notify(n) => Some(n.text.clone()),
            _ => None,
        })
        .await;
    assert!(said.contains("approved your account"), "{said}");
    while !t.has_button("I") {
        t.screen().await;
    }
    assert!(t.has_button("M") && t.has_button("C"));
}

#[tokio::test]
async fn members_awaiting_approval_have_no_mail_chat_or_paging() {
    let b = board().await;
    let (mut t, _) = try_join(&b, "Pat", None).await;
    assert_eq!(t.screen().await, "Welcome");
    assert_eq!(t.press("C").await, "Main menu");
    // The menu hides the tiles and the footer grays F3, but the menu bar
    // still reaches the Mail screen: its buttons must be refused by the
    // board, not only by the screen.
    let hash = t.hash.expect("screen");
    let control = t
        .shown()
        .menus
        .iter()
        .flat_map(|m| &m.items)
        .find_map(|e| match e {
            thea_screen::resolve::RMenuEntry::Item { control, text, .. } if text.text == "Mail" => {
                Some(*control)
            }
            _ => None,
        })
        .expect("a Mail item in the menu bar");
    t.send(ToServer::Menu { hash, control }).await;
    assert_eq!(t.screen().await, "Mail");
    let (hash, control) = (t.hash.expect("screen"), t.button("A"));
    t.send(ToServer::Pressed { hash, control }).await;
    let said = t
        .until(|m| match m {
            ToTerminal::OpenSlot { .. } => panic!("mail opened before approval"),
            ToTerminal::Dialog {
                kind: thea_proto::msg::DialogKind::Message(text),
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(said.contains("when the admin approves"), "{said}");

    // F5 offers a message for the admin instead of a chat.
    t.ask_admin_to_chat().await;
    let (_, kind) = t.dialog().await;
    let thea_proto::msg::DialogKind::Ask { text, .. } = kind else {
        panic!("expected a question, got {kind:?}")
    };
    assert!(text.contains("leave them a message"), "{text}");
}

#[tokio::test]
async fn locked_tiles_grayed_or_hidden_as_the_admin_likes() {
    let b = board().await;
    let store = &b.running.board.store;
    let (mut t, _) = try_join(&b, "Pat", None).await;
    assert_eq!(t.screen().await, "Welcome");
    assert_eq!(t.press("C").await, "Main menu");
    assert!(!t.has_button("I"));
    assert_eq!(t.texts().iter().filter(|s| *s == "after approval").count(), 3);
    drop(t);

    thea_server::join::set_hide_locked(store, true)
        .await
        .expect("setting");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.submit(
        "S",
        vec![
            ("Your username", text("Pat")),
            ("Your password", text("a good password")),
            ("Remember this computer", FieldValue::On(false)),
        ],
    )
    .await;
    t.next_main().await;
    assert_eq!(t.screen().await, "Welcome");
    assert_eq!(t.press("C").await, "Main menu");
    assert!(!t.has_button("I"));
    let texts = t.texts();
    assert!(
        !texts.iter().any(|s| s == "after approval" || s == "Files"),
        "{texts:#?}"
    );
    assert!(texts.iter().any(|s| s == "Forums"), "the rest is still there");
}

// ----- slot windows (plan-m4.md §4.1) -----------------------------------

use thea_proto::msg::{OnlineVisitor, SlotKind};

impl Term {
    /// Reads until `want` picks a message out; panics on `Bye`.
    async fn until<T>(&mut self, mut want: impl FnMut(&ToTerminal) -> Option<T>) -> T {
        loop {
            let m = self.next().await;
            if let ToTerminal::Bye { reason } = &m {
                panic!("bye: {reason}");
            }
            if let Some(t) = want(&m) {
                return t;
            }
        }
    }

    /// Reads until a who's-online list that satisfies `ok`.
    async fn who_until(&mut self, ok: impl Fn(&[OnlineVisitor]) -> bool) -> Vec<OnlineVisitor> {
        self.until(|m| match m {
            ToTerminal::OnlineList { visitors } if ok(visitors) => Some(visitors.clone()),
            _ => None,
        })
        .await
    }

    async fn control(&mut self, m: ToServer) {
        self.conn.send(CONTROL, &m, false).await.expect("send");
    }

    /// Signs in and opens the who's-online window from the whoison screen.
    async fn open_who(&mut self, username: &str, password: &str) -> (u32, String) {
        self.screen().await;
        self.sign_in(username, password, false).await;
        let ToTerminal::SignedIn { resume, .. } = self.next_main().await else {
            panic!("expected LoggedIn")
        };
        assert_eq!(self.screen().await, "Welcome");
        assert_eq!(self.press("F4").await, "Who's online");
        let (hash, control) = (self.hash.expect("screen"), self.button("S"));
        self.send(ToServer::Pressed { hash, control }).await;
        let channel = self
            .until(|m| match m {
                ToTerminal::OpenSlot {
                    channel,
                    kind: SlotKind::WhosOnline,
                    ..
                } => Some(*channel),
                _ => None,
            })
            .await;
        assert!(channel > SCREEN);
        (channel, resume)
    }
}

#[tokio::test]
async fn whos_online_opens_in_its_own_window_and_follows_visitors() {
    let b = board().await;
    b.running
        .board
        .store
        .create_user("Ann", "a good password", false)
        .await
        .expect("Ann");
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    let (channel, _) = owl.open_who("Night Owl", "correct horse battery").await;
    let list = owl
        .who_until(|c| c.len() == 1 && c[0].doing.contains(&SlotKind::WhosOnline))
        .await;
    assert_eq!(list[0].connection, 1);
    assert_eq!(list[0].username, "Night Owl");

    // Ann calls: Owl's window follows, and Ann gets the next connection.
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    let (ann_channel, _) = ann.open_who("Ann", "a good password").await;
    let list = owl.who_until(|c| c.len() == 2).await;
    assert_eq!((list[1].connection, list[1].username.as_str()), (2, "Ann"));

    // A second "open" brings the same window forward.
    let (hash, control) = (owl.hash.expect("screen"), owl.button("S"));
    owl.send(ToServer::Pressed { hash, control }).await;
    let focused = owl
        .until(|m| match m {
            ToTerminal::FocusSlot { channel } => Some(*channel),
            ToTerminal::OpenSlot { .. } => panic!("opened twice"),
            _ => None,
        })
        .await;
    assert_eq!(focused, channel);

    // Owl closes his window; Ann sees him back on the menus.
    owl.control(ToServer::CloseSlot { channel }).await;
    ann.who_until(|c| {
        c.iter()
            .any(|x| x.username == "Night Owl" && x.doing == [SlotKind::Screen])
    })
    .await;
    // A closed channel is no longer open: closing it again is refused quietly.
    owl.control(ToServer::CloseSlot { channel }).await;
    assert!(
        owl.sync()
            .await
            .iter()
            .all(|m| !matches!(m, ToTerminal::Bye { .. }))
    );

    // Owl says goodbye: Ann's list drops him. (A dropped line would
    // keep him on for the minute a session waits to be resumed.)
    owl.control(ToServer::Bye { reason: "bye".into() }).await;
    let list = ann.who_until(|c| c.len() == 1).await;
    assert_eq!(list[0].username, "Ann");
    assert!(ann_channel > SCREEN);
}

#[tokio::test]
async fn a_resumed_session_opens_its_windows_again() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    let (channel, resume) = t.open_who("Night Owl", "correct horse battery").await;
    t.who_until(|c| c.len() == 1).await;
    drop(t); // the line drops
    tokio::time::sleep(Duration::from_millis(200)).await;

    let (mut t, _) = Term::dial(b.port, None, Some(resume)).await;
    let again = t
        .until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::WhosOnline,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await;
    assert_eq!(again, channel, "the same window, on the same channel");
    t.who_until(|c| c.len() == 1).await;
}

impl Term {
    /// Signs in and goes to the main menu.
    async fn sign_in_to_main(&mut self, username: &str, password: &str) {
        self.screen().await;
        self.sign_in(username, password, false).await;
        let ToTerminal::SignedIn { .. } = self.next_main().await else {
            panic!("expected LoggedIn")
        };
        assert_eq!(self.screen().await, "Welcome");
        assert_eq!(self.press("F2").await, "Main menu");
    }

    /// Presses a button that opens a document; its channel and the
    /// document, checked as the terminal checks it.
    async fn open_doc(&mut self, key: &str) -> (u32, String, thea_rtext::Doc) {
        let (hash, control) = (self.hash.expect("screen"), self.button(key));
        self.send(ToServer::Pressed { hash, control }).await;
        let (channel, title) = self
            .until(|m| match m {
                ToTerminal::OpenSlot {
                    channel,
                    kind: SlotKind::Document,
                    title,
                    ..
                } => Some((*channel, title.clone())),
                _ => None,
            })
            .await;
        let cbor = self
            .until(|m| match m {
                ToTerminal::DocumentText { cbor, .. } => Some(cbor.clone()),
                _ => None,
            })
            .await;
        let doc = thea_rtext::Doc::from_cbor(&cbor).expect("a good document");
        (channel, title, doc)
    }
}

#[tokio::test]
async fn documents_open_in_windows_up_to_the_limit() {
    let b = board().await;
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.sign_in_to_main("Night Owl", "correct horse battery").await;

    // The house rules, with the placeholders filled in.
    let (first, title, doc) = t.open_doc("R").await;
    assert_eq!(title, "House rules");
    let text = thea_rtext::plain(&doc);
    assert!(text.starts_with("House rules of Test Board\n"), "{text}");
    assert!(!text.contains('{'), "{text}");

    // Pressing it again brings that window forward: no second one.
    let (hash, control) = (t.hash.expect("screen"), t.button("R"));
    t.send(ToServer::Pressed { hash, control }).await;
    let focused = t
        .until(|m| match m {
            ToTerminal::OpenSlot { .. } => panic!("opened the rules twice"),
            ToTerminal::FocusSlot { channel } => Some(*channel),
            _ => None,
        })
        .await;
    assert_eq!(focused, first);

    // Different documents open side by side, up to 64 windows a session
    // with the main one: a 65th is refused with a message. A main menu of
    // one button per document, d1 to d64, all copies of the rules.
    let docs = b._dir.path().join("documents");
    let rules = std::fs::read(docs.join("rules.rtext")).expect("rules");
    let mut buttons = String::new();
    for i in 1..=64 {
        std::fs::write(docs.join(format!("d{i}.rtext")), &rules).expect("write");
        buttons.push_str(&format!(
            "Button(rect: (0, {y}, 100, 10), style: Hotspot, actions: [Document(name: \"d{i}\", title: \"D{i}\")]),",
            y = i * 10
        ));
    }
    tokio::time::sleep(Duration::from_millis(1100)).await; // a newer mtime
    std::fs::write(
        b._dir.path().join("screens/main.screen/screen.ron"),
        format!(
            r#"Screen(format: 1, title: "Many documents", background: Solid("navy"), items: [{buttons}])"#
        ),
    )
    .expect("write");
    // (Writing the documents may have shown the old menu again first.)
    let mut title = t.screen().await;
    for _ in 0..3 {
        if title == "Many documents" {
            break;
        }
        title = t.screen().await;
    }
    assert_eq!(title, "Many documents");
    let hash = t.hash.expect("screen");
    let max = u32::try_from(thea_proto::msg::MAX_SLOTS).expect("small");
    let mut channels = vec![first];
    for control in 0..max - 2 {
        t.send(ToServer::Pressed { hash, control }).await;
        let channel = t
            .until(|m| match m {
                ToTerminal::OpenSlot {
                    channel,
                    kind: SlotKind::Document,
                    ..
                } => Some(*channel),
                _ => None,
            })
            .await;
        channels.push(channel);
    }
    let control = max - 2;
    t.send(ToServer::Pressed { hash, control }).await;
    let said = t
        .until(|m| match m {
            ToTerminal::OpenSlot { .. } => panic!("opened past the limit"),
            ToTerminal::Dialog {
                kind: thea_proto::msg::DialogKind::Message(text),
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(said.contains("Too many windows"), "{said}");

    // Closing from the terminal frees a window; the server closes the
    // rest when the member says goodbye.
    t.control(ToServer::CloseSlot { channel: first }).await;
    t.send(ToServer::Pressed { hash, control }).await;
    let again = t
        .until(|m| match m {
            ToTerminal::OpenSlot { channel, .. } => Some(*channel),
            _ => None,
        })
        .await;
    assert!(!channels.contains(&again), "a new channel, never one used before");

    // Back to the starter's main menu for the rest.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    std::fs::write(
        b._dir.path().join("screens/main.screen/screen.ron"),
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/screens/main.screen/screen.ron"),
        )
        .expect("read"),
    )
    .expect("write");
    assert_eq!(t.screen().await, "Main menu");

    // A missing document is a message, not a window.
    std::fs::remove_file(b._dir.path().join("documents/announcements.rtext")).expect("rm");
    let (hash, control) = (t.hash.expect("screen"), t.button("N"));
    t.send(ToServer::Pressed { hash, control }).await;
    let said = t
        .until(|m| match m {
            ToTerminal::OpenSlot { .. } => panic!("opened a missing document"),
            ToTerminal::Dialog {
                kind: thea_proto::msg::DialogKind::Message(text),
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(said, "That document is not on this board.");
}

#[tokio::test]
async fn documents_bring_their_pictures_and_the_picker_lists_them() {
    use thea_rtext::{Align, Block, Doc, Source};
    let b = board().await;
    let docs = b._dir.path().join("documents");
    std::fs::create_dir_all(docs.join("pictures")).expect("mkdir");
    let gate = b"not really a png, but bytes all the same".to_vec();
    std::fs::write(docs.join("pictures/gate.png"), &gate).expect("write");
    std::fs::write(docs.join("pictures/notes.txt"), "not a picture").expect("write");
    std::fs::write(b._dir.path().join("secret.png"), "outside").expect("write");
    #[cfg(unix)]
    std::os::unix::fs::symlink(b._dir.path().join("secret.png"), docs.join("pictures/link.png"))
        .expect("link");
    let image = |name: &str| Block::Image {
        source: Source::Asset(name.into()),
        alt: String::new(),
        align: Align::Center,
    };
    let doc = Doc::new(vec![
        image("gate.png"),
        image("link.png"),
        image("gone.png"),
        image("gate.png"),
    ]);
    std::fs::write(docs.join("announcements.rtext"), doc.to_ron()).expect("write");

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.sign_in_to_main("Night Owl", "correct horse battery").await;
    let (hash, control) = (t.hash.expect("screen"), t.button("N"));
    t.send(ToServer::Pressed { hash, control }).await;
    // Only the picture that is there and inside the folder, once.
    let pictures = t
        .until(|m| match m {
            ToTerminal::DocumentText { pictures, .. } => Some(pictures.clone()),
            _ => None,
        })
        .await;
    let want = thea_screen::AssetHash::of(&gate);
    assert_eq!(pictures, vec![("gate.png".to_string(), want)]);
    t.send(ToServer::GetAsset { hash: want }).await;
    let data = t
        .until(|m| match m {
            ToTerminal::Asset { hash, data, .. } if *hash == want => Some(data.clone()),
            _ => None,
        })
        .await;
    assert_eq!(data, gate);

    // The picker's list: pictures only, nothing from outside the folder.
    t.control(ToServer::ListPictures).await;
    let list = t
        .until(|m| match m {
            ToTerminal::PictureList { pictures } => Some(pictures.clone()),
            _ => None,
        })
        .await;
    assert_eq!(list, vec![("gate.png".to_string(), want)]);
}

// ----- forums (plan-m4.md §4.4) -------------------------------------------

use thea_proto::forum::{ForumAsk, ForumNews, TopicChange};

fn body(text: &str) -> Vec<u8> {
    thea_rtext::Doc::new(vec![thea_rtext::Block::Para {
        align: thea_rtext::Align::Left,
        runs: vec![thea_rtext::Run::plain(text)],
    }])
    .to_cbor()
}

impl Term {
    /// From the main menu: Forums, then General; the window's channel.
    async fn open_forums(&mut self) -> u32 {
        assert_eq!(self.press("F").await, "Forums");
        let (hash, control) = (self.hash.expect("screen"), self.button("G"));
        self.send(ToServer::Pressed { hash, control }).await;
        self.until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Forums,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await
    }

    async fn forum(&mut self, channel: u32, ask: ForumAsk) {
        self.conn
            .send(channel, &ToServer::Forum(ask), true)
            .await
            .expect("send");
    }

    /// Reads forum news until `want` picks one.
    async fn news<T>(&mut self, mut want: impl FnMut(&ForumNews) -> Option<T>) -> T {
        self.until(|m| match m {
            ToTerminal::Forum(n) => want(n),
            _ => None,
        })
        .await
    }

    async fn forums(&mut self) -> Vec<thea_proto::forum::ForumInfo> {
        self.news(|n| match n {
            ForumNews::Forums(c) => Some(c.clone()),
            _ => None,
        })
        .await
    }

    async fn topics(&mut self) -> Vec<thea_proto::forum::TopicInfo> {
        self.news(|n| match n {
            ForumNews::Topics { topics, .. } => Some(topics.clone()),
            _ => None,
        })
        .await
    }

    async fn topic(&mut self) -> (thea_proto::forum::TopicInfo, Vec<thea_proto::forum::MessageInfo>) {
        self.news(|n| match n {
            ForumNews::Topic { topic, messages, .. } => Some((topic.clone(), messages.clone())),
            _ => None,
        })
        .await
    }

    async fn refused(&mut self) -> String {
        self.news(|n| match n {
            ForumNews::Refused(why) => Some(why.clone()),
            _ => None,
        })
        .await
    }
}

async fn member(b: &TestBoard, username: &str) {
    b.running
        .board
        .store
        .create_user(username, "correct horse battery", false)
        .await
        .expect("user");
}

/// Gives a member keys for private messages (stand-ins: the board only
/// checks that there are some).
async fn keys_for(b: &TestBoard, username: &str) {
    let store = &b.running.board.store;
    let u = store.user_by_username(username).await.expect("db").expect("user");
    store
        .put_keys(u.id, "age1standin", &[7u8; 32])
        .await
        .expect("keys");
}

#[tokio::test]
async fn forums_post_reply_and_count_unread_for_two_visitors() {
    let b = board().await;
    member(&b, "Pat").await;
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    let lc = owl.open_forums().await;
    let confs = owl.forums().await;
    assert_eq!(confs.len(), 1);
    assert_eq!(
        (confs[0].name.as_str(), confs[0].title.as_str()),
        ("main", "General")
    );
    let general = confs[0].id;
    assert!(owl.topics().await.is_empty());

    // A new topic, addressed to Pat.
    owl.forum(
        lc,
        ForumAsk::NewTopic {
            forum: general,
            title: "Welcome".into(),
            body: body("Hello, everyone."),
            to: Some("pat".into()),
        },
    )
    .await;
    let (topic, msgs) = owl.topic().await;
    assert_eq!((topic.title.as_str(), topic.messages), ("Welcome", 1));
    assert_eq!(msgs[0].to.as_deref(), Some("Pat"));
    assert!(msgs[0].editable && msgs[0].deletable && !msgs[0].new);
    // An empty message and an unknown addressee are refused.
    owl.forum(
        lc,
        ForumAsk::Reply {
            topic: topic.id,
            parent: None,
            body: body("  "),
            to: None,
        },
    )
    .await;
    assert_eq!(owl.refused().await, "The message is empty.");
    owl.forum(
        lc,
        ForumAsk::Reply {
            topic: topic.id,
            parent: None,
            body: body("x"),
            to: Some("Nobody".into()),
        },
    )
    .await;
    assert_eq!(owl.refused().await, "There is no member called Nobody.");

    // Pat sees one unread message, reads it, and replies to it.
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pc = pat.open_forums().await;
    assert_eq!(pat.forums().await[0].unread, 1);
    assert_eq!(pat.topics().await[0].unread, 1);
    pat.forum(pc, ForumAsk::NextUnread { forum: general }).await;
    let (_, msgs) = pat.topic().await;
    assert!(msgs[0].new, "new to Pat");
    assert!(!msgs[0].editable && !msgs[0].deletable, "not Pat's to change");
    assert_eq!(pat.topics().await[0].unread, 0, "read now");
    pat.forum(pc, ForumAsk::NextUnread { forum: general }).await;
    pat.news(|n| matches!(n, ForumNews::AllRead).then_some(())).await;
    pat.forum(
        pc,
        ForumAsk::Reply {
            topic: topic.id,
            parent: Some(msgs[0].id),
            body: body("Thanks, Owl."),
            to: None,
        },
    )
    .await;
    let (_, msgs) = pat.topic().await;
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[1].parent, Some(msgs[0].id));
    assert_eq!(msgs[1].author, "Pat");

    // Owl has one unread now; marking all read clears it.
    owl.forum(lc, ForumAsk::Topics { forum: general }).await;
    assert_eq!(owl.topics().await[0].unread, 1);
    owl.forum(lc, ForumAsk::MarkAllRead { forum: general }).await;
    assert_eq!(owl.forums().await[0].unread, 0);

    // Pat edits the reply (inside the 15 minutes) but cannot delete
    // Owl's message (delete_any is off by default).
    pat.forum(
        pc,
        ForumAsk::Edit {
            message: msgs[1].id,
            body: body("Thanks a lot, Owl."),
        },
    )
    .await;
    let (_, after) = pat.topic().await;
    assert!(after[1].edited_at.is_some());
    pat.forum(pc, ForumAsk::Delete { message: msgs[0].id }).await;
    assert_eq!(pat.refused().await, "You may not delete that message.");
    // Pat deletes their own.
    pat.forum(pc, ForumAsk::Delete { message: msgs[1].id }).await;
    let (_, after) = pat.topic().await;
    assert!(after[1].deleted && after[1].body.is_empty());
    assert_eq!(logged(&b, "post", 1).await, ["Night Owl: new topic \"Welcome\""]);
    assert_eq!(logged(&b, "reply", 1).await, ["Pat: reply in \"Welcome\""]);
}

#[tokio::test]
async fn a_forum_closed_by_permission_is_hidden_and_a_moderator_locks_topics() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let staff = store.create_forum("staff", "Staff room").await.expect("conf");
    store
        .set_permission(thea_store::permissions::Scope::Forum(staff.id), "read", "sysop")
        .await
        .expect("perm");

    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    let lc = owl.open_forums().await;
    assert_eq!(owl.forums().await.len(), 2, "the admin sees both");
    let general = owl.topics().await;
    assert!(general.is_empty());
    let main = store.forum_by_name("main").await.expect("db").expect("main").id;
    owl.forum(
        lc,
        ForumAsk::NewTopic {
            forum: main,
            title: "Rules".into(),
            body: body("Be kind."),
            to: None,
        },
    )
    .await;
    let (topic, _) = owl.topic().await;

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pc = pat.open_forums().await;
    let confs = pat.forums().await;
    assert_eq!(confs.len(), 1, "Pat never sees the staff room");
    assert_eq!(confs[0].name, "main");
    pat.forum(pc, ForumAsk::Topics { forum: staff.id }).await;
    assert_eq!(pat.refused().await, "That forum is not open to you.");
    pat.forum(
        pc,
        ForumAsk::NewTopic {
            forum: staff.id,
            title: "Hi".into(),
            body: body("x"),
            to: None,
        },
    )
    .await;
    assert_eq!(pat.refused().await, "You may not start topics in this forum.");

    // Only moderators lock; a locked topic takes no replies but theirs.
    pat.forum(
        pc,
        ForumAsk::Moderate {
            topic: topic.id,
            change: TopicChange::Lock(true),
        },
    )
    .await;
    assert_eq!(pat.refused().await, "Only moderators can do that.");
    owl.forum(
        lc,
        ForumAsk::Moderate {
            topic: topic.id,
            change: TopicChange::Lock(true),
        },
    )
    .await;
    let (locked, _) = owl.topic().await;
    assert!(locked.locked);
    pat.forum(
        pc,
        ForumAsk::Reply {
            topic: topic.id,
            parent: None,
            body: body("Me too"),
            to: None,
        },
    )
    .await;
    assert_eq!(pat.refused().await, "This topic is locked.");
    owl.forum(
        lc,
        ForumAsk::Reply {
            topic: topic.id,
            parent: None,
            body: body("Noted."),
            to: None,
        },
    )
    .await;
    let (_, msgs) = owl.topic().await;
    assert_eq!(msgs.len(), 2);

    // A forum request on a channel that is not a Forums window is ignored
    // (and counted against the member).
    pat.forum(SCREEN, ForumAsk::Forums).await;
    pat.forum(pc, ForumAsk::Topics { forum: main }).await;
    let first = pat
        .news(|n| match n {
            ForumNews::Forums(_) => Some(false),
            ForumNews::Topics { .. } => Some(true),
            _ => None,
        })
        .await;
    assert!(first, "the request on the wrong channel got no answer");
}

// ----- live events (M4 step 4.5) ---------------------------------------

use thea_proto::live::{ChatAnswer, NoticeKind};

impl Term {
    /// Reads until a notice of `kind`; its text.
    async fn notice(&mut self, kind: NoticeKind) -> String {
        self.until(|m| match m {
            ToTerminal::Notify(n) if n.kind == kind => Some(n.text.clone()),
            _ => None,
        })
        .await
    }

    /// Reads until a page arrives: (page, from, note, admin).
    async fn chat_requested(&mut self) -> (u64, String, String, bool) {
        self.until(|m| match m {
            ToTerminal::ChatRequested {
                page,
                from,
                note,
                admin,
            } => Some((*page, from.clone(), note.clone(), *admin)),
            _ => None,
        })
        .await
    }

    async fn page(&mut self, connection: u32, note: &str) {
        self.control(ToServer::ChatRequest {
            connection,
            note: note.into(),
        })
        .await;
    }

    async fn answer_chat_request(&mut self, page: u64, answer: ChatAnswer) {
        self.control(ToServer::ChatAnswer { page, answer }).await;
    }

    /// Presses F5 ("Chat with admin" in the footer).
    async fn ask_admin_to_chat(&mut self) {
        let hash = self.hash.expect("screen");
        self.send(ToServer::Key {
            hash,
            key: "F5".into(),
        })
        .await;
    }

    /// Reads until a dialog; its id and kind.
    async fn dialog(&mut self) -> (u32, thea_proto::msg::DialogKind) {
        self.until(|m| match m {
            ToTerminal::Dialog { id, kind } => Some((*id, kind.clone())),
            _ => None,
        })
        .await
    }
}

#[tokio::test]
async fn pages_are_accepted_refused_and_blocked_by_do_not_disturb() {
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    let who = b.running.board.who(Some(2));
    assert_eq!(
        (who[1].username.as_str(), who[1].you, who[0].you),
        ("Ann", true, false)
    );

    // Without keys on both sides a private chat could never connect.
    pat.page(2, "").await;
    let told = pat.notice(NoticeKind::ChatRequest).await;
    assert!(told.contains("Private chats need your keys"), "{told}");
    keys_for(&b, "Pat").await;
    pat.page(2, "").await;
    let told = pat.notice(NoticeKind::ChatRequest).await;
    assert!(told.contains("Ann has not set up keys"), "{told}");
    keys_for(&b, "Ann").await;

    // Accepted: a private chat opens on both sides.
    pat.page(2, "chess?\u{7}").await;
    assert_eq!(pat.notice(NoticeKind::ChatRequest).await, "Asking Ann to chat…");
    let (page, from, note, admin) = ann.chat_requested().await;
    assert_eq!((from.as_str(), note.as_str(), admin), ("Pat", "chess?", false));
    ann.answer_chat_request(page, ChatAnswer::Accept).await;
    let told = pat.notice(NoticeKind::ChatRequest).await;
    assert_eq!(told, "Ann accepted your chat request.");
    ann.private_window().await;
    // The same page cannot be answered twice.
    ann.answer_chat_request(page, ChatAnswer::Refuse).await;

    // Refused.
    pat.page(2, "").await;
    pat.notice(NoticeKind::ChatRequest).await;
    let (page, ..) = ann.chat_requested().await;
    ann.answer_chat_request(page, ChatAnswer::Refuse).await;
    assert_eq!(
        pat.notice(NoticeKind::ChatRequest).await,
        "Ann can't chat right now."
    );

    // "Do not disturb" from the page itself...
    pat.page(2, "").await;
    pat.notice(NoticeKind::ChatRequest).await;
    let (page, ..) = ann.chat_requested().await;
    ann.answer_chat_request(page, ChatAnswer::DoNotDisturb).await;
    ann.until(|m| matches!(m, ToTerminal::DoNotDisturb(true)).then_some(()))
        .await;
    let busy = "Ann does not want to be disturbed right now.";
    assert_eq!(pat.notice(NoticeKind::ChatRequest).await, busy);
    assert!(b.running.board.who(None)[1].busy, "who's-online shows it");

    // ...turns the next page away before it rings.
    pat.page(2, "please").await;
    assert_eq!(pat.notice(NoticeKind::ChatRequest).await, busy);
    assert!(
        ann.sync()
            .await
            .iter()
            .all(|m| !matches!(m, ToTerminal::ChatRequested { .. }))
    );

    // Off again; a page that rings while its pager leaves goes away.
    ann.control(ToServer::DoNotDisturb(false)).await;
    ann.until(|m| matches!(m, ToTerminal::DoNotDisturb(false)).then_some(()))
        .await;
    pat.page(1, "").await;
    assert_eq!(
        pat.notice(NoticeKind::ChatRequest).await,
        "You can't ask yourself to chat."
    );
    pat.page(2, "").await;
    let (page, ..) = ann.chat_requested().await;
    pat.control(ToServer::Bye { reason: "bye".into() }).await;
    let over = ann
        .until(|m| match m {
            ToTerminal::ChatRequestOver { page } => Some(*page),
            _ => None,
        })
        .await;
    assert_eq!(over, page);
    assert_eq!(logged(&b, "chat_request", 4).await, ["Pat: asked Ann to chat"; 4]);
}

#[tokio::test]
async fn paging_the_admin_follows_paging_hours() {
    let b = board().await;
    let store = &b.running.board.store;
    member(&b, "Pat").await;
    keys_for(&b, "Pat").await;
    keys_for(&b, "Night Owl").await;
    store
        .set_setting("board.time_zone", "\"UTC\"")
        .await
        .expect("zone");
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;

    // Any hour by default: the admin's terminal rings.
    pat.ask_admin_to_chat().await;
    assert_eq!(
        pat.notice(NoticeKind::ChatRequest).await,
        "Asking the admin to chat…"
    );
    let (page, from, _, admin) = owl.chat_requested().await;
    assert_eq!((from.as_str(), admin), ("Pat", true));
    owl.answer_chat_request(page, ChatAnswer::Accept).await;
    assert!(
        pat.notice(NoticeKind::ChatRequest)
            .await
            .starts_with("The admin (Night Owl) accepted your chat request.")
    );

    // Hours that include now ring too (written as the admin tool writes them).
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::UTC);
    let at = |h: i64| format!("{:02}:00", (i64::from(now.hour()) + h).rem_euclid(24));
    let hours = format!("\"{}-{}\"", at(-1), at(2));
    store.set_setting("chat.hours", &hours).await.expect("hours");
    pat.ask_admin_to_chat().await;
    assert_eq!(
        pat.notice(NoticeKind::ChatRequest).await,
        "Asking the admin to chat…"
    );
    let (page, ..) = owl.chat_requested().await;
    owl.answer_chat_request(page, ChatAnswer::Refuse).await;
    assert_eq!(
        pat.notice(NoticeKind::ChatRequest).await,
        "The admin can't chat right now."
    );

    // Outside the hours: an offer to leave a message, which is kept.
    let hours = format!("\"{}-{}\"", at(2), at(4));
    store.set_setting("chat.hours", &hours).await.expect("hours");
    pat.ask_admin_to_chat().await;
    let (id, kind) = pat.dialog().await;
    let thea_proto::msg::DialogKind::Ask { text, .. } = kind else {
        panic!("expected Ask, got {kind:?}")
    };
    assert!(text.contains("not taking chat requests at this hour"), "{text}");
    pat.send(ToServer::Reply {
        dialog: id,
        text: "Could I have upload access?".into(),
    })
    .await;
    let (_, kind) = pat.dialog().await;
    assert!(format!("{kind:?}").contains("Thanks"), "{kind:?}");
    let left = store.admin_messages().await.expect("messages");
    assert_eq!(left.len(), 1);
    assert_eq!(
        (left[0].from_username.as_str(), left[0].body.as_str()),
        ("Pat", "Could I have upload access?")
    );

    // In hours, but the admin does not want to be disturbed: nobody rings.
    store
        .set_setting("chat.hours", "\"always\"")
        .await
        .expect("hours");
    owl.control(ToServer::DoNotDisturb(true)).await;
    owl.until(|m| matches!(m, ToTerminal::DoNotDisturb(true)).then_some(()))
        .await;
    pat.ask_admin_to_chat().await;
    let (id, kind) = pat.dialog().await;
    assert!(format!("{kind:?}").contains("not on right now"), "{kind:?}");
    // Cancelled: nothing is kept.
    pat.send(ToServer::Answer {
        dialog: id,
        yes: false,
    })
    .await;
    pat.sync().await;
    assert_eq!(store.admin_messages().await.expect("messages").len(), 1);
    assert_eq!(
        logged(&b, "admin_chat_request", 3).await,
        [
            "Pat: asked the admin to chat",
            "Pat: asked the admin to chat",
            "Pat: left a message for the admin"
        ]
    );
}

#[tokio::test]
async fn a_broadcast_reaches_every_visitor() {
    let b = board().await;
    let store = &b.running.board.store;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;

    store
        .broadcast("Back up in ten minutes.", None)
        .await
        .expect("broadcast");
    assert_eq!(pat.notice(NoticeKind::Broadcast).await, "Back up in ten minutes.");
    assert_eq!(ann.notice(NoticeKind::Broadcast).await, "Back up in ten minutes.");

    // To one member only: Pat's next broadcast is the one after it.
    let ann_id = store
        .user_by_username("Ann")
        .await
        .expect("user")
        .expect("Ann")
        .id;
    store
        .broadcast("Ann, your upload is in.", Some(ann_id))
        .await
        .expect("broadcast");
    assert_eq!(ann.notice(NoticeKind::Broadcast).await, "Ann, your upload is in.");
    store.broadcast("Thanks, all.", None).await.expect("broadcast");
    assert_eq!(pat.notice(NoticeKind::Broadcast).await, "Thanks, all.");
}

#[tokio::test]
async fn an_addressed_forum_message_tells_its_reader() {
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    let ac = ann.open_forums().await;
    let general = ann.forums().await[0].id;
    ann.forum(
        ac,
        ForumAsk::NewTopic {
            forum: general,
            title: "Saturday meet".into(),
            body: body("Are you coming?"),
            to: Some("Pat".into()),
        },
    )
    .await;
    assert_eq!(
        pat.notice(NoticeKind::Forum).await,
        "Ann wrote to you in General: \u{201c}Saturday meet\u{201d}"
    );
}

// ----- chat rooms (M4 step 4.6) -----------------------------------------

use thea_proto::chat::{ChatAsk, ChatLine, ChatNews, LineKind};

impl Term {
    /// From the main menu: Chat, then the button `key`; the window's channel.
    async fn open_room(&mut self, key: &str) -> u32 {
        assert_eq!(self.press("C").await, "Chat");
        let (hash, control) = (self.hash.expect("screen"), self.button(key));
        self.send(ToServer::Pressed { hash, control }).await;
        self.until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Chat,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await
    }

    async fn chat_news<T>(&mut self, mut want: impl FnMut(&ChatNews) -> Option<T>) -> T {
        self.until(|m| match m {
            ToTerminal::Chat(n) => want(n),
            _ => None,
        })
        .await
    }

    /// The room as sent on opening: (people, backlog).
    async fn room(&mut self) -> (Vec<String>, Vec<ChatLine>) {
        self.chat_news(|n| match n {
            ChatNews::Room { people, backlog, .. } => Some((people.clone(), backlog.clone())),
            _ => None,
        })
        .await
    }

    async fn line(&mut self) -> ChatLine {
        self.chat_news(|n| match n {
            ChatNews::Line(l) => Some(l.clone()),
            _ => None,
        })
        .await
    }

    async fn people(&mut self) -> Vec<String> {
        self.chat_news(|n| match n {
            ChatNews::People(p) => Some(p.clone()),
            _ => None,
        })
        .await
    }

    async fn say(&mut self, channel: u32, text: &str) {
        self.conn
            .send(channel, &ToServer::Chat(ChatAsk::Say(text.into())), true)
            .await
            .expect("send");
    }
}

#[tokio::test]
async fn two_visitors_talk_and_a_closed_room_keeps_a_third_out() {
    let b = board().await;
    let store = &b.running.board.store;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pc = pat.open_room("L").await;
    assert_eq!(pat.room().await, (vec!["Pat".to_string()], Vec::new()));
    // Whoever comes in sees their own arrival, as everyone else does.
    assert_eq!(pat.line().await.text, "Pat came in.");

    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    let ac = ann.open_room("L").await;
    assert_eq!(ann.room().await.0, ["Ann", "Pat"]);
    assert_eq!(ann.line().await.text, "Ann came in.");
    let came = pat.line().await;
    assert_eq!(
        (came.kind, came.text.as_str()),
        (LineKind::Joined, "Ann came in.")
    );
    assert_eq!(pat.people().await, ["Ann", "Pat"]);

    // A line reaches both; a mention also tells Pat with a notice.
    ann.say(ac, "hello @pat\u{7}").await;
    for t in [&mut pat, &mut ann] {
        let l = t.line().await;
        assert_eq!(
            (l.from.as_str(), l.kind, l.text.as_str()),
            ("Ann", LineKind::Said, "hello @pat")
        );
    }
    assert_eq!(
        pat.notice(NoticeKind::Chat).await,
        "Ann mentioned you in Lobby: \u{201c}hello @pat\u{201d}"
    );
    pat.say(pc, "/me waves").await;
    let l = ann.line().await;
    assert_eq!(
        (l.from.as_str(), l.kind, l.text.as_str()),
        ("Pat", LineKind::Action, "waves")
    );

    // The games room is for admins: Ann is kept out, Night Owl comes in.
    store
        .set_room_access("games", Some("sysop"))
        .await
        .expect("access");
    let (hash, control) = (ann.hash.expect("screen"), ann.button("G"));
    ann.send(ToServer::Pressed { hash, control }).await;
    let (_, kind) = ann.dialog().await;
    assert!(format!("{kind:?}").contains("not open to you"), "{kind:?}");

    // A room that keeps a log shows a latecomer its last lines.
    store.set_room_log("lobby", true).await.expect("log");
    // The first line after the change is held back: Pat is told the room
    // keeps a log now, and says it again knowing so.
    pat.say(pc, "this one is kept").await;
    let note = pat
        .chat_news(|n| match n {
            ChatNews::Line(l) if l.kind == LineKind::Board => Some(l.text.clone()),
            _ => None,
        })
        .await;
    assert!(note.starts_with("This room keeps a log now"), "{note}");
    pat.say(pc, "this one is kept").await;
    let kept = ann.line().await;
    assert_eq!(kept.text, "this one is kept");
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    let gc = owl.open_room("G").await;
    assert_eq!(owl.room().await.0, ["Night Owl"]);
    owl.control(ToServer::CloseSlot { channel: gc }).await;
    assert_eq!(owl.press("M").await, "Main menu");
    owl.open_room("L").await;
    let (people, backlog) = owl.room().await;
    assert_eq!(people, ["Ann", "Night Owl", "Pat"]);
    assert_eq!(backlog.len(), 1);
    assert_eq!(
        (backlog[0].from.as_str(), backlog[0].text.as_str()),
        ("Pat", "this one is kept")
    );

    // Ann closes her window: the others see her go.
    ann.control(ToServer::CloseSlot { channel: ac }).await;
    let left = pat
        .chat_news(|n| match n {
            ChatNews::Line(l) if l.kind == LineKind::Left => Some(l.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(left, "Ann left.");
    pat.until(|m| {
        matches!(m, ToTerminal::Chat(ChatNews::People(p)) if p == &["Night Owl", "Pat"]).then_some(())
    })
    .await;

    // The admin closes the Lobby to members from the configuration app
    // (which logs the change): Pat is put out at once, Night Owl stays.
    store
        .set_room_access("lobby", Some("sysop"))
        .await
        .expect("access");
    store
        .log_activity(&thea_store::activity::Entry::new(
            thea_store::activity::Kind::Setting,
            None,
            "room lobby open to members for whom admin",
        ))
        .await
        .expect("log");
    pat.until(|m| matches!(m, ToTerminal::CloseSlot { channel } if *channel == pc).then_some(()))
        .await;
    let (_, kind) = pat.dialog().await;
    assert!(
        format!("{kind:?}").contains("Lobby is not open to you any more"),
        "{kind:?}"
    );
    let left = owl
        .chat_news(|n| match n {
            ChatNews::Line(l) if l.kind == LineKind::Left => Some(l.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(left, "Ann left.");
    let left = owl
        .chat_news(|n| match n {
            ChatNews::Line(l) if l.kind == LineKind::Left => Some(l.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(left, "Pat left.");
}

#[tokio::test]
async fn the_flood_limit_holds_back_a_fast_talker() {
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pc = pat.open_room("L").await;
    pat.room().await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    ann.open_room("L").await;
    ann.room().await;
    assert_eq!(ann.line().await.text, "Ann came in.");

    // Five lines in ten seconds pass (the default); the sixth does not.
    for i in 1..=6 {
        pat.say(pc, &format!("line {i}")).await;
    }
    let slow = pat
        .chat_news(|n| match n {
            ChatNews::Line(l) if l.kind == LineKind::Board => Some(l.text.clone()),
            _ => None,
        })
        .await;
    assert!(
        slow.starts_with("Slow down: at most 5 lines in 10 seconds."),
        "{slow}"
    );
    for i in 1..=5 {
        assert_eq!(ann.line().await.text, format!("line {i}"));
    }
    let heard: Vec<String> = ann
        .sync()
        .await
        .into_iter()
        .filter_map(|m| match m {
            ToTerminal::Chat(ChatNews::Line(l)) => Some(l.text),
            _ => None,
        })
        .collect();
    assert!(heard.is_empty(), "the sixth line went nowhere: {heard:?}");
}

// ----- keys for private messages (M4 step 4.7) --------------------------

use thea_proto::keys::{MyKeys, PublicKeys as WireKeys};

impl Term {
    async fn my_keys(&mut self) -> MyKeys {
        self.until(|m| match m {
            ToTerminal::MyKeys(k) => Some(k.clone()),
            ToTerminal::KeysRefused(why) => panic!("refused: {why}"),
            _ => None,
        })
        .await
    }
}

fn wire(k: &thea_e2e::PublicKeys) -> WireKeys {
    WireKeys {
        enc: k.enc.clone(),
        sign: k.sign.clone(),
    }
}

fn plain(k: &WireKeys) -> thea_e2e::PublicKeys {
    thea_e2e::PublicKeys {
        enc: k.enc.clone(),
        sign: k.sign.clone(),
    }
}

#[tokio::test]
async fn keys_are_kept_backed_up_restored_and_checked() {
    use thea_e2e::{Contacts, Identity, Seen, Work, make_backup, open_backup, safety_number};
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;

    // A first sign-in: no keys on the board yet.
    pat.control(ToServer::GetMyKeys).await;
    let mine = pat.my_keys().await;
    assert!(mine.allowed && mine.keys.is_none() && mine.backup.is_none());

    // The terminal makes keys and a backup; the board keeps both.
    let id = Identity::generate().expect("keys");
    pat.control(ToServer::PutKeys(wire(&id.public()))).await;
    assert_eq!(pat.my_keys().await.keys, Some(wire(&id.public())));
    let code = thea_e2e::recovery_code().expect("code");
    let blob = make_backup(&id, "lantern by the harbor", Some(&code), Work::LIGHT).expect("backup");
    pat.control(ToServer::PutKeyBackup(blob)).await;
    let kept = pat.my_keys().await.backup.expect("a backup");

    // On another computer: the backup opens with the passphrase or the
    // code, and not with anything else.
    assert_eq!(
        open_backup(&kept, "lantern by the harbor")
            .expect("opens")
            .0
            .public(),
        id.public()
    );
    assert_eq!(open_backup(&kept, &code).expect("opens").0.public(), id.public());
    assert!(open_backup(&kept, "correct horse battery").is_err());

    // Nonsense keys are refused.
    pat.control(ToServer::PutKeys(WireKeys {
        enc: "age1pqnotakey".into(),
        sign: vec![1, 2, 3],
    }))
    .await;
    let why = pat
        .until(|m| match m {
            ToTerminal::KeysRefused(w) => Some(w.clone()),
            _ => None,
        })
        .await;
    assert_eq!(why, "Those are not valid public keys.");

    // Ann fetches Pat's keys; both work out the same safety number.
    let ann_id = Identity::generate().expect("keys");
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    ann.control(ToServer::PutKeys(wire(&ann_id.public()))).await;
    ann.my_keys().await;
    let fetch = || ToServer::GetKeys {
        usernames: vec!["pat".into(), "Nobody".into()],
    };
    ann.control(fetch()).await;
    let keys = ann
        .until(|m| match m {
            ToTerminal::Keys { keys } => Some(keys.clone()),
            _ => None,
        })
        .await;
    assert_eq!(keys[0].0, "Pat", "the board's spelling");
    assert_eq!(keys[1], ("Nobody".to_string(), None));
    let pats = plain(keys[0].1.as_ref().expect("Pat's keys"));
    let mut contacts = Contacts::default();
    assert_eq!(contacts.see("Pat", &pats), Seen::New);
    assert_eq!(
        safety_number(&ann_id.public(), &pats),
        safety_number(&id.public(), &ann_id.public())
    );

    // Pat makes new keys (lost the old ones): Ann's terminal notices.
    let new = Identity::generate().expect("keys");
    pat.control(ToServer::PutKeys(wire(&new.public()))).await;
    pat.my_keys().await;
    ann.control(fetch()).await;
    let keys = ann
        .until(|m| match m {
            ToTerminal::Keys { keys } => Some(keys.clone()),
            _ => None,
        })
        .await;
    let seen = contacts.see("Pat", &plain(keys[0].1.as_ref().expect("keys")));
    assert_eq!(seen, Seen::Changed { was: pats });
}

// ----- mail (M4 step 4.8) ------------------------------------------------

use thea_e2e::letter::{Letter, Signer, open as open_letter, seal};
use thea_proto::mail::{MailAsk, MailFolder, MailItem, MailNews, Recipient};

impl Term {
    /// Main menu → Mail → "Open my mail": the Mail window's channel.
    async fn open_mail(&mut self) -> u32 {
        assert_eq!(self.press("M").await, "Mail");
        let (hash, control) = (self.hash.expect("screen"), self.button("O"));
        self.send(ToServer::Pressed { hash, control }).await;
        self.until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Mail,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await
    }

    async fn mail(&mut self, channel: u32, ask: MailAsk) {
        self.conn
            .send(channel, &ToServer::Mail(ask), true)
            .await
            .expect("send");
    }

    async fn mail_news<T>(&mut self, mut want: impl FnMut(&MailNews) -> Option<T>) -> T {
        self.until(|m| match m {
            ToTerminal::Mail(n) => want(n),
            _ => None,
        })
        .await
    }

    async fn folder(&mut self, channel: u32, f: MailFolder) -> Vec<MailItem> {
        self.mail(channel, MailAsk::Folder(f)).await;
        self.mail_news(|n| match n {
            MailNews::Folder { items, .. } => Some(items.clone()),
            _ => None,
        })
        .await
    }

    async fn unread(&mut self) -> u32 {
        self.until(|m| match m {
            ToTerminal::UnreadMail(n) => Some(*n),
            _ => None,
        })
        .await
    }

    /// Asks for and reads the member's own keys.
    async fn my_keys_now(&mut self) -> MyKeys {
        self.control(ToServer::GetMyKeys).await;
        self.my_keys().await
    }

    /// Makes and sends keys; the identity.
    async fn make_keys(&mut self) -> thea_e2e::Identity {
        let id = thea_e2e::Identity::generate().expect("keys");
        self.control(ToServer::PutKeys(wire(&id.public()))).await;
        self.my_keys().await;
        id
    }
}

#[tokio::test]
async fn private_mail_is_sealed_delivered_and_unreadable_on_the_board() {
    let b = board().await;
    for h in ["Pat", "Ann", "Bob", "Eve"] {
        member(&b, h).await;
    }
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pat_id = pat.make_keys().await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    let ann_id = ann.make_keys().await;
    // Ann keeps a backup, as her terminal would.
    let backup =
        thea_e2e::make_backup(&ann_id, "harbor lights at dusk", None, thea_e2e::Work::LIGHT).expect("backup");
    ann.control(ToServer::PutKeyBackup(backup)).await;
    ann.my_keys().await;
    let (mut eve, _) = Term::dial(b.port, None, None).await;
    eve.sign_in_to_main("Eve", "correct horse battery").await;
    let eve_id = eve.make_keys().await;
    let bob = b
        .running
        .board
        .store
        .user_by_username("Bob")
        .await
        .expect("db")
        .expect("Bob");

    // Pat asks for the recipients' keys: Ann has them, Bob not yet, and
    // there is nobody called Nobody.
    let pc = pat.open_mail().await;
    assert!(pat.folder(pc, MailFolder::Inbox).await.is_empty());
    pat.mail(
        pc,
        MailAsk::Recipients {
            usernames: vec!["ann".into(), "Bob".into(), "Nobody".into(), "Eve".into()],
        },
    )
    .await;
    let found = pat
        .mail_news(|n| match n {
            MailNews::Recipients(r) => Some(r.clone()),
            _ => None,
        })
        .await;
    assert_eq!(found[0].1.as_deref(), Some("Ann"), "the board's spelling");
    assert!(matches!(found[1].2, Recipient::NoKeys));
    assert_eq!(
        (found[2].1.clone(), found[2].2.clone()),
        (None, Recipient::Unknown)
    );
    let keys = |r: &Recipient| match r {
        Recipient::Keys(k) => plain(k),
        other => panic!("no keys: {other:?}"),
    };

    // A letter to Bob is refused: he has no keys yet.
    let to_bob = Letter {
        from: "Pat".into(),
        to: vec!["Bob".into()],
        subject: "Hello".into(),
        body: body("Hi Bob"),
        at: 0,
        attachments: Vec::new(),
    };
    let sealed = seal(&to_bob, &pat_id, &[]).expect("seal");
    pat.mail(
        pc,
        MailAsk::Send {
            to: vec!["Bob".into()],
            envelope: sealed,
            attachments: Vec::new(),
        },
    )
    .await;
    let why = pat
        .mail_news(|n| match n {
            MailNews::Refused(w) => Some(w.clone()),
            _ => None,
        })
        .await;
    assert!(why.contains("Bob has not set up private mail"), "{why}");

    // To Ann and Eve: both are told at once, and the subject and body
    // never reach the board's files.
    let letter = Letter {
        from: "Pat".into(),
        to: vec!["Ann".into(), "Eve".into()],
        subject: "Marmalade recipe".into(),
        body: body("Seville oranges, sugar and patience"),
        at: thea_store::now(),
        attachments: Vec::new(),
    };
    let sealed = seal(&letter, &pat_id, &[keys(&found[0].2), keys(&found[3].2)]).expect("seal");
    pat.mail(
        pc,
        MailAsk::Send {
            to: vec!["Ann".into(), "Eve".into()],
            envelope: sealed,
            attachments: Vec::new(),
        },
    )
    .await;
    pat.mail_news(|n| matches!(n, MailNews::Sent).then_some(())).await;
    assert_eq!(ann.notice(NoticeKind::Mail).await, "New mail from Pat.");
    assert_eq!(ann.unread().await, 1);
    assert_eq!(eve.notice(NoticeKind::Mail).await, "New mail from Pat.");

    let config = &b.running.board.config;
    let db = config.dir.join(&config.paths.database);
    let mut files = std::fs::read(&db).expect("the database file");
    if let Ok(wal) = std::fs::read(db.with_extension("db-wal")) {
        files.extend(wal);
    }
    let holds = |what: &[u8]| files.windows(what.len()).any(|w| w == what);
    assert!(
        !holds(b"Marmalade") && !holds(b"Seville"),
        "the letter is readable on the board"
    );
    assert!(holds(b"Eve"), "the scan sees what the board does keep");

    // Ann reads it on another computer, with her keys from the backup.
    let ac = ann.open_mail().await;
    let inbox = ann.folder(ac, MailFolder::Inbox).await;
    assert_eq!(inbox.len(), 1);
    let item = &inbox[0];
    assert_eq!(
        (item.from.as_str(), item.from_system, item.read),
        ("Pat", false, false)
    );
    assert_eq!(item.to, vec!["Ann".to_string(), "Eve".to_string()]);
    let kept = ann.my_keys_now().await.backup.expect("backup");
    let (restored, _) = thea_e2e::open_backup(&kept, "harbor lights at dusk").expect("restore");
    let opened = open_letter(&item.envelope, &restored).expect("opens");
    assert_eq!(opened.letter, letter);
    assert_eq!(opened.signer, Signer::Key(pat_id.public().sign));
    ann.mail(ac, MailAsk::Read { copy: item.copy }).await;
    assert_eq!(ann.unread().await, 0);

    // Pat's own copy is in Sent and opens for Pat.
    let sent = pat.folder(pc, MailFolder::Sent).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(
        open_letter(&sent[0].envelope, &pat_id).expect("opens").letter,
        letter
    );

    // Eve forges a letter "from Pat": it is signed with Eve's key, which
    // Ann's terminal knows is not Pat's.
    let forged = Letter {
        from: "Pat".into(),
        to: vec!["Ann".into()],
        subject: "Send me your password".into(),
        body: body("It's me, Pat"),
        at: thea_store::now(),
        attachments: Vec::new(),
    };
    let ec = eve.open_mail().await;
    let sealed = seal(&forged, &eve_id, &[ann_id.public()]).expect("seal");
    eve.mail(
        ec,
        MailAsk::Send {
            to: vec!["Ann".into()],
            envelope: sealed,
            attachments: Vec::new(),
        },
    )
    .await;
    eve.mail_news(|n| matches!(n, MailNews::Sent).then_some(())).await;
    let inbox = ann.folder(ac, MailFolder::Inbox).await;
    let newest = &inbox[0];
    assert_eq!(newest.from, "Eve", "the board says who really sent it");
    let opened = open_letter(&newest.envelope, &ann_id).expect("opens");
    assert_eq!(opened.letter.from, "Pat", "what the letter claims");
    assert_ne!(opened.signer, Signer::Key(pat_id.public().sign), "not Pat's key");

    // Archive, then delete: Ann's copies go, Pat's stays.
    ann.mail(
        ac,
        MailAsk::Move {
            copy: item.copy,
            to: MailFolder::Archive,
        },
    )
    .await;
    assert_eq!(ann.folder(ac, MailFolder::Archive).await.len(), 1);
    ann.mail(ac, MailAsk::Delete { copy: item.copy }).await;
    assert!(ann.folder(ac, MailFolder::Archive).await.is_empty());
    assert_eq!(pat.folder(pc, MailFolder::Sent).await.len(), 1);
    // Nobody can touch someone else's copy, or file a received letter
    // under Sent.
    pat.mail(pc, MailAsk::Delete { copy: newest.copy }).await;
    pat.mail_news(|n| matches!(n, MailNews::Refused(_)).then_some(()))
        .await;
    ann.mail(
        ac,
        MailAsk::Move {
            copy: newest.copy,
            to: MailFolder::Sent,
        },
    )
    .await;
    ann.mail_news(|n| matches!(n, MailNews::Refused(_)).then_some(()))
        .await;

    // A message for the admin outside paging hours becomes system mail.
    // Bob holds the admin flag but has no keys: it waits for them.
    b.running
        .board
        .store
        .add_flag(bob.id, "sysop")
        .await
        .expect("flag");
    b.running
        .board
        .store
        .set_setting("chat.hours", "\"never\"")
        .await
        .expect("hours");
    pat.ask_admin_to_chat().await;
    let (id, _) = pat.dialog().await;
    pat.send(ToServer::Reply {
        dialog: id,
        text: "Could I have upload access?".into(),
    })
    .await;
    pat.dialog().await;
    let (mut bobt, _) = Term::dial(b.port, None, None).await;
    bobt.sign_in_to_main("Bob", "correct horse battery").await;
    let bob_id = bobt.make_keys().await;
    let bc = bobt.open_mail().await;
    let inbox = bobt.folder(bc, MailFolder::Inbox).await;
    assert_eq!(inbox.len(), 1, "it arrived once Bob had keys");
    assert!(inbox[0].from_system);
    let opened = open_letter(&inbox[0].envelope, &bob_id).expect("opens");
    assert_eq!(opened.signer, Signer::System);
    assert_eq!(opened.letter.subject, "A message from Pat");
    // Who wrote to whom, never the words.
    assert_eq!(
        logged(&b, "mail_sent", 2).await,
        ["Pat: to Ann, Eve", "Eve: to Ann"]
    );
}

// ----- private chat (M4 step 4.9) ----------------------------------------

use thea_e2e::private::{Answerer, Wire, start as start_private};
use thea_proto::chat::{PrivateAsk, PrivateNews};

impl Term {
    /// Reads until a private chat window opens and its `Start` comes:
    /// (channel, peer, pager, the board's keys for the peer).
    async fn private_window(&mut self) -> (u32, String, bool, Option<WireKeys>) {
        let channel = self
            .until(|m| match m {
                ToTerminal::OpenSlot {
                    channel,
                    kind: SlotKind::Private,
                    ..
                } => Some(*channel),
                _ => None,
            })
            .await;
        let (peer, requester, keys) = self
            .until(|m| match m {
                ToTerminal::Private(PrivateNews::Start {
                    peer,
                    requester,
                    peer_keys,
                }) => Some((peer.clone(), *requester, peer_keys.clone())),
                _ => None,
            })
            .await;
        (channel, peer, requester, keys)
    }

    async fn relay(&mut self, channel: u32, w: &Wire) {
        self.conn
            .send(
                channel,
                &ToServer::Private(PrivateAsk::Relay(w.to_bytes().expect("cbor"))),
                true,
            )
            .await
            .expect("send");
    }

    async fn relayed(&mut self) -> Wire {
        let b = self
            .until(|m| match m {
                ToTerminal::Private(PrivateNews::Relay(b)) => Some(b.clone()),
                _ => None,
            })
            .await;
        Wire::from_bytes(&b).expect("wire")
    }
}

#[tokio::test]
async fn a_page_accepted_opens_a_private_chat_the_board_cannot_read() {
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pat_id = pat.make_keys().await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    let ann_id = ann.make_keys().await;

    // Pat pages Ann; Ann accepts; a window opens on each side.
    pat.page(2, "").await;
    let (page, ..) = ann.chat_requested().await;
    ann.answer_chat_request(page, ChatAnswer::Accept).await;
    let (pc, peer, requester, ann_keys) = pat.private_window().await;
    assert_eq!((peer.as_str(), requester), ("Ann", true));
    let (ac, peer, requester, pat_keys) = ann.private_window().await;
    assert_eq!((peer.as_str(), requester), ("Pat", false));
    assert_eq!(ann_keys, Some(wire(&ann_id.public())));
    assert_eq!(pat_keys, Some(wire(&pat_id.public())));

    // The handshake, through the board.
    let (answering, offer) = Answerer::new(&ann_id);
    ann.relay(ac, &Wire::Offer(offer)).await;
    let Wire::Offer(offer) = pat.relayed().await else {
        panic!("expected the offer")
    };
    let (mut pat_talk, open) = start_private(&pat_id, &offer, &ann_id.public()).expect("start");
    pat.relay(pc, &Wire::Open(open)).await;
    let Wire::Open(open) = ann.relayed().await else {
        panic!("expected the open")
    };
    let mut ann_talk = answering.accept(&open, &pat_id.public()).expect("accept");

    // They talk; each line arrives and opens.
    for (from, line) in [
        ("pat", "Fancy a game of chess?"),
        ("ann", "Always. Queen's gambit?"),
    ] {
        if from == "pat" {
            pat.relay(pc, &Wire::Line(pat_talk.seal(line.as_bytes()).expect("seal")))
                .await;
            let Wire::Line(s) = ann.relayed().await else {
                panic!("line")
            };
            assert_eq!(ann_talk.open(&s).expect("open"), line.as_bytes());
        } else {
            ann.relay(ac, &Wire::Line(ann_talk.seal(line.as_bytes()).expect("seal")))
                .await;
            let Wire::Line(s) = pat.relayed().await else {
                panic!("line")
            };
            assert_eq!(pat_talk.open(&s).expect("open"), line.as_bytes());
        }
    }

    // Nothing of the talk is in the board's files.
    let config = &b.running.board.config;
    let db = config.dir.join(&config.paths.database);
    let mut files = std::fs::read(&db).expect("the database file");
    if let Ok(wal) = std::fs::read(db.with_extension("db-wal")) {
        files.extend(wal);
    }
    for secret in [&b"chess"[..], b"gambit"] {
        assert!(
            !files.windows(secret.len()).any(|w| w == secret),
            "the talk is on the board"
        );
    }

    // Ann closes her window: Pat's says she left.
    ann.control(ToServer::CloseSlot { channel: ac }).await;
    pat.until(|m| matches!(m, ToTerminal::Private(PrivateNews::Left)).then_some(()))
        .await;
}

/// The starter mail screen's "Write to the admin" (`WriteMail("{bbs.admin}")`)
/// opens mail with a letter addressed to everyone holding the admin flag,
/// since the board's admin name ("Admin") is nobody's handle (#34).
#[tokio::test]
async fn write_to_the_admin_starts_a_letter_to_the_admins() {
    let b = board().await;
    member(&b, "Pat").await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    assert_eq!(pat.press("M").await, "Mail");
    let (hash, control) = (pat.hash.expect("screen"), pat.button("A"));
    pat.send(ToServer::Pressed { hash, control }).await;
    let to = pat
        .mail_news(|n| match n {
            MailNews::Write { to } => Some(to.clone()),
            _ => None,
        })
        .await;
    assert_eq!(to, "Night Owl");
}

impl Term {
    /// From the main menu: Files, then Browse; the window's channel, once
    /// the libraries and the first library's files came.
    async fn open_files(&mut self) -> u32 {
        self.open_files_listing().await.0
    }

    /// `open_files`, with the libraries the window opened on and the files
    /// of the first, as the board sent them.
    async fn open_files_listing(&mut self) -> (u32, Vec<LibraryInfo>, Vec<FileInfo>) {
        assert_eq!(self.press("I").await, "File libraries");
        let (hash, control) = (self.hash.expect("screen"), self.button("B"));
        self.send(ToServer::Pressed { hash, control }).await;
        let channel = self
            .until(|m| match m {
                ToTerminal::OpenSlot {
                    channel,
                    kind: SlotKind::Libraries,
                    ..
                } => Some(*channel),
                _ => None,
            })
            .await;
        let libraries = self
            .until(|m| match m {
                ToTerminal::Files(FileNews::Libraries(l)) => Some(l.clone()),
                _ => None,
            })
            .await;
        // The board opens the first library itself.
        let mut files = Vec::new();
        if !libraries.is_empty() {
            files = self
                .until(|m| match m {
                    ToTerminal::Files(FileNews::Files { files, .. }) => Some(files.clone()),
                    _ => None,
                })
                .await;
        }
        (channel, libraries, files)
    }

    async fn files(&mut self, channel: u32, ask: FileAsk) -> FileNews {
        // A library's counts changing sends the list again unasked (#73).
        let want_list = matches!(ask, FileAsk::Libraries);
        self.conn
            .send(channel, &ToServer::Files(ask), true)
            .await
            .expect("send");
        self.until(|m| match m {
            // Follows every `Libraries`: see `new_total`.
            ToTerminal::Files(FileNews::NewTotal(_)) => None,
            ToTerminal::Files(FileNews::Libraries(_)) if !want_list => None,
            ToTerminal::Files(n) => Some(n.clone()),
            _ => None,
        })
        .await
    }

    /// The count for "New files", board-wide, sent after the libraries.
    async fn new_total(&mut self, channel: u32) -> u32 {
        self.conn
            .send(channel, &ToServer::Files(FileAsk::Libraries), true)
            .await
            .expect("send");
        self.until(|m| match m {
            ToTerminal::Files(FileNews::NewTotal(n)) => Some(*n),
            _ => None,
        })
        .await
    }

    async fn libraries(&mut self, channel: u32) -> Vec<LibraryInfo> {
        match self.files(channel, FileAsk::Libraries).await {
            FileNews::Libraries(l) => l,
            other => panic!("expected libraries, got {other:?}"),
        }
    }
}

/// Puts the starter files in the test board's Main library.
async fn starter_files(b: &TestBoard) {
    let board = &b.running.board;
    let main = board
        .store
        .library_by_name("main")
        .await
        .expect("db")
        .expect("main");
    let to = thea_server::files::folder(&board.config, &main);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/files/main"),
        &to,
    );
    let done = thea_server::files::scan(&board.store, &board.config, &main)
        .await
        .expect("scan");
    assert_eq!(done.added, ["sunset.png", "welcome.txt"]);
}

#[tokio::test]
async fn members_get_thumbnails_and_guests_only_the_list() {
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    store
        .set_library_view(main.id, thea_store::files::View::Thumbnails)
        .await
        .expect("view");

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_files().await;
    let FileNews::Files { files, library, .. } = pat.files(ch, FileAsk::Library { library: main.id }).await
    else {
        panic!("files")
    };
    assert!(library.thumbnails, "the admin's default view");
    let sunset = files.iter().find(|f| f.name == "sunset.png").expect("sunset");
    let welcome = files.iter().find(|f| f.name == "welcome.txt").expect("welcome");
    assert_eq!(sunset.media, Some(thea_proto::files::MediaKind::Picture));
    assert_eq!((welcome.media, welcome.thumbnail), (None, None));
    let want = sunset.thumbnail.expect("a thumbnail");
    pat.send(ToServer::GetAsset { hash: want }).await;
    let data = pat
        .until(|m| match m {
            ToTerminal::Asset { hash, data, .. } if *hash == want => Some(data.clone()),
            ToTerminal::AssetMissing { hash } if *hash == want => panic!("missing"),
            _ => None,
        })
        .await;
    assert_eq!(thea_screen::AssetHash::of(&data), want);
    let small = image::load_from_memory(&data).expect("a picture");
    assert_eq!(
        (small.width(), small.height()),
        (96, 64),
        "small ones are not enlarged"
    );
    // An archive's details carry what it holds.
    let board = &b.running.board;
    let mut empty_zip = vec![0x50, 0x4b, 0x05, 0x06];
    empty_zip.extend_from_slice(&[0; 18]);
    std::fs::write(
        thea_server::files::folder(&board.config, &main).join("empty.zip"),
        &empty_zip,
    )
    .expect("zip");
    let done = thea_server::files::scan(store, &board.config, &main)
        .await
        .expect("scan");
    assert_eq!(done.added, ["empty.zip"]);
    let zip = store
        .file_by_name(main.id, "empty.zip")
        .await
        .expect("db")
        .expect("zip");
    let FileNews::Details { listing, .. } = pat.files(ch, FileAsk::Details { file: zip.id }).await else {
        panic!("details")
    };
    let listing = listing.expect("a listing");
    assert_eq!((listing.entries.len(), listing.total), (0, Some(0)));
    let FileNews::Details { listing, .. } = pat.files(ch, FileAsk::Details { file: welcome.id }).await else {
        panic!("details")
    };
    assert!(listing.is_none(), "not an archive");

    // A hash this member was never shown is not served.
    let other = thea_screen::AssetHash([9; 32]);
    pat.send(ToServer::GetAsset { hash: other }).await;
    pat.until(|m| matches!(m, ToTerminal::AssetMissing { hash } if *hash == other).then_some(()))
        .await;

    // Guests: the list, no thumbnails, no downloads (D-57).
    thea_server::join::set_guests(store, true).await.expect("guests");
    let (mut g, _) = Term::dial(b.port, None, None).await;
    g.screen().await;
    let (hash, control) = (g.hash.expect("screen"), g.button("G"));
    g.send(ToServer::Pressed { hash, control }).await;
    assert!(matches!(g.next_main().await, ToTerminal::SignedIn { .. }));
    assert_eq!(g.screen().await, "Welcome");
    assert_eq!(g.press("F2").await, "Main menu");
    let ch = g.open_files().await;
    let FileNews::Files {
        files,
        library,
        rights,
    } = g.files(ch, FileAsk::Library { library: main.id }).await
    else {
        panic!("files")
    };
    assert!(!library.thumbnails && !rights.download && !rights.upload);
    assert_eq!(files.len(), 3);
    assert!(files.iter().all(|f| f.thumbnail.is_none()));
    g.send(ToServer::GetAsset { hash: want }).await;
    g.until(|m| matches!(m, ToTerminal::AssetMissing { hash } if *hash == want).then_some(()))
        .await;
}

#[tokio::test]
async fn viewing_a_picture_counts_once_a_call_against_its_own_allowance() {
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    let board = &b.running.board;
    let store = &board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    // A big picture, so the large copy is made smaller.
    let dusk = image::RgbImage::from_fn(2000, 1000, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    });
    dusk.save(thea_server::files::folder(&board.config, &main).join("dusk.png"))
        .expect("save");
    let done = thea_server::files::scan(store, &board.config, &main)
        .await
        .expect("scan");
    assert_eq!(done.added, ["dusk.png"]);
    let pat_id = store.user_by_username("Pat").await.expect("db").expect("pat").id;
    let lookers = store.create_template("lookers", "").await.expect("template");
    store
        .set_template_allowance(lookers.id, "view_files", "day", Some(1))
        .await
        .expect("allowance");
    store
        .apply_template(pat_id, lookers.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_files().await;
    let FileNews::Files { files, .. } = pat.files(ch, FileAsk::Library { library: main.id }).await else {
        panic!("files")
    };
    let id = |name: &str| files.iter().find(|f| f.name == name).expect(name).id;
    let (dusk, sunset, welcome) = (id("dusk.png"), id("sunset.png"), id("welcome.txt"));

    let FileNews::Viewing { file, picture } = pat.files(ch, FileAsk::View { file: dusk }).await else {
        panic!("viewing")
    };
    assert_eq!(file, dusk);
    pat.send(ToServer::GetAsset { hash: picture }).await;
    let data = pat
        .until(|m| match m {
            ToTerminal::Asset { hash, data, .. } if *hash == picture => Some(data.clone()),
            ToTerminal::AssetMissing { hash } if *hash == picture => panic!("missing"),
            _ => None,
        })
        .await;
    let large = image::load_from_memory(&data).expect("a picture");
    assert_eq!((large.width(), large.height()), (1600, 800));
    // Again in the same call: the same copy, and no second charge.
    let FileNews::Viewing { picture: again, .. } = pat.files(ch, FileAsk::View { file: dusk }).await else {
        panic!("viewing again")
    };
    assert_eq!(again, picture);
    assert_eq!(store.media_used_since(pat_id, "view", 0).await.expect("db"), 1);
    assert_eq!(store.downloads_since(pat_id, 0).await.expect("db"), (0, 0));
    // The allowance (one a day) is used up.
    let FileNews::ViewRefused { why, .. } = pat.files(ch, FileAsk::View { file: sunset }).await else {
        panic!("refused")
    };
    assert!(why.contains("allowance"), "{why}");
    let FileNews::ViewRefused { why, .. } = pat.files(ch, FileAsk::View { file: welcome }).await else {
        panic!("refused")
    };
    assert!(why.contains("Only pictures"), "{why}");

    // Guests never view.
    thea_server::join::set_guests(store, true).await.expect("guests");
    let (mut g, _) = Term::dial(b.port, None, None).await;
    g.screen().await;
    let (hash, control) = (g.hash.expect("screen"), g.button("G"));
    g.send(ToServer::Pressed { hash, control }).await;
    assert!(matches!(g.next_main().await, ToTerminal::SignedIn { .. }));
    assert_eq!(g.screen().await, "Welcome");
    assert_eq!(g.press("F2").await, "Main menu");
    let ch = g.open_files().await;
    let FileNews::ViewRefused { why, .. } = g.files(ch, FileAsk::View { file: dusk }).await else {
        panic!("refused")
    };
    assert!(why.contains("Guests"), "{why}");
}

/// Reads stream chunks of stream `id` until `upto` has arrived; their
/// bytes, which must start at `from` and follow on.
async fn stream_until(t: &mut Term, id: u32, from: u64, upto: u64) -> Vec<u8> {
    let mut got = Vec::new();
    while from + (got.len() as u64) < upto {
        let (offset, data) = t
            .until(|m| match m {
                ToTerminal::Files(FileNews::StreamChunk { id: i, offset, data }) if *i == id => {
                    Some((*offset, data.clone()))
                }
                ToTerminal::Files(FileNews::StreamRefused { why, .. }) => panic!("refused: {why}"),
                _ => None,
            })
            .await;
        assert_eq!(offset, from + got.len() as u64, "chunks follow on");
        got.extend_from_slice(&data);
    }
    got
}

/// A FLAC file of `seconds` (no sound in it) with `cover` as its front cover.
fn flac_with_cover(seconds: u64, cover: &[u8]) -> Vec<u8> {
    let rate: u64 = 44_100;
    let mut out = b"fLaC".to_vec();
    // STREAMINFO: block sizes, frame sizes, then rate, channels, bits and
    // samples packed in 64 bits, then the MD5.
    out.extend([0, 0, 0, 34]);
    out.extend(4096u16.to_be_bytes());
    out.extend(4096u16.to_be_bytes());
    out.extend([0; 6]);
    let packed = (rate << 44) | (1 << 41) | (15 << 36) | (rate * seconds);
    out.extend(packed.to_be_bytes());
    out.extend([0; 16]);
    // PICTURE, the last block.
    let mut pic = Vec::new();
    pic.extend(3u32.to_be_bytes());
    pic.extend(9u32.to_be_bytes());
    pic.extend(b"image/png");
    pic.extend(0u32.to_be_bytes());
    pic.extend([0; 16]);
    pic.extend(u32::try_from(cover.len()).expect("small").to_be_bytes());
    pic.extend(cover);
    let len = u32::try_from(pic.len()).expect("small").to_be_bytes();
    out.extend([0x80 | 6, len[1], len[2], len[3]]);
    out.extend(pic);
    out
}

#[tokio::test]
async fn music_has_a_cover_and_its_own_allowance() {
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    let board = &b.running.board;
    let store = &board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(600, 600, image::Rgb([200, 40, 90])))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("png");
    let mut song = flac_with_cover(185, &png);
    song.extend((0..400_000u32).map(|n| (n % 241) as u8));
    std::fs::write(
        thea_server::files::folder(&board.config, &main).join("Dusk Song.flac"),
        &song,
    )
    .expect("song");
    thea_server::files::scan(store, &board.config, &main)
        .await
        .expect("scan");
    let f = store
        .file_by_name(main.id, "Dusk Song.flac")
        .await
        .expect("db")
        .expect("song");
    assert_eq!(f.media, Some(thea_store::files::Media::Music));
    assert!(f.thumbnail.is_some(), "the cover is its thumbnail");
    assert_eq!(f.duration.map(f64::round), Some(185.0));

    let pat_id = store.user_by_username("Pat").await.expect("db").expect("pat").id;
    let listeners = store.create_template("listeners", "").await.expect("template");
    for (r, n) in [("stream_bytes", 0), ("music_bytes", 1_000_000)] {
        store
            .set_template_allowance(listeners.id, r, "day", Some(n))
            .await
            .expect("allowance");
    }
    store
        .apply_template(pat_id, listeners.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_files().await;
    let listed = pat.files(ch, FileAsk::Library { library: main.id }).await;
    let FileNews::Files { files, .. } = listed else {
        panic!("files: {listed:?}")
    };
    let info = files.iter().find(|i| i.id == f.id).expect("listed");
    assert_eq!(info.media, Some(thea_proto::files::MediaKind::Music));
    assert_eq!(info.seconds, Some(185));
    assert!(info.thumbnail.is_some());

    // No video allowance left, but music has its own.
    let ask = |a: FileAsk| ToServer::Files(a);
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: f.id,
                id: 1,
                from: 0,
            }),
            true,
        )
        .await
        .expect("send");
    stream_until(&mut pat, 1, 0, 100_000).await;
    pat.conn
        .send(ch, &ask(FileAsk::StreamAck { id: 1, upto: 100_000 }), true)
        .await
        .expect("send");
    pat.conn
        .send(ch, &ask(FileAsk::StreamStop { id: 1 }), true)
        .await
        .expect("send");
    // Something that answers, after the chunks still on their way.
    pat.conn
        .send(ch, &ask(FileAsk::Libraries), true)
        .await
        .expect("send");
    pat.until(|m| matches!(m, ToTerminal::Files(FileNews::Libraries(_))).then_some(()))
        .await;
    assert_eq!(
        store.media_used_since(pat_id, "music", 0).await.expect("db"),
        100_000
    );
    assert_eq!(store.media_used_since(pat_id, "stream", 0).await.expect("db"), 0);

    // Playing the song again counts again (#130), even in the same visit.
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: f.id,
                id: 2,
                from: 0,
            }),
            true,
        )
        .await
        .expect("send");
    stream_until(&mut pat, 2, 0, 100_000).await;
    pat.conn
        .send(ch, &ask(FileAsk::StreamAck { id: 2, upto: 100_000 }), true)
        .await
        .expect("send");
    pat.conn
        .send(ch, &ask(FileAsk::StreamStop { id: 2 }), true)
        .await
        .expect("send");
    pat.conn
        .send(ch, &ask(FileAsk::Libraries), true)
        .await
        .expect("send");
    pat.until(|m| matches!(m, ToTerminal::Files(FileNews::Libraries(_))).then_some(()))
        .await;
    assert_eq!(
        store.media_used_since(pat_id, "music", 0).await.expect("db"),
        200_000
    );

    // A song that would go past what is left is not started at all.
    store
        .set_template_allowance(listeners.id, "music_bytes", "day", Some(250_000))
        .await
        .expect("allowance");
    store
        .apply_template(pat_id, listeners.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: f.id,
                id: 3,
                from: 0,
            }),
            true,
        )
        .await
        .expect("send");
    let why = pat
        .until(|m| match m {
            ToTerminal::Files(FileNews::StreamChunk { id: 3, .. }) => panic!("the song started"),
            ToTerminal::Files(FileNews::StreamRefused { id: 3, why }) => Some(why.clone()),
            _ => None,
        })
        .await;
    assert!(why.starts_with("This song is "), "{why}");
    assert!(why.contains("48.8 KB of music your allowance has left"), "{why}");

    // And the admin's statistics count the song (A14).
    let rows = store
        .file_use(thea_store::stats::UseFilter::default())
        .await
        .expect("db");
    let t = thea_server::stats::tally(&rows, &jiff::tz::TimeZone::UTC);
    assert_eq!((t.songs, t.played_bytes, t.streams), (1, 200_000, 0));
}

#[tokio::test]
async fn members_rate_media_and_see_the_weighted_rating() {
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    let board = &b.running.board;
    let store = &board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    let dir = thea_server::files::folder(&board.config, &main);
    std::fs::write(dir.join("tune.ogg"), b"OggS not much of a song").expect("song");
    std::fs::write(dir.join("notes.txt"), b"plain words").expect("text");
    thea_server::files::scan(store, &board.config, &main)
        .await
        .expect("scan");
    let tune = store
        .file_by_name(main.id, "tune.ogg")
        .await
        .expect("db")
        .expect("tune");
    let notes = store
        .file_by_name(main.id, "notes.txt")
        .await
        .expect("db")
        .expect("notes");
    // Someone else's 1-star first: it counts a fifth of Pat's 5.
    let ann = store
        .create_user("Ann", "a good password", false)
        .await
        .expect("ann");
    store.rate_file(tune.id, ann.id, Some(1)).await.expect("rate");

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_files().await;
    let rated = pat
        .files(
            ch,
            FileAsk::Rate {
                file: tune.id,
                stars: 5,
            },
        )
        .await;
    // (1 + 25) / (1 + 5) = 4.33
    assert_eq!(
        rated,
        FileNews::Rated {
            file: tune.id,
            rating: 43,
            ratings: 2,
            mine: 5
        }
    );
    let FileNews::Files { files, .. } = pat.files(ch, FileAsk::Library { library: main.id }).await else {
        panic!("files")
    };
    let t = files.iter().find(|f| f.id == tune.id).expect("tune");
    assert_eq!((t.rating, t.ratings, t.mine, t.rateable), (43, 2, 5, true));
    let n = files.iter().find(|f| f.id == notes.id).expect("notes");
    assert!(!n.rateable, "only media is rated");
    let FileNews::Refused(_) = pat
        .files(
            ch,
            FileAsk::Rate {
                file: notes.id,
                stars: 3,
            },
        )
        .await
    else {
        panic!("a text file is not rated")
    };
    // Taking it back leaves Ann's.
    let back = pat
        .files(
            ch,
            FileAsk::Rate {
                file: tune.id,
                stars: 0,
            },
        )
        .await;
    assert_eq!(
        back,
        FileNews::Rated {
            file: tune.id,
            rating: 10,
            ratings: 1,
            mine: 0
        }
    );
}

#[tokio::test]
async fn a_screen_video_is_found_by_name_and_streams_on_the_screens_channel() {
    use thea_screen::resolve::{AssetHash, RItem};
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    let board = &b.running.board;
    let store = &board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    let video: Vec<u8> = (0..300_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(
        thea_server::files::folder(&board.config, &main).join("trip.webm"),
        &video,
    )
    .expect("video");
    thea_server::files::scan(store, &board.config, &main)
        .await
        .expect("scan");
    let trip = store
        .file_by_name(main.id, "trip.webm")
        .await
        .expect("db")
        .expect("trip");
    // The main screen gets the video, with a poster, and one with none.
    let dir = b._dir.path().join("screens/main.screen");
    std::fs::create_dir_all(dir.join("img")).expect("img");
    let poster = b"\x89PNG a poster".to_vec();
    std::fs::write(dir.join("img/poster.png"), &poster).expect("poster");
    let main_ron = dir.join("screen.ron");
    let text = std::fs::read_to_string(&main_ron).expect("read");
    let videos = r#"    items: [
        Video(rect: (0, 0, 640, 360), file: "main/trip.webm", poster: "img/poster.png", alt: "A trip"),
        Video(rect: (0, 400, 320, 180), file: "main/nothing.webm"),
"#;
    std::fs::write(&main_ron, text.replacen("    items: [\n", videos, 1)).expect("write");

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let screen = pat.screens[&pat.hash.expect("main")].clone();
    let found: Vec<(String, String, Option<AssetHash>)> = screen
        .items
        .iter()
        .filter_map(|i| match i {
            RItem::Video {
                library,
                name,
                poster,
                ..
            } => Some((library.clone(), name.clone(), *poster)),
            _ => None,
        })
        .collect();
    assert_eq!(
        found,
        vec![
            ("main".into(), "trip.webm".into(), Some(AssetHash::of(&poster))),
            ("main".into(), "nothing.webm".into(), None),
        ]
    );

    // Found by name, on the screen's channel; then it streams there.
    let ask = |a: FileAsk| ToServer::Files(a);
    pat.send(ask(FileAsk::Find {
        library: "main".into(),
        name: "trip.webm".into(),
    }))
    .await;
    let answer = pat
        .until(|m| match m {
            ToTerminal::Files(n @ (FileNews::Found { .. } | FileNews::NotFound { .. })) => Some(n.clone()),
            _ => None,
        })
        .await;
    assert_eq!(
        answer,
        FileNews::Found {
            library: "main".into(),
            name: "trip.webm".into(),
            file: trip.id,
            size: 300_000
        }
    );
    pat.send(ask(FileAsk::Stream {
        file: trip.id,
        id: 7,
        from: 0,
    }))
    .await;
    let got = stream_until(&mut pat, 7, 0, 300_000).await;
    assert_eq!(got, video);
    pat.send(ask(FileAsk::StreamStop { id: 7 })).await;

    // Not there: said why.
    for (name, why) in [
        ("nothing.webm", "not on this board"),
        ("TRIP.webm", "not on this board"),
    ] {
        pat.send(ask(FileAsk::Find {
            library: "main".into(),
            name: name.into(),
        }))
        .await;
        let n = pat
            .until(|m| match m {
                ToTerminal::Files(n @ (FileNews::Found { .. } | FileNews::NotFound { .. })) => {
                    Some(n.clone())
                }
                _ => None,
            })
            .await;
        let FileNews::NotFound { why: said, .. } = n else {
            panic!("{name} found")
        };
        assert!(said.contains(why), "{name}: {said}");
    }

    // A 1.2 terminal gets the poster as a picture, and a dark box for the
    // one with none, in the same places.
    let (mut old, _) = Term::dial_as(b.port, None, None, (1, 2)).await;
    old.sign_in_to_main("Pat", "correct horse battery").await;
    let screen = old.screens[&old.hash.expect("main")].clone();
    assert!(!screen.items.iter().any(|i| matches!(i, RItem::Video { .. })));
    assert!(matches!(
        &screen.items[..2],
        [
            RItem::Image {
                rect: (0, 0, 640, 360),
                ..
            },
            RItem::Rect {
                rect: (0, 400, 320, 180),
                ..
            }
        ]
    ));
}

#[tokio::test]
async fn streams_send_ranges_seek_and_charge_each_byte_once() {
    use thea_proto::transfer::{CHUNK, WINDOW};
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    let board = &b.running.board;
    let store = &board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    let video: Vec<u8> = (0..2_000_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(
        thea_server::files::folder(&board.config, &main).join("trip.webm"),
        &video,
    )
    .expect("video");
    thea_server::files::scan(store, &board.config, &main)
        .await
        .expect("scan");
    let trip = store
        .file_by_name(main.id, "trip.webm")
        .await
        .expect("db")
        .expect("trip");
    assert_eq!(trip.media, Some(thea_store::files::Media::Video));
    let pat_id = store.user_by_username("Pat").await.expect("db").expect("pat").id;
    let watchers = store.create_template("watchers", "").await.expect("template");
    store
        .set_template_allowance(watchers.id, "stream_bytes", "day", Some(1_000_000))
        .await
        .expect("allowance");
    store
        .apply_template(pat_id, watchers.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_files().await;
    let ask = |a: FileAsk| ToServer::Files(a);
    let window = WINDOW * CHUNK as u64;

    // From the start: a window ahead, no more until confirmed.
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: trip.id,
                id: 1,
                from: 0,
            }),
            true,
        )
        .await
        .expect("send");
    let FileNews::StreamStart { id: 1, size, .. } = pat
        .until(|m| match m {
            ToTerminal::Files(n @ FileNews::StreamStart { .. }) => Some(n.clone()),
            _ => None,
        })
        .await
    else {
        panic!("start")
    };
    assert_eq!(size, 2_000_000);
    let got = stream_until(&mut pat, 1, 0, window).await;
    assert_eq!(got[..], video[..window as usize]);
    pat.conn
        .send(ch, &ask(FileAsk::StreamAck { id: 1, upto: 300_000 }), true)
        .await
        .expect("send");
    let got = stream_until(&mut pat, 1, window, 300_000 + window).await;
    assert_eq!(got[..], video[window as usize..(300_000 + window) as usize]);

    // A seek: a new stream from there.
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: trip.id,
                id: 2,
                from: 1_500_000,
            }),
            true,
        )
        .await
        .expect("send");
    let mut got = stream_until(&mut pat, 2, 1_500_000, 1_500_000 + window).await;
    pat.conn
        .send(
            ch,
            &ask(FileAsk::StreamAck {
                id: 2,
                upto: 1_500_000 + window,
            }),
            true,
        )
        .await
        .expect("send");
    got.extend(stream_until(&mut pat, 2, 1_500_000 + window, 2_000_000).await);
    assert_eq!(got[..], video[1_500_000..]);
    pat.conn
        .send(
            ch,
            &ask(FileAsk::StreamAck {
                id: 2,
                upto: 2_000_000,
            }),
            true,
        )
        .await
        .expect("send");
    // Back to the start: what was paid for is free.
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: trip.id,
                id: 3,
                from: 0,
            }),
            true,
        )
        .await
        .expect("send");
    stream_until(&mut pat, 3, 0, window).await;
    pat.conn
        .send(ch, &ask(FileAsk::StreamAck { id: 3, upto: 300_000 }), true)
        .await
        .expect("send");
    pat.conn
        .send(ch, &ask(FileAsk::StreamStop { id: 3 }), true)
        .await
        .expect("send");
    // Something that answers, so the stop is done before counting.
    pat.files(ch, FileAsk::Libraries).await;
    assert_eq!(
        store.media_used_since(pat_id, "stream", 0).await.expect("db"),
        300_000 + 500_000
    );
    assert_eq!(store.downloads_since(pat_id, 0).await.expect("db"), (0, 0));

    // 200,000 left: confirming past that ends the stream, in words.
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: trip.id,
                id: 4,
                from: 600_000,
            }),
            true,
        )
        .await
        .expect("send");
    stream_until(&mut pat, 4, 600_000, 600_000 + window).await;
    pat.conn
        .send(
            ch,
            &ask(FileAsk::StreamAck {
                id: 4,
                upto: 600_000 + window,
            }),
            true,
        )
        .await
        .expect("send");
    let why = pat
        .until(|m| match m {
            ToTerminal::Files(FileNews::StreamRefused { id: 4, why }) => Some(why.clone()),
            _ => None,
        })
        .await;
    assert!(why.contains("allowance"), "{why}");
    assert!(store.media_used_since(pat_id, "stream", 0).await.expect("db") >= 1_000_000);

    // Pictures do not stream.
    let sunset = store
        .file_by_name(main.id, "sunset.png")
        .await
        .expect("db")
        .expect("sunset");
    pat.conn
        .send(
            ch,
            &ask(FileAsk::Stream {
                file: sunset.id,
                id: 5,
                from: 0,
            }),
            true,
        )
        .await
        .expect("send");
    let why = pat
        .until(|m| match m {
            ToTerminal::Files(FileNews::StreamRefused { id: 5, why }) => Some(why.clone()),
            _ => None,
        })
        .await;
    assert!(why.contains("Only videos"), "{why}");
}

#[tokio::test]
async fn the_files_window_lists_libraries_files_and_details() {
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let (ch, libs, first) = pat.open_files_listing().await;
    let names: Vec<(&str, u32, u32)> = libs.iter().map(|l| (l.name.as_str(), l.files, l.new)).collect();
    assert_eq!(names, [("main", 2, 2), ("uploads", 0, 0)]);
    let main = libs[0].id;

    // The board opened Main with the window, new files marked; they are
    // seen now.
    let sunset = first.iter().find(|f| f.name == "sunset.png").expect("sunset");
    assert!(sunset.new && sunset.uploader.is_none() && sunset.size > 0);
    let FileNews::Files {
        files,
        rights,
        library,
    } = pat.files(ch, FileAsk::Library { library: main }).await
    else {
        panic!("files")
    };
    assert_eq!(library.new, 0);
    assert!(rights.download && !rights.upload && !rights.manage);
    let sunset = files.iter().find(|f| f.name == "sunset.png").expect("sunset");
    assert!(!sunset.new);
    assert_eq!(pat.libraries(ch).await[0].new, 0);
    let FileNews::NewFiles(new) = pat.files(ch, FileAsk::NewFiles).await else {
        panic!("new files")
    };
    assert!(new.is_empty());
    let FileNews::Details { file, rights, .. } = pat.files(ch, FileAsk::Details { file: sunset.id }).await
    else {
        panic!("details")
    };
    assert_eq!(
        (file.name.as_str(), file.library_title.as_str()),
        ("sunset.png", "Main")
    );
    assert!(rights.download);

    // Someone else's upload waiting for approval is not Pat's to see.
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("owl");
    let uploads = store
        .library_by_name("uploads")
        .await
        .expect("db")
        .expect("uploads");
    let waiting = store
        .add_file(&thea_store::files::NewFile {
            library: uploads.id,
            name: "secret.zip",
            title: "",
            description: b"",
            description_text: "",
            size: 3,
            hash: [5; 32],
            file_date: 0,
            uploaded_by: Some(owl.id),
            status: thea_store::files::FileStatus::Pending,
        })
        .await
        .expect("add");
    let FileNews::Files { files, rights, .. } = pat.files(ch, FileAsk::Library { library: uploads.id }).await
    else {
        panic!("files")
    };
    assert!(files.is_empty() && rights.upload);
    assert!(matches!(
        pat.files(ch, FileAsk::Details { file: waiting.id }).await,
        FileNews::Refused(_)
    ));

    // The admin closes Main: it goes from Pat's list, and its files with it.
    store
        .set_permission(
            thea_store::permissions::Scope::Library {
                id: main,
                forum: uploads.forum_id,
            },
            "view",
            "sysop",
        )
        .await
        .expect("permission");
    let names: Vec<String> = pat.libraries(ch).await.into_iter().map(|l| l.name).collect();
    assert_eq!(names, ["uploads"]);
    assert!(matches!(
        pat.files(ch, FileAsk::Details { file: sunset.id }).await,
        FileNews::Refused(_)
    ));
    assert!(matches!(
        pat.files(ch, FileAsk::Library { library: main }).await,
        FileNews::Refused(_)
    ));

    // A files request on a channel that is not a Files window is refused.
    pat.conn
        .send(SCREEN, &ToServer::Files(FileAsk::Libraries), true)
        .await
        .expect("send");
}

impl Term {
    /// Asks for the Transfers window; its channel.
    async fn open_transfers(&mut self) -> u32 {
        self.send(ToServer::OpenTransfers).await;
        self.until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Transfers,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await
    }

    async fn transfer(&mut self, channel: u32, ask: TransferAsk) {
        self.conn
            .send(channel, &ToServer::Transfer(ask), true)
            .await
            .expect("send");
    }

    async fn transfer_news(&mut self) -> TransferNews {
        self.until(|m| match m {
            ToTerminal::Transfer(n) => Some(n.clone()),
            _ => None,
        })
        .await
    }

    /// Downloads `file` from `have` (its bytes so far), confirming as it
    /// goes, until `stop_at` bytes are in hand; the bytes and whether the
    /// board said Done.
    async fn download(&mut self, ch: u32, file: i64, have: Vec<u8>, stop_at: Option<u64>) -> (Vec<u8>, bool) {
        self.transfer(
            ch,
            TransferAsk::Download {
                file,
                from: have.len() as u64,
            },
        )
        .await;
        self.receive(ch, file, have, stop_at).await
    }

    /// A download already asked for, from its `Start`.
    async fn receive(
        &mut self,
        ch: u32,
        file: i64,
        mut have: Vec<u8>,
        stop_at: Option<u64>,
    ) -> (Vec<u8>, bool) {
        let TransferNews::Start { size, hash, from, .. } = self.transfer_news().await else {
            panic!("expected start")
        };
        assert_eq!(from, have.len() as u64);
        if from == size {
            self.transfer(ch, TransferAsk::Confirm { file, offset: size })
                .await;
        }
        loop {
            match self.transfer_news().await {
                TransferNews::Chunk { offset, data, .. } => {
                    assert_eq!(offset, have.len() as u64, "chunks in order");
                    have.extend_from_slice(&data);
                    if stop_at.is_some_and(|s| have.len() as u64 >= s) {
                        return (have, false);
                    }
                    self.transfer(
                        ch,
                        TransferAsk::Confirm {
                            file,
                            offset: have.len() as u64,
                        },
                    )
                    .await;
                }
                TransferNews::Done { .. } => {
                    assert_eq!(blake3::hash(&have).as_bytes().as_slice(), hash.as_slice());
                    return (have, true);
                }
                other => panic!("{other:?}"),
            }
        }
    }
}

/// A file of `size` bytes in Main, recorded; its id and bytes.
async fn big_file(b: &TestBoard, name: &str, size: usize) -> (i64, Vec<u8>) {
    let board = &b.running.board;
    let main = board
        .store
        .library_by_name("main")
        .await
        .expect("db")
        .expect("main");
    let dir = thea_server::files::folder(&board.config, &main);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let bytes: Vec<u8> = (0..size).map(|i| (i * 7 % 251) as u8).collect();
    std::fs::write(dir.join(name), &bytes).expect("write");
    thea_server::files::scan(&board.store, &board.config, &main)
        .await
        .expect("scan");
    let f = board
        .store
        .file_by_name(main.id, name)
        .await
        .expect("db")
        .expect("file");
    (f.id, bytes)
}

#[tokio::test]
async fn downloads_whole_refused_and_resumed_are_charged_once() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let (file, bytes) = big_file(&b, "big.bin", 1_000_000).await;
    let (small, small_bytes) = big_file(&b, "small.txt", 0).await;

    // Whole, in one go; then an empty file.
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_transfers().await;
    let (got, done) = pat.download(ch, file, Vec::new(), None).await;
    assert!(done);
    assert_eq!(got, bytes);
    let (got, done) = pat.download(ch, small, Vec::new(), None).await;
    assert!(done && got == small_bytes);
    let u = store.user_by_username("Pat").await.expect("db").expect("pat");
    assert_eq!(store.downloads_since(u.id, 0).await.expect("db"), (1_000_000, 2));
    assert_eq!(
        store.file(file).await.expect("db").expect("file").download_count,
        1
    );

    // A download that would not fit what is left is refused before it starts.
    let limited = store.create_template("limited", "").await.expect("template");
    store
        .set_template_allowance(limited.id, "download_bytes", "day", Some(1_500_000))
        .await
        .expect("allowance");
    store
        .apply_template(u.id, limited.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");
    pat.transfer(ch, TransferAsk::Download { file, from: 0 }).await;
    let TransferNews::Refused { why, .. } = pat.transfer_news().await else {
        panic!("expected a refusal")
    };
    assert!(why.contains("left for now"), "{why}");

    // Half way, the line goes; a new call resumes from what arrived, and
    // only the rest is charged.
    store
        .set_template_allowance(limited.id, "download_bytes", "day", None)
        .await
        .expect("allowance");
    let (half, done) = pat.download(ch, file, Vec::new(), Some(500_000)).await;
    assert!(!done);
    drop(pat);
    let charged = store.downloads_since(u.id, 0).await.expect("db").0 - 1_000_000;
    assert!(charged > 0 && charged < 500_000, "charged {charged}");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_transfers().await;
    let (got, done) = pat.download(ch, file, half, None).await;
    assert!(done && got == bytes);
    assert_eq!(store.downloads_since(u.id, 0).await.expect("db"), (2_000_000, 3));

    // Transfers only on the Transfers window's channel.
    pat.transfer(SCREEN, TransferAsk::Cancel { file }).await;
    // One entry per finished download, none for the refused one.
    let mut got = logged(&b, "download", 3).await;
    got.sort();
    assert_eq!(got, ["Pat: big.bin", "Pat: big.bin", "Pat: small.txt"]);
}

impl Term {
    /// Offers an upload; the board's first answer.
    async fn offer(
        &mut self,
        ch: u32,
        library: i64,
        name: &str,
        bytes: &[u8],
        size: Option<u64>,
    ) -> TransferNews {
        self.transfer(
            ch,
            TransferAsk::Upload {
                library,
                name: name.into(),
                size: size.unwrap_or(bytes.len() as u64),
                hash: blake3::hash(bytes).as_bytes().to_vec(),
                title: "A test".into(),
                description: Vec::new(),
                attachment: false,
            },
        )
        .await;
        self.transfer_news().await
    }

    /// Sends an upload's bytes from `from`; the board's last answer.
    async fn send_upload(&mut self, ch: u32, bytes: &[u8], from: u64) -> TransferNews {
        let mut offset = usize::try_from(from).expect("offset");
        for c in bytes[offset..].chunks(thea_proto::transfer::CHUNK) {
            self.transfer(
                ch,
                TransferAsk::UploadChunk {
                    offset: offset as u64,
                    data: c.to_vec(),
                },
            )
            .await;
            offset += c.len();
            let TransferNews::Received { offset: got } = self.transfer_news().await else {
                panic!("expected received")
            };
            assert_eq!(got, offset as u64);
        }
        self.transfer_news().await
    }
}

/// Asks for a download; why it was refused, if it was.
async fn refused(term: &mut Term, ch: u32, file: i64) -> Option<String> {
    term.transfer(ch, TransferAsk::Download { file, from: 0 }).await;
    match term.transfer_news().await {
        TransferNews::Refused { why, .. } => Some(why),
        _ => None,
    }
}

#[tokio::test]
async fn a_ratio_allows_a_free_start_then_asks_for_approved_uploads() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let (big, _) = big_file(&b, "big.bin", 1_000_000).await;
    let (next, next_bytes) = big_file(&b, "next.bin", 300_000).await;
    let pat = store.user_by_username("Pat").await.expect("db").expect("pat");
    let t = store.create_template("ratio", "2 to 1").await.expect("template");
    for (r, n) in [("ratio_bytes", 2), ("ratio_free_bytes", 1_000_000)] {
        store
            .set_template_allowance(t.id, r, "ever", Some(n))
            .await
            .expect("allowance");
    }
    store
        .apply_template(pat.id, t.id, thea_store::Apply::Absolute)
        .await
        .expect("apply");

    let (mut term, _) = Term::dial(b.port, None, None).await;
    term.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = term.open_transfers().await;
    // The free start covers the first megabyte...
    let (_, done) = term.download(ch, big, Vec::new(), None).await;
    assert!(done);
    // ...and then the ratio asks for uploads.
    let why = refused(&mut term, ch, next).await.expect("refused");
    assert!(why.starts_with("Upload something to download more"), "{why}");
    assert!(why.contains("ratio of 2 to 1"), "{why}");

    // An upload waiting for approval earns nothing yet.
    let main = store.library_by_name("main").await.expect("db").expect("main");
    let up = store
        .add_file(&thea_store::files::NewFile {
            library: main.id,
            name: "mine.bin",
            title: "",
            description: &[],
            description_text: "",
            size: 200_000,
            hash: [9; 32],
            file_date: 0,
            uploaded_by: Some(pat.id),
            status: thea_store::files::FileStatus::Pending,
        })
        .await
        .expect("add");
    assert!(
        refused(&mut term, ch, next).await.is_some(),
        "pending uploads do not count"
    );
    // Approved: 1 MB free + 2 × 200 kB − 1 MB = 400 kB, enough for 300 kB.
    store.approve_file(up.id, 0, None).await.expect("approve");
    let (got, done) = term.download(ch, next, Vec::new(), None).await;
    assert!(done && got == next_bytes);
}

#[tokio::test]
async fn a_priced_file_is_paid_for_once_with_a_share_for_its_uploader() {
    use thea_proto::msg::DialogKind;
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let store = &b.running.board.store;
    let (file, bytes) = big_file(&b, "song.mp3", 50_000).await;
    let pat = store.user_by_username("Pat").await.expect("db").expect("pat");
    let ann = store.user_by_username("Ann").await.expect("db").expect("ann");
    // Ann uploaded it; the library charges 10 credits a file.
    let f = store.file(file).await.expect("db").expect("file");
    store.set_library_price(f.library_id, 10).await.expect("price");
    store.set_uploader(file, Some(ann.id)).await.expect("uploader");
    store
        .add_credits(pat.id, 15, thea_store::credits::Source::Grant, "test")
        .await
        .expect("credits");

    let (mut term, _) = Term::dial(b.port, None, None).await;
    term.sign_in_to_main("Pat", "correct horse battery").await;
    // The list says the price before Download asks (C1).
    let files_ch = term.open_files().await;
    let FileNews::Files { files, .. } = term
        .files(
            files_ch,
            FileAsk::Library {
                library: f.library_id,
            },
        )
        .await
    else {
        panic!("files")
    };
    let listed = files.iter().find(|i| i.id == file).expect("listed");
    assert_eq!(listed.price, 10, "the library's price");
    let ch = term.open_transfers().await;
    let ask = TransferAsk::Download { file, from: 0 };

    // Asked first; no spends nothing.
    term.transfer(ch, ask.clone()).await;
    let (id, kind) = term.dialog().await;
    assert_eq!(
        kind,
        DialogKind::Confirm(
            "song.mp3 costs 10 credits to download (once: later downloads of it are free). You have 15 credits. Download it?"
                .into()
        )
    );
    term.answer(id, false).await;
    let TransferNews::Refused { why, .. } = term.transfer_news().await else {
        panic!("expected a refusal")
    };
    assert_eq!(why, "Not downloaded: nothing was spent.");
    assert_eq!(store.balance(pat.id).await.expect("balance"), 15);

    // Yes: paid, the uploader's share (D-73) is off by default, and it comes.
    term.transfer(ch, ask.clone()).await;
    let (id, _) = term.dialog().await;
    term.answer(id, true).await;
    let (got, done) = term.receive(ch, file, Vec::new(), None).await;
    assert!(done && got == bytes);
    assert_eq!(store.balance(pat.id).await.expect("balance"), 5);
    assert_eq!(store.balance(ann.id).await.expect("balance"), 0);

    // Again: no question, no charge.
    let (got, done) = term.download(ch, file, Vec::new(), None).await;
    assert!(done && got == bytes);
    assert_eq!(store.balance(pat.id).await.expect("balance"), 5);
    assert_eq!(
        logged(&b, "credit", 1).await,
        ["Pat: paid 10 credits for song.mp3"]
    );
}

#[tokio::test]
async fn too_few_credits_refuse_a_priced_file_and_uploaders_earn_their_share() {
    let b = board_with(|c| c.files.credit_share_percent = 50).await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let store = &b.running.board.store;
    let (file, _) = big_file(&b, "song.mp3", 1_000).await;
    let pat = store.user_by_username("Pat").await.expect("db").expect("pat");
    let ann = store.user_by_username("Ann").await.expect("db").expect("ann");
    store.set_file_price(file, 8).await.expect("price");
    store.set_uploader(file, Some(ann.id)).await.expect("uploader");

    let (mut term, _) = Term::dial(b.port, None, None).await;
    term.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = term.open_transfers().await;
    let why = refused(&mut term, ch, file).await.expect("refused");
    assert_eq!(why, "song.mp3 costs 8 credits, and you have 0 credits.");

    store
        .add_credits(pat.id, 8, thea_store::credits::Source::Grant, "test")
        .await
        .expect("credits");
    term.transfer(ch, TransferAsk::Download { file, from: 0 }).await;
    let (id, _) = term.dialog().await;
    term.answer(id, true).await;
    let (_, done) = term.receive(ch, file, Vec::new(), None).await;
    assert!(done);
    assert_eq!(store.balance(pat.id).await.expect("balance"), 0);
    assert_eq!(store.balance(ann.id).await.expect("balance"), 4, "half of 8");
    assert_eq!(
        logged(&b, "credit", 2).await,
        [
            "Pat: paid 8 credits for song.mp3",
            "Pat: Ann earned 4 credits for song.mp3"
        ]
    );
}

#[tokio::test]
async fn an_upload_notice_goes_only_to_its_uploader() {
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Sam").await;
    let store = &b.running.board.store;
    let uploads = store
        .library_by_name("uploads")
        .await
        .expect("db")
        .expect("uploads");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_transfers().await;
    let bytes = b"Pat's first try".to_vec();
    let TransferNews::UploadFrom { from } = pat.offer(ch, uploads.id, "first.txt", &bytes, None).await else {
        panic!("go ahead")
    };
    let TransferNews::Uploaded { pending, .. } = pat.send_upload(ch, &bytes, from).await else {
        panic!("uploaded")
    };
    assert!(pending);
    let first = store
        .file_by_name(uploads.id, "first.txt")
        .await
        .expect("db")
        .expect("file");
    // Turned down: its number is free again, and Sam's upload gets it.
    assert!(store.reject_file(first.id, None).await.expect("reject"));
    let sam = store.user_by_username("Sam").await.expect("db").expect("sam");
    let theirs = store
        .add_file(&thea_store::files::NewFile {
            library: uploads.id,
            name: "samfile.txt",
            title: "",
            description: &[],
            description_text: "",
            size: 3,
            hash: [7; 32],
            file_date: 0,
            uploaded_by: Some(sam.id),
            status: thea_store::files::FileStatus::Pending,
        })
        .await
        .expect("add");
    assert_eq!(theirs.id, first.id, "the number is used again");
    assert!(store.approve_file(theirs.id, 0, None).await.expect("approve"));
    // Pat's screen is drawn again for the change, and hears nothing of it.
    let heard = tokio::time::timeout(Duration::from_millis(2500), async {
        loop {
            if let ToTerminal::Notify(n) = pat.next().await
                && n.text.contains("samfile")
            {
                break n.text.clone();
            }
        }
    })
    .await;
    assert!(heard.is_err(), "Pat was told of Sam's file: {heard:?}");
}

#[tokio::test]
async fn uploads_wait_for_approval_then_others_download_them() {
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Sam").await;
    let store = &b.running.board.store;
    let (existing, existing_bytes) = big_file(&b, "already.bin", 1000).await;
    let uploads = store
        .library_by_name("uploads")
        .await
        .expect("db")
        .expect("uploads");
    let main = store.library_by_name("main").await.expect("db").expect("main");

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_transfers().await;
    let bytes: Vec<u8> = (0..150_000u32).map(|i| (i % 253) as u8).collect();

    // Refused before a byte is sent: Main takes no uploads, the bytes are
    // here already, the file is too big, the name is a path.
    let TransferNews::UploadRefused { why } = pat.offer(ch, main.id, "mine.bin", &bytes, None).await else {
        panic!("main is not writable")
    };
    assert!(why.contains("does not take uploads"), "{why}");
    let TransferNews::UploadRefused { why } =
        pat.offer(ch, uploads.id, "copy.bin", &existing_bytes, None).await
    else {
        panic!("duplicate")
    };
    assert!(
        why.contains("here already") && why.contains("already.bin"),
        "{why}"
    );
    let TransferNews::UploadRefused { why } = pat
        .offer(ch, uploads.id, "huge.bin", &bytes, Some(101 * 1024 * 1024))
        .await
    else {
        panic!("too big")
    };
    assert!(why.contains("up to 100.0 MB"), "{why}");
    let TransferNews::UploadRefused { why } = pat.offer(ch, uploads.id, "../evil", &bytes, None).await else {
        panic!("a path")
    };
    assert!(why.contains("/"), "{why}");
    let _ = existing;

    // Half, then the line goes; a new call goes on from what the board kept.
    let TransferNews::UploadFrom { from } = pat.offer(ch, uploads.id, "mine.bin", &bytes, None).await else {
        panic!("go ahead")
    };
    assert_eq!(from, 0);
    let chunk = thea_proto::transfer::CHUNK;
    pat.transfer(
        ch,
        TransferAsk::UploadChunk {
            offset: 0,
            data: bytes[..chunk].to_vec(),
        },
    )
    .await;
    assert!(matches!(pat.transfer_news().await, TransferNews::Received { .. }));
    drop(pat);
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_transfers().await;
    let TransferNews::UploadFrom { from } = pat.offer(ch, uploads.id, "mine.bin", &bytes, None).await else {
        panic!("go on")
    };
    assert_eq!(from, chunk as u64);
    let TransferNews::Uploaded { name, pending, .. } = pat.send_upload(ch, &bytes, from).await else {
        panic!("uploaded")
    };
    assert!(pending && name == "mine.bin");
    let f = store
        .file_by_name(uploads.id, "mine.bin")
        .await
        .expect("db")
        .expect("file");
    assert_eq!(f.uploader.as_deref(), Some("Pat"));
    let pat_user = store.user_by_username("Pat").await.expect("db").expect("pat");
    assert_eq!((pat_user.uploads, pat_user.upload_bytes), (1, 150_000));

    // Sam does not see it yet; Pat does.
    let (mut sam, _) = Term::dial(b.port, None, None).await;
    sam.sign_in_to_main("Sam", "correct horse battery").await;
    let sch = sam.open_files().await;
    let FileNews::Files { files, .. } = sam.files(sch, FileAsk::Library { library: uploads.id }).await else {
        panic!("files")
    };
    assert!(files.is_empty());
    let sam_t = sam.open_transfers().await;
    sam.transfer(sam_t, TransferAsk::Download { file: f.id, from: 0 })
        .await;
    assert!(matches!(sam.transfer_news().await, TransferNews::Refused { .. }));

    // The admin approves: Pat hears of it, and Sam downloads it.
    assert!(store.approve_file(f.id, 0, None).await.expect("approve"));
    let said = pat
        .until(|m| match m {
            ToTerminal::Notify(n) => Some(n.text.clone()),
            _ => None,
        })
        .await;
    assert!(said.contains("upload mine.bin was approved"), "{said}");
    let FileNews::Files { files, .. } = sam.files(sch, FileAsk::Library { library: uploads.id }).await else {
        panic!("files")
    };
    assert_eq!(files.len(), 1);
    let (got, done) = sam.download(sam_t, f.id, Vec::new(), None).await;
    assert!(done && got == bytes);
}

#[tokio::test]
async fn the_upload_button_opens_the_library_ready_to_upload() {
    let b = board().await;
    member(&b, "Pat").await;
    let uploads = b
        .running
        .board
        .store
        .library_by_name("uploads")
        .await
        .expect("db")
        .expect("uploads");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    assert_eq!(pat.press("I").await, "File libraries");
    let (hash, control) = (pat.hash.expect("screen"), pat.button("U"));
    pat.send(ToServer::Pressed { hash, control }).await;
    let here = pat
        .until(|m| match m {
            ToTerminal::Files(FileNews::UploadHere { library }) => Some(*library),
            _ => None,
        })
        .await;
    assert_eq!(here, uploads.id);
}

use thea_proto::search::{Found, Results, SearchAsk, SearchNews};

impl Term {
    /// From the main menu: Files, then Search; the window's channel.
    async fn open_search(&mut self) -> u32 {
        assert_eq!(self.press("I").await, "File libraries");
        let (hash, control) = (self.hash.expect("screen"), self.button("S"));
        self.send(ToServer::Pressed { hash, control }).await;
        self.until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Search,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await
    }

    async fn search(&mut self, channel: u32, ask: SearchAsk) -> SearchNews {
        self.conn
            .send(channel, &ToServer::Search(ask), true)
            .await
            .expect("send");
        self.until(|m| match m {
            ToTerminal::Search(n) => Some(n.clone()),
            _ => None,
        })
        .await
    }

    async fn find(&mut self, channel: u32, words: &str) -> Results {
        let mut news = self
            .search(channel, SearchAsk::Find { words: words.into() })
            .await;
        loop {
            match news {
                // A search the board ran again (a profile hidden or shown)
                // may come first.
                SearchNews::Results(r) if r.words != words => {}
                SearchNews::Results(r) => return *r,
                other => panic!("expected results, got {other:?}"),
            }
            news = self
                .until(|m| match m {
                    ToTerminal::Search(n) => Some(n.clone()),
                    _ => None,
                })
                .await;
        }
    }
}

#[tokio::test]
async fn a_library_in_a_forum_closed_by_read_is_closed_too() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let games = store.create_forum("games", "Games").await.expect("conf");
    store
        .set_permission(thea_store::permissions::Scope::Forum(games.id), "read", "sysop")
        .await
        .expect("perm");
    let lib = store
        .create_library(games.id, "gamefiles", "Game files", "files/gamefiles", true)
        .await
        .expect("library");
    store
        .add_file(&thea_store::files::NewFile {
            library: lib.id,
            name: "staffsecret.txt",
            title: "",
            description: b"",
            description_text: "staffsecret",
            size: 10,
            hash: [7; 32],
            file_date: 1_000,
            uploaded_by: None,
            status: thea_store::files::FileStatus::Approved,
        })
        .await
        .expect("file");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_search().await;
    assert!(
        pat.find(ch, "staffsecret").await.files.is_empty(),
        "Pat finds nothing"
    );
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    let ch = owl.open_search().await;
    assert_eq!(owl.find(ch, "staffsecret").await.files.len(), 1, "the admin does");
    // A library's own view still decides when it is set.
    store
        .set_permission(
            thea_store::permissions::Scope::Library {
                id: lib.id,
                forum: games.id,
            },
            "view",
            "true",
        )
        .await
        .expect("perm");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_search().await;
    assert_eq!(pat.find(ch, "staffsecret").await.files.len(), 1);
}

#[tokio::test]
async fn a_member_hears_when_the_admin_clears_their_words_elsewhere() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let pat_id = store.user_by_username("Pat").await.expect("db").expect("pat").id;
    store
        .set_profile(pat_id, "Harbor", "Hello there")
        .await
        .expect("profile");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    // As thea-conf does it: the change, then its log entry about Pat.
    let v0 = store.accounts_version().await.expect("version");
    store.clear_profile(pat_id).await.expect("clear");
    assert!(
        store.accounts_version().await.expect("version") > v0,
        "screens are told"
    );
    assert_eq!(
        store.profile(pat_id).await.expect("profile"),
        (String::new(), String::new())
    );
    store
        .log_activity(
            &thea_store::activity::Entry::new(
                thea_store::activity::Kind::Report,
                None,
                "cleared what Pat wrote about themselves (by the admin, with thea-conf)",
            )
            .about(pat_id),
        )
        .await
        .expect("log");
    let (_, kind) = pat.dialog().await;
    assert!(
        format!("{kind:?}").contains("The admin cleared what you wrote"),
        "{kind:?}"
    );
}

#[tokio::test]
async fn a_member_without_keys_hears_what_became_of_an_upload() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let pat_id = store.user_by_username("Pat").await.expect("db").expect("pat").id;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    // Turned down in thea-conf: the letter waits for keys Pat doesn't have.
    store
        .wait_mail(pat_id, "Your upload game.zip was turned down", b"")
        .await
        .expect("wait");
    store
        .log_activity(&thea_store::activity::Entry::new(
            thea_store::activity::Kind::FileRejected,
            None,
            "turned down game.zip (by the admin, with thea-conf)",
        ))
        .await
        .expect("log");
    let said = pat.notice(NoticeKind::Board).await;
    assert!(
        said.starts_with("Your upload game.zip was turned down. A letter about it waits"),
        "{said}"
    );
}

#[tokio::test]
async fn search_finds_what_the_visitor_may_see_and_opens_it() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    let staff = store
        .create_library(main.forum_id, "staff", "Staff files", "files/staff", false)
        .await
        .expect("library");
    store
        .set_permission(
            thea_store::permissions::Scope::Library {
                id: staff.id,
                forum: staff.forum_id,
            },
            "view",
            "sysop",
        )
        .await
        .expect("perm");
    let file = |library, name, text| thea_store::files::NewFile {
        library,
        name,
        title: "",
        description: b"",
        description_text: text,
        size: 10,
        hash: [name.len() as u8; 32],
        file_date: 1_000,
        uploaded_by: None,
        status: thea_store::files::FileStatus::Approved,
    };
    let modem = store
        .add_file(&file(main.id, "drivers.zip", "Drivers for the Zephyr modem"))
        .await
        .expect("file");
    let secret = store
        .add_file(&file(staff.id, "plans.zip", "Zephyr upgrade plans"))
        .await
        .expect("file");
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("sysop");
    let general = store.forum_by_name("main").await.expect("db").expect("main");
    let (topic, message) = store
        .new_topic(
            general.id,
            owl.id,
            "Line noise",
            &body("My zephyr squeals at night."),
            None,
        )
        .await
        .expect("topic");

    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let ch = pat.open_search().await;
    let r = pat.find(ch, "zephyr").await;
    // A file by a word of its description, not one in a library Pat can't
    // see; a forum message by a word of its body.
    let files: Vec<&str> = r.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(files, ["drivers.zip"]);
    assert_eq!(r.files[0].library, "Main");
    assert_eq!(r.messages.len(), 1);
    assert_eq!(
        (
            r.messages[0].id,
            r.messages[0].topic.as_str(),
            r.messages[0].author.as_deref()
        ),
        (message, "Line noise", Some("Night Owl"))
    );
    assert!(r.messages[0].snippet.contains("squeals"));
    assert!(r.documents.is_empty() && r.members.is_empty());
    // Documents by their words (placeholders filled), members by handle.
    let r = pat.find(ch, "disagree ideas").await;
    assert_eq!(r.documents.len(), 1);
    assert_eq!(r.documents[0].name, "rules");
    assert!(
        r.documents[0].title.starts_with("House rules of "),
        "{}",
        r.documents[0].title
    );
    assert!(!r.documents[0].title.contains('{'));
    let r = pat.find(ch, "owl").await;
    let members: Vec<&str> = r.members.iter().map(|m| m.username.as_str()).collect();
    assert_eq!(members, ["Night Owl"]);
    // Nothing to find in nothing.
    assert_eq!(
        pat.find(ch, " ** ").await,
        Results {
            words: " ** ".into(),
            ..Results::default()
        }
    );

    // A file Pat can't see does not open, even asked for by number.
    let SearchNews::Refused(_) = pat.search(ch, SearchAsk::Open(Found::File(secret.id))).await else {
        panic!("the staff file opened")
    };
    // A message opens its topic in a Forums window, at the message.
    pat.conn
        .send(
            ch,
            &ToServer::Search(SearchAsk::Open(Found::Message(message))),
            true,
        )
        .await
        .expect("send");
    let fc = pat
        .until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Forums,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await;
    let (opened, at) = pat
        .until(|m| match m {
            ToTerminal::Forum(ForumNews::Topic { topic, at, .. }) => Some((topic.id, *at)),
            _ => None,
        })
        .await;
    assert_eq!((opened, at), (topic, Some(message)));
    assert!(fc != ch);
    // A file opens its library in a Files window, with its details last.
    pat.conn
        .send(
            ch,
            &ToServer::Search(SearchAsk::Open(Found::File(modem.id))),
            true,
        )
        .await
        .expect("send");
    let mut seen = Vec::new();
    loop {
        match pat.next().await {
            ToTerminal::Files(FileNews::Libraries(_)) => seen.push("libraries".to_string()),
            ToTerminal::Files(FileNews::Files { library, .. }) => seen.push(library.name),
            ToTerminal::Files(FileNews::Details { file, .. }) => {
                seen.push(file.name);
                break;
            }
            _ => {}
        }
    }
    // Opening Main sees its new files, so the list comes again with the
    // new counts (#73).
    assert_eq!(seen, ["libraries", "main", "libraries", "drivers.zip"]);
}

#[tokio::test]
async fn guests_search_without_members() {
    let b = board().await;
    let store = &b.running.board.store;
    thea_server::join::set_guests(store, true).await.expect("guests");
    let (mut g, _) = Term::dial(b.port, None, None).await;
    g.screen().await;
    let (hash, control) = (g.hash.expect("screen"), g.button("G"));
    g.send(ToServer::Pressed { hash, control }).await;
    assert!(matches!(g.next_main().await, ToTerminal::SignedIn { .. }));
    assert_eq!(g.screen().await, "Welcome");
    assert_eq!(g.press("F2").await, "Main menu");
    let ch = g.open_search().await;
    let r = g.find(ch, "owl").await;
    assert!(r.members.is_empty(), "guests never see members");
    let r = g.find(ch, "disagree").await;
    assert_eq!(r.documents.len(), 1);
}

#[tokio::test]
async fn letters_bring_sealed_attachments_the_board_cannot_read() {
    use thea_e2e::attachment::{open_file, seal_file};
    use thea_e2e::letter::Attachment;
    use thea_proto::mail::AttachmentRef;

    let b = board().await;
    for h in ["Pat", "Ann", "Eve"] {
        member(&b, h).await;
    }
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pat_id = pat.make_keys().await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    let ann_id = ann.make_keys().await;

    // Two files, sealed on Pat's computer with keys of their own.
    let work = tempfile::tempdir().expect("dir");
    let notes: Vec<u8> = b"Meeting notes: the harbor plan, page after page. "
        .iter()
        .copied()
        .cycle()
        .take(150_000)
        .collect();
    let photo: Vec<u8> = (0..70_000u32).map(|i| (i * 7 % 256) as u8).collect();
    let mut sent = Vec::new();
    let pt = pat.open_transfers().await;
    for (name, data) in [("notes.txt", &notes), ("photo.raw", &photo)] {
        let plain = work.path().join(name);
        std::fs::write(&plain, data).expect("write");
        let sealed_path = work.path().join(format!("{name}.age"));
        let s = seal_file(&plain, &sealed_path).expect("seal");
        let sealed = std::fs::read(&sealed_path).expect("read");
        pat.transfer(
            pt,
            TransferAsk::Upload {
                library: 0,
                name: String::new(),
                size: sealed.len() as u64,
                hash: s.hash.to_vec(),
                title: String::new(),
                description: Vec::new(),
                attachment: true,
            },
        )
        .await;
        let TransferNews::UploadFrom { from: 0 } = pat.transfer_news().await else {
            panic!("expected to send from the start")
        };
        let TransferNews::Attached { hash } = pat.send_upload(pt, &sealed, 0).await else {
            panic!("expected attached")
        };
        assert_eq!(hash, s.hash.to_vec());
        sent.push((name, s, sealed));
    }

    // The letter carries their names and keys, sealed; the board gets only
    // sizes and hashes.
    let letter = Letter {
        from: "Pat".into(),
        to: vec!["Ann".into()],
        subject: "The plan".into(),
        body: body("Both files attached."),
        at: thea_store::now(),
        attachments: sent
            .iter()
            .map(|(name, s, _)| Attachment {
                name: (*name).into(),
                size: s.size,
                hash: s.hash.to_vec(),
                key: s.key.to_string(),
            })
            .collect(),
    };
    let envelope = seal(&letter, &pat_id, &[ann_id.public()]).expect("seal");
    let pc = pat.open_mail().await;
    let refs: Vec<AttachmentRef> = sent
        .iter()
        .map(|(_, s, sealed)| AttachmentRef {
            size: sealed.len() as u64,
            hash: s.hash.to_vec(),
        })
        .collect();
    pat.mail(
        pc,
        MailAsk::Send {
            to: vec!["Ann".into()],
            envelope,
            attachments: refs.clone(),
        },
    )
    .await;
    pat.mail_news(|n| matches!(n, MailNews::Sent).then_some(())).await;

    // The attachment folder holds the sealed bytes and nothing else.
    let cfg = &b.running.board.config;
    let folder = cfg.path(&cfg.paths.attachments);
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .expect("folder")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let hex = |h: &[u8]| h.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let mut want: Vec<String> = sent.iter().map(|(_, s, _)| hex(&s.hash)).collect();
    want.sort();
    assert_eq!(names, want);
    for (_, s, sealed) in &sent {
        let on_board = std::fs::read(folder.join(hex(&s.hash))).expect("file");
        assert_eq!(&on_board, sealed);
        assert!(!on_board.windows(24).any(|w| w == &notes[..24]), "no plain text");
        assert!(
            !on_board.windows(24).any(|w| w == &photo[100..124]),
            "no plain bytes"
        );
    }
    // The letter's words and the file names are not on the board either.
    let db = std::fs::read(cfg.path(&cfg.paths.database)).expect("db");
    assert!(!db.windows(9).any(|w| w == b"notes.txt"));

    // Pat's upload is taken: it cannot go out with a second letter.
    let again = seal(&letter, &pat_id, &[ann_id.public()]).expect("seal");
    pat.mail(
        pc,
        MailAsk::Send {
            to: vec!["Ann".into()],
            envelope: again,
            attachments: refs[..1].to_vec(),
        },
    )
    .await;
    pat.mail_news(|n| matches!(n, MailNews::Refused(_)).then_some(()))
        .await;

    // Ann opens the letter, fetches both files (not charged) and opens them.
    let ac = ann.open_mail().await;
    let inbox = ann.folder(ac, MailFolder::Inbox).await;
    assert_eq!(inbox.len(), 1);
    let opened = open_letter(&inbox[0].envelope, &ann_id).expect("opens").letter;
    let at = ann.open_transfers().await;
    for (a, info) in opened.attachments.iter().zip(&inbox[0].attachments) {
        assert_eq!(a.hash, info.hash, "the board's list matches the letter's");
        let (bytes, done) = ann.download(at, -info.id, Vec::new(), None).await;
        assert!(done);
        let got = work.path().join(format!("got-{}", a.name));
        let sealed_copy = work.path().join("fetched.age");
        std::fs::write(&sealed_copy, &bytes).expect("write");
        assert_eq!(open_file(&sealed_copy, &got, &a.key).expect("opens"), a.size);
        let want = if a.name == "notes.txt" { &notes } else { &photo };
        assert_eq!(&std::fs::read(&got).expect("read"), want);
    }

    // Eve has no copy: nothing to fetch.
    let (mut eve, _) = Term::dial(b.port, None, None).await;
    eve.sign_in_to_main("Eve", "correct horse battery").await;
    let et = eve.open_transfers().await;
    eve.transfer(
        et,
        TransferAsk::Download {
            file: -inbox[0].attachments[0].id,
            from: 0,
        },
    )
    .await;
    let TransferNews::Refused { .. } = eve.transfer_news().await else {
        panic!("Eve fetched someone else's attachment")
    };

    // The files stay while a copy of the letter does, and go with the last.
    ann.mail(ac, MailAsk::Delete { copy: inbox[0].copy }).await;
    ann.folder(ac, MailFolder::Inbox).await;
    assert_eq!(
        std::fs::read_dir(&folder)
            .expect("folder")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .count(),
        2
    );
    let pat_sent = pat.folder(pc, MailFolder::Sent).await;
    pat.mail(
        pc,
        MailAsk::Delete {
            copy: pat_sent[0].copy,
        },
    )
    .await;
    pat.folder(pc, MailFolder::Sent).await;
    assert_eq!(
        std::fs::read_dir(&folder)
            .expect("folder")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .count(),
        0
    );
}

#[tokio::test]
async fn moderators_check_approve_and_reject_uploads() {
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let uploads = store
        .library_by_name("uploads")
        .await
        .expect("db")
        .expect("uploads");

    // Pat sends two files; both wait.
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pat_id = pat.make_keys().await;
    let pm = pat.open_mail().await;
    assert_eq!(pat.press("M").await, "Main menu");
    let pt = pat.open_transfers().await;
    let good: Vec<u8> = (0..40_000u32).map(|i| (i % 241) as u8).collect();
    let bars: Vec<u8> = (0..30_000u32).map(|i| (i % 7) as u8).collect();
    for (name, bytes) in [("good.bin", &good), ("bars.bin", &bars)] {
        let TransferNews::UploadFrom { from } = pat.offer(pt, uploads.id, name, bytes, None).await else {
            panic!("go ahead")
        };
        let TransferNews::Uploaded { pending, .. } = pat.send_upload(pt, bytes, from).await else {
            panic!("uploaded")
        };
        assert!(pending);
    }
    let good_f = store
        .file_by_name(uploads.id, "good.bin")
        .await
        .expect("db")
        .expect("good");
    let bars_f = store
        .file_by_name(uploads.id, "bars.bin")
        .await
        .expect("db")
        .expect("bars");

    // Pat is no moderator.
    let pf = pat.open_files().await;
    let FileNews::Refused(_) = pat
        .files(
            pf,
            FileAsk::Approve {
                file: good_f.id,
                bonus_mib: 0,
            },
        )
        .await
    else {
        panic!("not Pat's to approve")
    };
    let FileNews::Waiting(none) = pat.files(pf, FileAsk::Waiting).await else {
        panic!("waiting")
    };
    assert!(none.is_empty(), "Pat moderates no library");

    // The admin sees both waiting, with the moderator's details.
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    let lf = owl.open_files().await;
    let FileNews::Waiting(waiting) = owl.files(lf, FileAsk::Waiting).await else {
        panic!("waiting")
    };
    let names: Vec<&str> = waiting.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["good.bin", "bars.bin"], "oldest first");
    let FileNews::Details {
        file,
        rights,
        looks_like,
        ..
    } = owl.files(lf, FileAsk::Details { file: bars_f.id }).await
    else {
        panic!("details")
    };
    assert!(file.pending && rights.manage && looks_like.is_empty());

    // Checking it is free: nothing charged, nothing counted.
    let lance_user = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("owl");
    let lt = owl.open_transfers().await;
    let (got, done) = owl.download(lt, bars_f.id, Vec::new(), None).await;
    assert!(done && got == bars);
    assert_eq!(store.downloads_since(lance_user.id, 0).await.expect("db"), (0, 0));
    assert!(store.file_use(Default::default()).await.expect("db").is_empty());

    // Approve one with a bonus, turn the other down.
    let FileNews::Moderated { text, .. } = owl
        .files(
            lf,
            FileAsk::Approve {
                file: good_f.id,
                bonus_mib: 2,
            },
        )
        .await
    else {
        panic!("approved")
    };
    assert!(
        text.contains("Approved good.bin") && text.contains("2.0 MB"),
        "{text}"
    );
    let pat_user = store.user_by_username("Pat").await.expect("db").expect("pat");
    assert_eq!(
        store.downloads_since(pat_user.id, 0).await.expect("db").0,
        -2 * 1024 * 1024
    );
    let reason = "Test patterns are not something to share.";
    let FileNews::Moderated { text, .. } = owl
        .files(
            lf,
            FileAsk::Reject {
                file: bars_f.id,
                reason: reason.into(),
            },
        )
        .await
    else {
        panic!("rejected")
    };
    assert!(text.contains("Turned down bars.bin"), "{text}");
    assert!(store.file(bars_f.id).await.expect("db").is_none());
    let path = thea_server::files::folder(&b.running.board.config, &uploads).join("bars.bin");
    assert!(!path.exists(), "deleted from the folder");
    let FileNews::Refused(_) = owl
        .files(
            lf,
            FileAsk::Approve {
                file: good_f.id,
                bonus_mib: 0,
            },
        )
        .await
    else {
        panic!("only once")
    };

    // Pat hears both by mail, at once.
    while pat.unread().await < 2 {}
    let inbox = pat.folder(pm, MailFolder::Inbox).await;
    let mut said: Vec<(String, String)> = inbox
        .iter()
        .map(|item| {
            let l = open_letter(&item.envelope, &pat_id).expect("opens").letter;
            let body = thea_rtext::Doc::from_cbor(&l.body).expect("body");
            (l.subject, thea_rtext::plain(&body))
        })
        .collect();
    said.sort();
    assert_eq!(said[0].0, "Your upload bars.bin was turned down");
    assert!(said[0].1.contains(reason), "{}", said[0].1);
    assert_eq!(said[1].0, "Your upload good.bin was approved");
    assert!(said[1].1.contains("2.0 MB"), "{}", said[1].1);
    assert!(store.waiting_mail(pat_user.id).await.expect("db").is_empty());
    let mut up = logged(&b, "upload", 2).await;
    up.sort();
    assert_eq!(
        up,
        [
            "Pat: bars.bin to uploads, waiting for approval",
            "Pat: good.bin to uploads, waiting for approval"
        ]
    );
    let approved = logged(&b, "file_approved", 1).await;
    assert_eq!(approved.len(), 1);
    assert!(
        approved[0].starts_with("Night Owl: good.bin in uploads: Approved"),
        "{approved:?}"
    );
    let rejected = logged(&b, "file_rejected", 1).await;
    assert_eq!(rejected.len(), 1);
    assert!(
        rejected[0].starts_with("Night Owl: bars.bin in uploads: Turned down"),
        "{rejected:?}"
    );
    // The reason is kept in the log too (the guide test's C6).
    assert!(
        rejected[0].ends_with(&format!("The reason: {reason}")),
        "{rejected:?}"
    );
    assert_eq!(
        logged(&b, "credit", 1).await,
        ["Night Owl: a bonus of 2 MB to Pat, for good.bin"]
    );
}

#[tokio::test]
async fn unmoderated_libraries_and_trusted_members_skip_moderation() {
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Quinn").await;
    let store = &b.running.board.store;
    let uploads = store
        .library_by_name("uploads")
        .await
        .expect("db")
        .expect("uploads");
    assert!(uploads.moderated, "libraries start moderated");
    let flag = store.flag_definition("trusted_uploader").await.expect("db");
    assert!(flag.is_some(), "every board has the trusted flag");

    let bytes: Vec<u8> = (0..20_000u32).map(|i| (i % 233) as u8).collect();
    async fn send(t: &mut Term, tr: u32, library: i64, name: &str, bytes: &[u8]) -> bool {
        let answer = t.offer(tr, library, name, bytes, None).await;
        let TransferNews::UploadFrom { from } = answer else {
            panic!("go ahead: {answer:?}")
        };
        let TransferNews::Uploaded { pending, .. } = t.send_upload(tr, bytes, from).await else {
            panic!("uploaded")
        };
        pending
    }

    // The admin switches moderation off: Pat's upload is in at once.
    store
        .set_library_moderated(uploads.id, false)
        .await
        .expect("switch");
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    pat.make_keys().await;
    let pt = pat.open_transfers().await;
    let pf = pat.open_files().await;
    let libs = pat.libraries(pf).await;
    assert!(libs.iter().any(|l| l.id == uploads.id && l.straight_in));
    assert!(!send(&mut pat, pt, uploads.id, "open.bin", &bytes).await);

    // On again: Quinn waits, until trusted.
    store
        .set_library_moderated(uploads.id, true)
        .await
        .expect("switch");
    let (mut quinn, _) = Term::dial(b.port, None, None).await;
    quinn.sign_in_to_main("Quinn", "correct horse battery").await;
    quinn.make_keys().await;
    let qt = quinn.open_transfers().await;
    let qf = quinn.open_files().await;
    let libs = quinn.libraries(qf).await;
    assert!(libs.iter().any(|l| l.id == uploads.id && !l.straight_in));
    assert!(send(&mut quinn, qt, uploads.id, "first.bin", &bytes[..15_000]).await);
    let q = store.user_by_username("Quinn").await.expect("db").expect("quinn");
    store.add_flag(q.id, "trusted_uploader").await.expect("flag");
    let libs = quinn.libraries(qf).await;
    assert!(libs.iter().any(|l| l.id == uploads.id && l.straight_in));
    assert!(!send(&mut quinn, qt, uploads.id, "second.bin", &bytes[..10_000]).await);
    let second = store
        .file_by_name(uploads.id, "second.bin")
        .await
        .expect("db")
        .expect("second");
    assert_eq!(second.status, thea_store::files::FileStatus::Approved);
}

#[tokio::test]
async fn duplicates_and_counts_give_away_nothing_hidden() {
    let b = board().await;
    starter_files(&b).await;
    member(&b, "Pat").await;
    member(&b, "Quinn").await;
    let store = &b.running.board.store;
    let main = store.library_by_name("main").await.expect("db").expect("main");
    let uploads = store
        .library_by_name("uploads")
        .await
        .expect("db")
        .expect("uploads");

    // A second forum with a library of its own and one new file.
    let sailing = store.create_forum("sailing", "Sailing").await.expect("conf");
    let charts = store
        .create_library(sailing.id, "charts", "Charts", "files/charts", false)
        .await
        .expect("charts");
    let dir = thea_server::files::folder(&b.running.board.config, &charts);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("bay.txt"), "soundings").expect("write");
    thea_server::files::scan(store, &b.running.board.config, &charts)
        .await
        .expect("scan");

    // "New files" counts every library on the board, as its list does,
    // and drops as Main is opened.
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let pt = pat.open_transfers().await;
    let (ch, _, _) = pat.open_files_listing().await;
    assert_eq!(pat.new_total(ch).await, 1, "Main was opened with the window");
    let FileNews::NewFiles(new) = pat.files(ch, FileAsk::NewFiles).await else {
        panic!("new files")
    };
    assert_eq!(new.len(), 1);

    // Main is closed to members: its files are not named to Pat.
    store
        .set_permission(
            thea_store::permissions::Scope::Library {
                id: main.id,
                forum: main.forum_id,
            },
            "view",
            "sysop",
        )
        .await
        .expect("permission");
    // `bbs.files` counts only what the member may see: Charts' one file.
    let pat_id = store.user_by_username("Pat").await.expect("db").expect("pat").id;
    let table = thea_server::facts::Table::default();
    assert_eq!(store.file_count().await.expect("db"), 3);
    assert_eq!(
        thea_server::files::file_count(store, &table, pat_id, false).await,
        1
    );
    let welcome =
        std::fs::read(thea_server::files::folder(&b.running.board.config, &main).join("welcome.txt"))
            .expect("welcome");
    pat.make_keys().await;
    let TransferNews::UploadRefused { why } = pat.offer(pt, uploads.id, "copy.txt", &welcome, None).await
    else {
        panic!("refused")
    };
    assert_eq!(why, "The board has that file already.");

    // Nor is someone else's waiting upload; the uploader is told where.
    let mine: Vec<u8> = (0..5000u32).map(|i| (i % 199) as u8).collect();
    let TransferNews::UploadFrom { from } = pat.offer(pt, uploads.id, "mine.bin", &mine, None).await else {
        panic!("go ahead")
    };
    let TransferNews::Uploaded { pending: true, .. } = pat.send_upload(pt, &mine, from).await else {
        panic!("pending")
    };
    let TransferNews::UploadRefused { why } = pat.offer(pt, uploads.id, "again.bin", &mine, None).await
    else {
        panic!("refused")
    };
    assert!(why.contains("as mine.bin in"), "{why}");
    let (mut quinn, _) = Term::dial(b.port, None, None).await;
    quinn.sign_in_to_main("Quinn", "correct horse battery").await;
    quinn.make_keys().await;
    let qt = quinn.open_transfers().await;
    let TransferNews::UploadRefused { why } = quinn.offer(qt, uploads.id, "same.bin", &mine, None).await
    else {
        panic!("refused")
    };
    assert_eq!(why, "The board has that file already.");
}

#[tokio::test]
async fn a_removed_member_is_logged_off_and_their_username_held() {
    use thea_server::removal::{self, How};
    let b = board().await;
    let store = &b.running.board.store;
    let (mut t, m) = try_join(&b, "Pat", None).await;
    assert!(matches!(m, ToTerminal::SignedIn { .. }), "{m:?}");
    assert_eq!(t.screen().await, "Welcome");
    let pat = store.user_by_username("Pat").await.expect("db").expect("Pat");

    let r = removal::remove(store, &b.running.board.config, pat.id, How::Remove)
        .await
        .expect("remove");
    assert!(r.text.starts_with("Removed Pat."), "{}", r.text);
    let reason = loop {
        match tokio::time::timeout(std::time::Duration::from_secs(5), t.next()).await {
            Ok(ToTerminal::Bye { reason }) => break reason,
            Ok(_) => continue,
            Err(_) => panic!("not signed out"),
        }
    };
    assert!(reason.contains("closed your account"), "{reason}");

    // Nobody can join as Pat for a while, and is not told why.
    let (t, m) = try_join(&b, "pat", None).await;
    assert!(!matches!(m, ToTerminal::SignedIn { .. }), "{m:?}");
    assert!(
        t.texts().iter().any(|s| s.starts_with("That username is taken")),
        "{:?}",
        t.texts()
    );

    // The only admin stays.
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("owl");
    let e = removal::remove(store, &b.running.board.config, owl.id, How::Remove)
        .await
        .expect_err("refused");
    assert!(e.contains("only admin"), "{e}");
}

impl Term {
    async fn send_on(&mut self, channel: u32, m: ToServer) {
        self.conn.send(channel, &m, true).await.expect("send");
    }

    /// Opens a Admin window; its channel.
    async fn open_admin(&mut self, page: thea_proto::admin::AdminPage) -> u32 {
        use thea_proto::msg::SlotKind;
        self.send(ToServer::OpenAdmin(page)).await;
        self.until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Admin,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await
    }

    async fn admin_news(&mut self) -> thea_proto::admin::AdminNews {
        self.until(|m| match m {
            ToTerminal::Admin(n) => Some(n.clone()),
            _ => None,
        })
        .await
    }
}

#[tokio::test]
async fn the_admin_sees_whos_online_reads_the_log_and_disconnects() {
    use thea_proto::admin::{AdminAsk, AdminNews, AdminPage};
    let b = board().await;
    let (mut bob, m) = try_join(&b, "Bob", None).await;
    assert!(matches!(m, ToTerminal::SignedIn { .. }), "{m:?}");
    bob.screen().await;
    let (mut pat, _) = try_join(&b, "Pat", None).await;
    pat.screen().await;

    // A member without powers gets no Admin menu, and no window.
    bob.send(ToServer::OpenAdmin(AdminPage::Who)).await;
    bob.sync().await;
    assert!(
        bob.dialogs.iter().any(|d| d.contains("for the admin")),
        "{:?}",
        bob.dialogs
    );

    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.screen().await;
    owl.sign_in("Night Owl", "correct horse battery", false).await;
    let powers = owl
        .until(|m| match m {
            ToTerminal::Powers(p) => Some(p.clone()),
            _ => None,
        })
        .await;
    assert_eq!(powers, AdminPage::ALL);
    owl.screen().await;

    // Who's online: Bob, with where he called from and his screen.
    let who = owl.open_admin(AdminPage::Who).await;
    assert_eq!(owl.admin_news().await, AdminNews::Opened(AdminPage::Who));
    let AdminNews::Who(list) = owl.admin_news().await else {
        panic!("no list")
    };
    let line = list.iter().find(|l| l.username == "Bob").expect("Bob is on");
    assert_eq!(line.screen, "welcome");
    assert!(line.address.contains("127.0.0.1"), "{}", line.address);
    let pat_connection = list
        .iter()
        .find(|l| l.username == "Pat")
        .expect("Pat is on")
        .connection;
    assert!(list.iter().any(|l| l.username == "Night Owl" && l.you));

    // The log: Bob's arrival.
    owl.open_admin(AdminPage::Log).await;
    assert_eq!(owl.admin_news().await, AdminNews::Opened(AdminPage::Log));
    let AdminNews::Log {
        rows, fresh: true, ..
    } = owl.admin_news().await
    else {
        panic!("no log")
    };
    assert!(
        rows.iter()
            .any(|r| r.kind == "new_member" && r.who.starts_with("Bob")),
        "{rows:?}"
    );

    // Pat is disconnected and sees why; the log follows.
    owl.send_on(
        who,
        ToServer::Admin(AdminAsk::Disconnect {
            connection: pat_connection,
            reason: "testing the admin menu".into(),
        }),
    )
    .await;
    let reason = loop {
        if let ToTerminal::Bye { reason } = pat.next().await {
            break reason;
        }
    };
    assert_eq!(reason, "The admin disconnected you: testing the admin menu");
    let mut said = None;
    let mut followed = false;
    while said.is_none() || !followed {
        match owl.admin_news().await {
            AdminNews::Done(t) => said = Some(t),
            AdminNews::Log {
                rows, fresh: false, ..
            } => {
                followed |= rows.iter().any(|r| r.kind == "kicked");
            }
            _ => {}
        }
    }
    assert_eq!(
        said.as_deref(),
        Some(format!("Pat on connection {pat_connection} is disconnected.").as_str())
    );

    // Not your own call.
    owl.send_on(
        who,
        ToServer::Admin(AdminAsk::Disconnect {
            connection: list.iter().find(|l| l.you).expect("me").connection,
            reason: String::new(),
        }),
    )
    .await;
    loop {
        if let AdminNews::Refused(why) = owl.admin_news().await {
            assert!(why.contains("your own visit"), "{why}");
            break;
        }
    }

    // A helper trusted with the monitor cannot hang up on the admin (C5).
    let store = &b.running.board.store;
    let bob_id = store.user_by_username("Bob").await.expect("db").expect("Bob").id;
    store.add_flag(bob_id, "helper").await.expect("flag");
    store
        .set_permission(
            thea_store::permissions::Scope::System,
            "admin.monitor",
            "admin or helper",
        )
        .await
        .expect("set");
    let owl_connection = list.iter().find(|l| l.you).expect("me").connection;
    let bob_who = bob.open_admin(AdminPage::Who).await;
    bob.send_on(
        bob_who,
        ToServer::Admin(AdminAsk::Disconnect {
            connection: owl_connection,
            reason: "mutiny".into(),
        }),
    )
    .await;
    loop {
        if let AdminNews::Refused(why) = bob.admin_news().await {
            assert_eq!(
                why,
                "Night Owl is an admin: only another admin can disconnect them."
            );
            break;
        }
    }
}

#[tokio::test]
async fn the_admin_approves_turns_away_and_broadcasts() {
    use thea_proto::admin::{AdminAsk, AdminNews, AdminPage};
    let b = board().await;
    let store = &b.running.board.store;
    let (mut bob, _) = try_join(&b, "Bob", None).await;
    bob.screen().await;
    let (mut pat, _) = try_join(&b, "Pat", None).await;
    pat.screen().await;
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.screen().await;
    owl.sign_in("Night Owl", "correct horse battery", false).await;
    owl.screen().await;

    let waiting = owl.open_admin(AdminPage::Waiting).await;
    let members = loop {
        if let AdminNews::Waiting { members, may, .. } = owl.admin_news().await {
            assert_eq!(may, [true, true]);
            break members;
        }
    };
    let names: Vec<&str> = members.iter().map(|m| m.username.as_str()).collect();
    assert_eq!(names, ["Bob", "Pat"], "approval mode by default");
    // When and where from, to judge them by (the guide test's C6).
    assert_eq!(members[0].address, "127.0.0.1");
    assert!(members[0].joined > 0);

    // The open window follows the board: Cal joins and is listed (A21).
    let (mut cal, _) = try_join(&b, "Cal", None).await;
    cal.screen().await;
    loop {
        if let AdminNews::Waiting { members, .. } = owl.admin_news().await
            && members.iter().any(|m| m.username == "Cal")
        {
            break;
        }
    }

    // What the admin asks is answered; lists the board sends meanwhile
    // are skipped.
    async fn done(owl: &mut Term) -> String {
        loop {
            match owl.admin_news().await {
                AdminNews::Done(said) => return said,
                AdminNews::Waiting { .. } => {}
                other => panic!("{other:?}"),
            }
        }
    }
    owl.send_on(
        waiting,
        ToServer::Admin(AdminAsk::Approve {
            username: "Bob".into(),
        }),
    )
    .await;
    let said = done(&mut owl).await;
    assert!(said.starts_with("Approved Bob"), "{said}");
    let AdminNews::Waiting { members, .. } = owl.admin_news().await else {
        panic!("no list")
    };
    assert_eq!(members.len(), 2, "Pat and Cal still wait");
    owl.send_on(
        waiting,
        ToServer::Admin(AdminAsk::TurnAway {
            username: "Pat".into(),
        }),
    )
    .await;
    let said = done(&mut owl).await;
    assert!(said.starts_with("Turned Pat away"), "{said}");
    assert!(store.user_by_username("Pat").await.expect("db").is_none());
    let reason = loop {
        if let ToTerminal::Bye { reason } = pat.next().await {
            break reason;
        }
    };
    assert!(reason.contains("closed your account"), "{reason}");

    let cast = owl.open_admin(AdminPage::Broadcast).await;
    owl.send_on(
        cast,
        ToServer::Admin(AdminAsk::Broadcast {
            text: "Back in ten minutes".into(),
        }),
    )
    .await;
    loop {
        if let AdminNews::Done(said) = owl.admin_news().await {
            assert!(said.starts_with("Sent to everyone on"), "{said}");
            break;
        }
    }
    let heard = bob
        .until(|m| match m {
            ToTerminal::Notify(n) if n.text.contains("ten minutes") => Some(n.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(heard, "Back in ten minutes");
}

/// The field with this label's opening value.
fn field_value(t: &Term, label: &str) -> String {
    t.shown()
        .items
        .iter()
        .find_map(|i| match i {
            RItem::Field { label: l, value, .. } if l == label => Some(value.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no field {label}"))
}

/// Signs in, remembered; returns the token.
async fn remembered_sign_in(b: &TestBoard) -> (Term, String) {
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", true).await;
    let ToTerminal::SignedIn {
        token: Some(token), ..
    } = t.next_main().await
    else {
        panic!("expected a token")
    };
    assert_eq!(t.screen().await, "Welcome");
    (t, token)
}

#[tokio::test]
async fn members_say_where_they_are_change_their_password_and_forget_computers() {
    let b = board().await;
    let (mut a, token_a) = remembered_sign_in(&b).await;
    let (mut t, token_b) = remembered_sign_in(&b).await;
    assert_eq!(t.press("C").await, "Main menu");
    assert_eq!(t.press("E").await, "Your settings");
    let texts = t.texts();
    assert!(texts.contains(&"Computers that remember you, newest first:".to_string()));
    let list = texts.iter().find(|s| s.contains("last here")).expect("the list");
    assert_eq!(list.lines().count(), 2, "{list}");

    // Where they are and a line about them: saved, shown, found.
    assert_eq!(field_value(&t, "A town, a state or a country"), "");
    t.submit(
        "S",
        vec![
            ("A town, a state or a country", text("Lisbon")),
            ("What you like, what you do", text("Old games and new modems")),
        ],
    )
    .await;
    assert_eq!(t.screen().await, "Your settings");
    assert_eq!(field_value(&t, "A town, a state or a country"), "Lisbon");
    assert_eq!(
        field_value(&t, "What you like, what you do"),
        "Old games and new modems"
    );
    let store = &b.running.board.store;
    let found = store.search_members("lisbon", 10).await.expect("search");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].about, "Old games and new modems");

    // This computer is marked among the alike ones (C11).
    assert!(
        t.texts().iter().any(|l| l.contains("(this computer)")),
        "{:?}",
        t.texts()
    );
    // Forget the others, after a question (C11): computer A, still on,
    // hears that it was forgotten and drops its token (A25)...
    let (mut dialog, mut kind) = t.press_for_dialog("O").await;
    // The save before it said so first.
    while matches!(kind, thea_proto::msg::DialogKind::Message(_)) {
        (dialog, kind) = t.dialog().await;
    }
    assert!(
        matches!(&kind, thea_proto::msg::DialogKind::Confirm(q) if q.contains("every other computer")),
        "{kind:?}"
    );
    t.answer(dialog, true).await;
    t.screen().await;
    a.until(|m| matches!(m, ToTerminal::ForgetSignIn).then_some(()))
        .await;
    let told = a.notice(NoticeKind::Board).await;
    assert!(told.contains("no longer remembers you"), "{told}");
    drop(a);
    // ...and its old token, tried again, is dropped with a word.
    let (mut others, _) = Term::dial(b.port, Some(token_a), None).await;
    others
        .until(|m| matches!(m, ToTerminal::ForgetSignIn).then_some(()))
        .await;
    assert_eq!(others.screen().await, "Sign in");
    let said = match others.dialog().await.1 {
        thea_proto::msg::DialogKind::Message(text) => text,
        other => panic!("{other:?}"),
    };
    assert!(said.contains("no longer remembers you"), "{said}");
    drop(others);

    // A new password needs the one in use.
    assert_eq!(t.press("P").await, "Your password");
    let fields = |now: &str| {
        vec![
            ("The one you sign in with", text(now)),
            ("At least 10 characters", text("a brand new password")),
            ("The same again", text("a brand new password")),
        ]
    };
    t.submit("S", fields("not my password")).await;
    assert_eq!(t.screen().await, "Your password");
    assert!(
        t.texts().contains(&"That is not your password now.".to_string()),
        "{:?}",
        t.texts()
    );
    t.submit("S", fields("correct horse battery")).await;
    t.screen().await;
    t.dialogs.clear();
    t.sync().await;
    assert!(
        t.dialogs
            .iter()
            .any(|d| d.contains("Your password has been changed.")),
        "{:?}",
        t.dialogs
    );
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("owl");
    assert!(
        store
            .is_password(owl.id, "a brand new password")
            .await
            .expect("db")
    );

    // Forget this one too: the terminal is told to drop its token, and
    // the token no longer signs in.
    assert_eq!(t.shown().title, "Main menu");
    assert_eq!(t.press("E").await, "Your settings");
    t.submit("F", vec![]).await;
    t.until(|m| matches!(m, ToTerminal::ForgetSignIn).then_some(()))
        .await;
    assert!(store.remembered(owl.id).await.expect("db").is_empty());
    let (mut again, _) = Term::dial(b.port, Some(token_b), None).await;
    assert_eq!(again.screen().await, "Sign in");
}

#[tokio::test]
async fn a_member_found_in_search_gets_a_letter() {
    let b = board().await;
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Night Owl", "correct horse battery").await;
    let ch = pat.open_search().await;
    pat.conn
        .send(
            ch,
            &ToServer::Search(SearchAsk::Open(Found::Member("night owl".into()))),
            true,
        )
        .await
        .expect("send");
    let to = pat
        .until(|m| match m {
            ToTerminal::Mail(thea_proto::mail::MailNews::Write { to }) => Some(to.clone()),
            _ => None,
        })
        .await;
    assert_eq!(to, "Night Owl");
    let SearchNews::Refused(why) = pat
        .search(ch, SearchAsk::Open(Found::Member("Nobody Here".into())))
        .await
    else {
        panic!("a letter to nobody")
    };
    assert!(why.contains("not on the board"), "{why}");
}

#[tokio::test]
async fn members_fill_in_the_admins_fields_and_search_sees_what_it_may() {
    use thea_proto::profile::{FieldKind, ProfileAsk, ProfileNews};
    use thea_store::profile::{Kind, ProfileField, ShownTo};
    let b = board().await;
    member(&b, "Pat").await;
    let store = &b.running.board.store;
    let field = |key: &str, label: &str, kind: Kind, shown_to: ShownTo| ProfileField {
        key: key.into(),
        label: label.into(),
        kind,
        choices: vec!["Amiga".into(), "Atari ST".into()],
        help: String::new(),
        shown_to,
    };
    for f in [
        field("computer", "Computer", Kind::Choice, ShownTo::Members),
        field("birthday", "Birthday", Kind::Date, ShownTo::Admins),
        field("bio", "Bio", Kind::Paragraph, ShownTo::Members),
    ] {
        store.add_profile_field(&f).await.expect("field");
    }

    // The admin fills them in from Settings → More about you.
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    assert_eq!(owl.press("E").await, "Your settings");
    let (hash, control) = (owl.hash.expect("screen"), owl.button("M"));
    owl.send(ToServer::Pressed { hash, control }).await;
    let ch = owl
        .until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Profile,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await;
    let form = |m: &ToTerminal| match m {
        ToTerminal::Profile(ProfileNews::Form { fields, location, .. }) => {
            Some((fields.clone(), location.clone()))
        }
        _ => None,
    };
    let (fields, _) = owl.until(form).await;
    let kinds: Vec<&FieldKind> = fields.iter().map(|f| &f.kind).collect();
    assert_eq!(
        kinds,
        [
            &FieldKind::Choice(vec!["Amiga".into(), "Atari ST".into()]),
            &FieldKind::Date,
            &FieldKind::Paragraph
        ]
    );
    assert!(fields[1].admin_only && !fields[0].admin_only);
    let save = |location: &str, birthday: &str| {
        ToServer::Profile(ProfileAsk::Save {
            location: location.into(),
            about: "Admin here".into(),
            values: vec![
                ("computer".into(), "amiga".into()),
                ("birthday".into(), birthday.into()),
                ("bio".into(), "Ran a board in 1991.\nStill here.".into()),
            ],
        })
    };
    let answer = |m: &ToTerminal| match m {
        ToTerminal::Profile(n @ (ProfileNews::Saved(_) | ProfileNews::Refused(_))) => Some(n.clone()),
        _ => None,
    };
    // A bad date saves nothing at all.
    owl.conn
        .send(ch, &save("Lisbon", "1971-02-30"), true)
        .await
        .expect("send");
    let ProfileNews::Refused(why) = owl.until(answer).await else {
        panic!("a bad date was taken")
    };
    assert!(why.starts_with("Birthday: there is no 1971-02-30"), "{why}");
    assert_eq!(store.profile(1).await.expect("db").0, "");
    owl.conn
        .send(ch, &save("Lisbon", "1971-3-14"), true)
        .await
        .expect("send");
    let ProfileNews::Saved(_) = owl.until(answer).await else {
        panic!("not saved")
    };
    let (fields, location) = owl.until(form).await;
    assert_eq!(location, "Lisbon");
    // Settings is drawn again, so its facts show the new words.
    assert_eq!(owl.screen().await, "Your settings");
    let values: Vec<&str> = fields.iter().map(|f| f.value.as_str()).collect();
    assert_eq!(
        values,
        ["Amiga", "1971-03-14", "Ran a board in 1991.\nStill here."]
    );

    // A member sees and searches the members' fields only.
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let sc = pat.open_search().await;
    let r = pat.find(sc, "amiga").await;
    assert_eq!(r.members.len(), 1);
    assert_eq!(
        r.members[0].fields,
        [
            ("Computer".to_string(), "Amiga".to_string()),
            ("Bio".to_string(), "Ran a board in 1991.\nStill here.".to_string())
        ]
    );
    assert!(pat.find(sc, "1971-03-14").await.members.is_empty());
    // The admin sees and searches the admin's ones too, marked.
    owl.send(ToServer::Navigate(Nav::Back)).await;
    assert_eq!(owl.screen().await, "Main menu");
    let sc = owl.open_search().await;
    let r = owl.find(sc, "1971-03-14").await;
    assert_eq!(r.members.len(), 1);
    assert!(
        r.members[0]
            .fields
            .contains(&("Birthday (admin only)".to_string(), "1971-03-14".to_string())),
        "{:?}",
        r.members[0].fields
    );
}

#[tokio::test]
async fn pictures_go_up_at_once_and_enough_reports_hide_a_profile() {
    use thea_proto::moderation::Reportable;
    use thea_proto::profile::{ProfileAsk, ProfileNews};
    use thea_store::moderation::What;
    let b = board().await;
    member(&b, "Pat").await;
    member(&b, "Ann").await;
    let store = &b.running.board.store;
    store.set_report_limit(2).await.expect("limit");
    let owl_id = store
        .user_by_username("Night Owl")
        .await
        .expect("db")
        .expect("owl")
        .id;

    // Night Owl sends a wide PNG from About you; the board keeps a square.
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.sign_in_to_main("Night Owl", "correct horse battery").await;
    assert_eq!(owl.press("E").await, "Your settings");
    let (hash, control) = (owl.hash.expect("screen"), owl.button("M"));
    owl.send(ToServer::Pressed { hash, control }).await;
    let ch = owl
        .until(|m| match m {
            ToTerminal::OpenSlot {
                channel,
                kind: SlotKind::Profile,
                ..
            } => Some(*channel),
            _ => None,
        })
        .await;
    let form = |m: &ToTerminal| match m {
        ToTerminal::Profile(ProfileNews::Form { picture, hidden, .. }) => Some((picture.clone(), *hidden)),
        _ => None,
    };
    assert_eq!(owl.until(form).await, (None, false));
    let answer = |m: &ToTerminal| match m {
        ToTerminal::Profile(n @ (ProfileNews::Saved(_) | ProfileNews::Refused(_))) => Some(n.clone()),
        _ => None,
    };
    let bad = ToServer::Profile(ProfileAsk::Picture(b"not a picture".to_vec()));
    owl.conn.send(ch, &bad, true).await.expect("send");
    assert!(matches!(owl.until(answer).await, ProfileNews::Refused(_)));
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(400, 200, image::Rgb([200, 30, 30]))
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("png");
    let send = ToServer::Profile(ProfileAsk::Picture(png.into_inner()));
    owl.conn.send(ch, &send, true).await.expect("send");
    assert!(matches!(owl.until(answer).await, ProfileNews::Saved(_)));
    let (picture, _) = owl.until(form).await;
    let shown = image::load_from_memory(&picture.expect("a picture")).expect("jpeg");
    assert_eq!((shown.width(), shown.height()), (256, 256));
    store
        .set_profile(owl_id, "Lisbon", "Up all night")
        .await
        .expect("profile");

    // Pat sees it in Search at once, small.
    let (mut pat, _) = Term::dial(b.port, None, None).await;
    pat.sign_in_to_main("Pat", "correct horse battery").await;
    let sc = pat.open_search().await;
    let r = pat.find(sc, "owl").await;
    let small = image::load_from_memory(r.members[0].picture.as_deref().expect("small")).expect("jpeg");
    assert_eq!(small.width(), 96);
    assert!(!r.members[0].hidden);

    // Reports: a reason is needed, one each, and not of oneself.
    let report = |reason: &str| ToServer::Report {
        what: Reportable::Profile("Night Owl".into()),
        reason: reason.into(),
    };
    let said = |t: thea_proto::msg::DialogKind| match t {
        thea_proto::msg::DialogKind::Message(text) => text,
        other => panic!("{other:?}"),
    };
    pat.send(report("  ")).await;
    assert!(said(pat.dialog().await.1).starts_with("Please say what is wrong"));
    pat.send(report("rude picture")).await;
    assert!(said(pat.dialog().await.1).starts_with("Thank you"));
    // The admin, on, is told (the guide test's A16).
    let told = owl.notice(NoticeKind::Board).await;
    assert!(
        told.starts_with("Pat reported Night Owl's profile: rude picture."),
        "{told}"
    );
    pat.send(report("still rude")).await;
    assert!(said(pat.dialog().await.1).contains("already"));
    assert!(!store.is_hidden(What::Profile, owl_id).await.expect("db"));
    owl.send(report("me")).await;
    assert!(said(owl.dialog().await.1).contains("your own profile"));

    // A second member's report hides it: Pat no longer sees or finds it.
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.sign_in_to_main("Ann", "correct horse battery").await;
    ann.send(report("not nice")).await;
    assert!(said(ann.dialog().await.1).starts_with("Thank you"));
    assert!(owl.notice(NoticeKind::Board).await.starts_with("Ann reported"));
    assert!(
        owl.notice(NoticeKind::Board)
            .await
            .contains("is hidden after its reports")
    );
    assert!(store.is_hidden(What::Profile, owl_id).await.expect("db"));
    // Pat's open Search window follows (the guide test's C28): it
    // searched for "owl" last, and now shows the profile hidden.
    let again = pat
        .until(|m| match m {
            ToTerminal::Search(SearchNews::Results(r)) if r.members.first().is_some_and(|m| m.hidden) => {
                Some(r.words.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(again, "owl");
    assert!(pat.find(sc, "lisbon").await.members.is_empty());
    let r = pat.find(sc, "owl").await;
    let m = &r.members[0];
    assert!(m.hidden && m.picture.is_none() && m.location.is_empty() && m.about.is_empty());
    // The admin still sees it all, marked; the log has both reports.
    let reported = store.reported().await.expect("db");
    assert_eq!(reported.len(), 1);
    assert_eq!(reported[0].reports.len(), 2);
    assert!(reported[0].hidden.is_some());

    // Looks fine: shown again.
    store.clear_reports(What::Profile, owl_id).await.expect("clear");
    let r = pat.find(sc, "lisbon").await;
    assert!(!r.members[0].hidden && r.members[0].picture.is_some());
}

// ----- add-on windows (M7 step 7.2) ------------------------------------

/// Builds `addons/hello` once and installs it on `b`, granted and on.
async fn install_hello(b: &TestBoard) {
    install_addon(b, "hello", &[]).await;
}

/// Builds the add-ons once (the test ones, `hello` and `probe`, and the
/// samples), then installs `name` on the board with `settings`, granted
/// and on, and waits for it to run.
async fn install_addon(b: &TestBoard, name: &str, settings: &[(&str, &str)]) {
    use std::sync::OnceLock;
    static BUILT: OnceLock<std::path::PathBuf> = OnceLock::new();
    let root = BUILT.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let target = root.join("target/addons");
        // One at a time: built together, cargo would give each the hooks
        // (features) of every other.
        for name in ["hello", "probe", "trivia", "poll"] {
            let status = std::process::Command::new(env!("CARGO"))
                .args(["build", "--release", "--quiet", "-p", name])
                .arg("--target-dir")
                .arg(&target)
                .current_dir(root.join("addons"))
                .env_remove("CARGO_TARGET_DIR")
                .env_remove("RUSTFLAGS")
                .status()
                .expect("cargo");
            assert!(status.success(), "building {name}");
        }
        root
    });
    let pkg = tempfile::tempdir().expect("dir");
    let source = root.join("addons").join(name);
    std::fs::copy(source.join("addon.toml"), pkg.path().join("addon.toml")).expect("manifest");
    let wasm = format!("{name}.wasm");
    std::fs::copy(
        root.join("target/addons/wasm32-wasip2/release").join(&wasm),
        pkg.path().join(&wasm),
    )
    .expect("wasm");
    // Its pictures and sounds (interface 1.1).
    for folder in ["img", "sound"] {
        let Ok(list) = std::fs::read_dir(source.join(folder)) else {
            continue;
        };
        std::fs::create_dir(pkg.path().join(folder)).expect("dir");
        for e in list.flatten() {
            std::fs::copy(e.path(), pkg.path().join(folder).join(e.file_name())).expect("copy");
        }
    }
    let board = &b.running.board;
    let (store, config) = (&board.store, &board.config);
    thea_server::addons::install(store, config, pkg.path(), false)
        .await
        .expect("install");
    thea_server::addons::grant(store, config, name)
        .await
        .expect("grant");
    for (key, value) in settings {
        thea_server::addons::set_setting(store, config, name, key, value)
            .await
            .expect("setting");
    }
    store.set_addon_enabled(name, true).await.expect("on");
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while !board.addons.running().iter().any(|r| r.name == name) {
        assert!(std::time::Instant::now() < end, "{name} did not start");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

impl Term {
    /// Presses `key` on the main screen and reads to the window it opens:
    /// its channel, once the add-on drew in it.
    async fn open_addon(&mut self, key: &str) -> u32 {
        let control = self.button(key);
        let hash = self.hash.expect("screen");
        self.send(ToServer::Pressed { hash, control }).await;
        let mut channel = None;
        loop {
            match self.next().await {
                ToTerminal::OpenSlot {
                    channel: c,
                    kind,
                    title,
                    ..
                } => {
                    assert_eq!(kind, thea_proto::msg::SlotKind::AddOn);
                    assert!(["Hello", "Trivia"].contains(&title.as_str()), "{title}");
                    channel = Some(c);
                }
                ToTerminal::ShowScreen { .. } if channel.is_some_and(|c| self.slots.contains_key(&c)) => {
                    return channel.expect("channel");
                }
                ToTerminal::Dialog { kind, .. } => panic!("{kind:?}"),
                _ => {}
            }
        }
    }

    fn slot_texts(&self, channel: u32) -> Vec<String> {
        self.slots[&channel]
            .1
            .items
            .iter()
            .filter_map(|i| match i {
                RItem::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Presses the button with hot key `key` in a slot's window.
    async fn press_in(&mut self, channel: u32, key: &str) {
        let (hash, screen) = &self.slots[&channel];
        let control = screen
            .items
            .iter()
            .find_map(|i| match i {
                RItem::Button {
                    control,
                    key: Some(RKey::Key(k)),
                    ..
                } if k.eq_ignore_ascii_case(key) => Some(*control),
                _ => None,
            })
            .expect("button");
        let m = ToServer::Pressed { hash: *hash, control };
        self.conn.send(channel, &m, true).await.expect("send");
    }

    /// Reads until a slot's window shows something new.
    async fn slot_redrawn(&mut self, channel: u32) -> Vec<String> {
        loop {
            if let ToTerminal::ShowScreen { .. } = self.next().await
                && self.slots.contains_key(&channel)
            {
                return self.slot_texts(channel);
            }
        }
    }
}

/// An add-on box on a screen (D-119): it opens with the screen, takes
/// clicks, closes when the member leaves, comes out into a window that
/// stays, and goes back into its box when the member comes back.
#[tokio::test(flavor = "multi_thread")]
async fn an_addon_box_opens_with_its_screen() {
    let b = board().await;
    let welcome = r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        AddOn(rect: (100, 100, 640, 360), name: "hello"),
        Button(rect: (0, 600, 300, 60), style: Raised(caption: "&Go"), actions: [Goto("other")]),
    ])"#;
    let other = r#"Screen(format: 1, title: "Other", background: Solid("navy"), items: [
        Button(rect: (0, 600, 300, 60), style: Raised(caption: "&Back"), actions: [Back]),
    ])"#;
    put_screen(&b, "welcome", welcome).await;
    put_screen(&b, "other", other).await;
    install_hello(&b).await;
    let windows = || b.running.board.addons.running()[0].windows;

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(t.screen().await, "Welcome");
    assert!(
        t.shown()
            .items
            .iter()
            .any(|i| matches!(i, RItem::AddOn { name, .. } if name == "hello"))
    );
    // It opens in its box, and the add-on draws in it.
    let boxed = loop {
        if let ToTerminal::OpenSlot { channel, place, .. } = t.next().await {
            assert_eq!(place.as_deref(), Some("hello"));
            break channel;
        }
    };
    assert_eq!(t.slot_redrawn(boxed).await, ["Hello, Night Owl!"]);
    t.press_in(boxed, "A").await;
    assert_eq!(
        t.slot_redrawn(boxed).await,
        ["Clicked 1 times, last by Night Owl."]
    );

    // Leaving the screen closes it.
    assert_eq!(t.press("G").await, "Other");
    let said = t.sync().await;
    assert!(
        said.iter()
            .any(|m| matches!(m, ToTerminal::CloseSlot { channel } if *channel == boxed)),
        "{said:?}"
    );
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while windows() != 0 {
        assert!(std::time::Instant::now() < end, "the box stayed open");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Back again: a new box; taken out, it stays open on the next screen.
    assert_eq!(t.press("B").await, "Welcome");
    let again = loop {
        if let ToTerminal::OpenSlot { channel, place, .. } = t.next().await {
            assert_eq!(place.as_deref(), Some("hello"));
            break channel;
        }
    };
    t.slot_redrawn(again).await;
    t.conn
        .send(CONTROL, &ToServer::PopOut { channel: again }, false)
        .await
        .expect("pop out");
    let said = t.sync().await;
    assert!(
        said.iter()
            .any(|m| matches!(m, ToTerminal::PlaceSlot { channel, place: None } if *channel == again)),
        "{said:?}"
    );
    assert_eq!(t.press("G").await, "Other");
    let said = t.sync().await;
    assert!(
        !said.iter().any(|m| matches!(m, ToTerminal::CloseSlot { .. })),
        "a window taken out closed: {said:?}"
    );
    assert_eq!(windows(), 1);
    // Coming back to the screen puts it back in its box, still open.
    assert_eq!(t.press("B").await, "Welcome");
    let said = t.sync().await;
    assert!(
        said.iter().any(|m| matches!(
            m,
            ToTerminal::PlaceSlot { channel, place: Some(p) } if *channel == again && p == "hello"
        )),
        "{said:?}"
    );
    assert!(!said.iter().any(|m| matches!(m, ToTerminal::OpenSlot { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_visitors_share_an_addon_window() {
    let b = board().await;
    let store = &b.running.board.store;
    store
        .create_user("Bob", "a good password", false)
        .await
        .expect("bob");
    let welcome = r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        Button(rect: (0, 100, 300, 60), style: Raised(caption: "&Hello"), actions: [Plugin(name: "hello")]),
        Button(rect: (0, 200, 300, 60), style: Raised(caption: "&Nothing"), actions: [Plugin(name: "nothing")]),
        Text(rect: (0, 300, 900, 40), text: "clicks=[{hello.clicks}]", font: Font(face: "sans", size: (0, 20)), color: "white"),
    ])"#;
    put_screen(&b, "welcome", welcome).await;
    install_hello(&b).await;

    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.screen().await;
    owl.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(owl.screen().await, "Welcome");
    let (mut bob, _) = Term::dial(b.port, None, None).await;
    bob.screen().await;
    bob.sign_in("Bob", "a good password", false).await;
    assert_eq!(bob.screen().await, "Welcome");

    let at_owl = owl.open_addon("H").await;
    assert_eq!(owl.slot_texts(at_owl), ["Hello, Night Owl!"]);
    let at_bob = bob.open_addon("H").await;
    assert_eq!(bob.slot_texts(at_bob), ["Hello, Bob!"]);
    assert_eq!(b.running.board.addons.running()[0].windows, 2);

    // One click, seen in both windows.
    owl.press_in(at_owl, "A").await;
    assert_eq!(
        owl.slot_redrawn(at_owl).await,
        ["Clicked 1 times, last by Night Owl."]
    );
    assert_eq!(
        bob.slot_redrawn(at_bob).await,
        ["Clicked 1 times, last by Night Owl."]
    );
    bob.press_in(at_bob, "A").await;
    assert_eq!(bob.slot_redrawn(at_bob).await, ["Clicked 2 times, last by Bob."]);
    assert_eq!(owl.slot_redrawn(at_owl).await, ["Clicked 2 times, last by Bob."]);

    // Pressing it again only brings the window forward.
    let hash = owl.hash.expect("screen");
    let control = owl.button("H");
    owl.send(ToServer::Pressed { hash, control }).await;
    assert!(
        owl.sync()
            .await
            .iter()
            .any(|m| matches!(m, ToTerminal::FocusSlot { channel } if *channel == at_owl))
    );

    // Bob closes his: the add-on hears, and his window gets no more.
    bob.conn
        .send(CONTROL, &ToServer::CloseSlot { channel: at_bob }, false)
        .await
        .expect("close");
    bob.sync().await;
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while b.running.board.addons.running()[0].windows != 1 {
        assert!(std::time::Instant::now() < end, "the window stayed open");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    owl.press_in(at_owl, "A").await;
    assert_eq!(
        owl.slot_redrawn(at_owl).await,
        ["Clicked 3 times, last by Night Owl."]
    );
    assert!(
        !bob.sync()
            .await
            .iter()
            .any(|m| matches!(m, ToTerminal::ShowScreen { .. })),
        "a closed window was drawn in"
    );

    // An add-on that is not there says so, and opens nothing.
    let hash = owl.hash.expect("screen");
    let control = owl.button("N");
    owl.send(ToServer::Pressed { hash, control }).await;
    let got = owl.sync().await;
    assert!(
        !got.iter().any(|m| matches!(m, ToTerminal::OpenSlot { .. })),
        "{got:?}"
    );
    assert!(
        got.iter()
            .any(|m| matches!(m, ToTerminal::Dialog { kind: thea_proto::msg::DialogKind::Message(t), .. } if t.contains("not running"))),
        "{got:?}"
    );

    // Switched off: the open window closes and its member is told (A7);
    // its values show blank, not as {braces} (A8).
    b.running
        .board
        .store
        .set_addon_enabled("hello", false)
        .await
        .expect("off");
    let end = std::time::Instant::now() + Duration::from_secs(10);
    let mut closed = false;
    while !closed {
        assert!(std::time::Instant::now() < end, "the window stayed open");
        closed = owl
            .sync()
            .await
            .iter()
            .any(|m| matches!(m, ToTerminal::CloseSlot { channel } if *channel == at_owl));
    }
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.screen().await;
    ann.sign_in("Bob", "a good password", false).await;
    assert_eq!(ann.screen().await, "Welcome");
    assert!(
        ann.texts().contains(&"clicks=[]".to_string()),
        "{:?}",
        ann.texts()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn addon_values_generated_items_and_forms() {
    let b = board().await;
    let font = r#"font: Font(face: "sans", size: (0, 20)), color: "white""#;
    let welcome = format!(
        r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        Text(rect: (0, 0, 900, 40), text: "clicks={{hello.clicks}} greeting={{hello.greeting}}", {font}),
        If(when: "hello.shout(user.username) == \"NIGHT OWL!\"", then: [Text(rect: (0, 50, 900, 40), text: "shouted", {font})]),
        If(when: "hello.clicks > 0", then: [Text(rect: (0, 100, 900, 40), text: "clicked", {font})]),
        Generated(plugin: "hello", args: "now"),
        Text(rect: (0, 200, 900, 40), text: "error={{form.error}}", {font}),
        Field(id: "name", rect: (0, 300, 400, 52), kind: Text(max: 24), label: "Your name"),
        Button(rect: (0, 400, 300, 60), style: Raised(caption: "&Send"), actions: [Submit(to: "hello")]),
    ])"#
    );
    put_screen(&b, "welcome", &welcome).await;
    install_hello(&b).await;
    // The board's screen check knows hello's names.
    let known = thea_server::screen_check::Known::read(&b.running.board.store, &b.running.board.config).await;
    let folder = thea_screen::folder::Folder::new(&b._dir.path().join("screens"));
    let checked = thea_server::screen_check::check_all(&folder, known.as_ref());
    let welcome = checked.iter().find(|c| c.name == "welcome").expect("welcome");
    assert!(welcome.problems.is_empty(), "{:?}", welcome.problems);

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(t.screen().await, "Welcome");
    let texts = t.texts();
    assert!(
        texts.contains(&"clicks=0 greeting=Hello".to_string()),
        "{texts:?}"
    );
    assert!(texts.contains(&"shouted".to_string()), "{texts:?}");
    assert!(!texts.contains(&"clicked".to_string()), "{texts:?}");

    // The generated button hands its click to hello; the screen shows it.
    assert!(t.has_button("A"), "no generated button");
    t.press("A").await;
    // The screen written above may be reloaded late on a busy machine,
    // showing Welcome once more before the click's answer: wait for it.
    let end = std::time::Instant::now() + WAIT;
    while !t.texts().iter().any(|s| s.starts_with("clicks=1")) {
        assert!(std::time::Instant::now() < end, "{:?}", t.texts());
        t.screen().await;
    }
    let texts = t.texts();
    assert!(
        texts.contains(&"clicks=1 greeting=Hello".to_string()),
        "{texts:?}"
    );
    assert!(texts.contains(&"clicked".to_string()), "{texts:?}");

    // A form for hello: refused on the form, then answered.
    t.submit("S", vec![("Your name", text(""))]).await;
    assert_eq!(t.screen().await, "Welcome");
    let texts = t.texts();
    assert!(texts.iter().any(|s| s.contains("clicks=1")), "{texts:?}");
    assert!(texts.contains(&"error=Say who you are.".to_string()), "{texts:?}");
    let control = t.button("S");
    let hash = t.hash.expect("screen");
    let name = t.field("Your name");
    t.send(ToServer::Submit {
        hash,
        control,
        fields: vec![(name, text("Ann"))],
    })
    .await;
    let got = t.sync().await;
    assert!(
        got.iter().any(|m| matches!(m, ToTerminal::Dialog { kind: thea_proto::msg::DialogKind::Message(s), .. } if s == "Hello: Hello, Ann.")),
        "{got:?}"
    );

    // Hello heard the sign-in (M7 step 7.4); saying goodbye, it hears that
    // too. (A dropped line is held for a while in case they come back.)
    let board = b.running.board.clone();
    let seen = async || {
        let visitor = thea_addon::Visitor {
            session: 0,
            member: None,
        };
        board
            .addons
            .call(&board, "hello", move |i| {
                i.value(&visitor, "seen").expect("value")
            })
            .await
            .expect("running")
    };
    assert_eq!(
        seen().await,
        Some(thea_addon::Value::Text("Night Owl came in".into()))
    );
    t.send(ToServer::Bye {
        reason: "done".into(),
    })
    .await;
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while seen().await != Some(thea_addon::Value::Text("Night Owl left".into())) {
        assert!(std::time::Instant::now() < end, "never heard the sign-out");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Interface 1.1: an add-on's window shows its own picture, fetched by
/// hash like a screen's, and plays its own sound.
#[tokio::test(flavor = "multi_thread")]
async fn an_addon_window_shows_pictures_and_plays_sounds() {
    let b = board().await;
    let welcome = r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        Button(rect: (0, 100, 300, 60), style: Raised(caption: "&Hello"), actions: [Plugin(name: "hello", args: "picture")]),
    ])"#;
    put_screen(&b, "welcome", welcome).await;
    install_hello(&b).await;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../addons/hello");
    let wave = std::fs::read(source.join("img/wave.png")).expect("picture");
    let bell = std::fs::read(source.join("sound/bell.wav")).expect("sound");

    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.screen().await;
    owl.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(owl.screen().await, "Welcome");
    let at = owl.open_addon("H").await;
    let picture = owl.slots[&at]
        .1
        .items
        .iter()
        .find_map(|i| match i {
            RItem::Image { asset, .. } => Some(*asset),
            _ => None,
        })
        .expect("the picture is drawn");
    assert_eq!(picture, thea_screen::AssetHash::of(&wave));
    owl.send(ToServer::GetAsset { hash: picture }).await;
    let data = owl
        .until(|m| match m {
            ToTerminal::Asset { hash, data, .. } if *hash == picture => Some(data.clone()),
            _ => None,
        })
        .await;
    assert_eq!(data, wave);

    // Ring: its bell plays, and is fetched the same way.
    owl.press_in(at, "R").await;
    let sound = owl
        .until(|m| match m {
            ToTerminal::PlaySound { hash } => Some(*hash),
            _ => None,
        })
        .await;
    assert_eq!(sound, thea_screen::AssetHash::of(&bell));
    owl.send(ToServer::GetAsset { hash: sound }).await;
    let data = owl
        .until(|m| match m {
            ToTerminal::Asset { hash, data, .. } if *hash == sound => Some(data.clone()),
            _ => None,
        })
        .await;
    assert_eq!(data, bell);

    // A sound it does not have plays nothing.
    owl.press_in(at, "W").await;
    assert!(
        !owl.sync()
            .await
            .iter()
            .any(|m| matches!(m, ToTerminal::PlaySound { .. }))
    );
}

/// A click made on an add-on window's screen just before the next one
/// arrived still counts, and older ones are let go without ending the
/// visit (games redraw every second).
#[tokio::test(flavor = "multi_thread")]
async fn a_click_on_the_window_just_before_still_counts() {
    let b = board().await;
    let welcome = r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        Button(rect: (0, 100, 300, 60), style: Raised(caption: "&Hello"), actions: [Plugin(name: "hello")]),
    ])"#;
    put_screen(&b, "welcome", welcome).await;
    install_hello(&b).await;

    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.screen().await;
    owl.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(owl.screen().await, "Welcome");
    let at = owl.open_addon("H").await;
    let (first, screen) = owl.slots[&at].clone();
    let again = screen
        .items
        .iter()
        .find_map(|i| match i {
            RItem::Button {
                control,
                key: Some(RKey::Key(k)),
                ..
            } if k == "A" => Some(*control),
            _ => None,
        })
        .expect("Again");
    owl.press_in(at, "A").await;
    let shown = owl.slot_redrawn(at).await;
    assert!(shown.iter().any(|t| t.contains("Clicked 1 times")), "{shown:?}");

    // The same button on the first screen, now one back: it counts.
    let m = ToServer::Pressed {
        hash: first,
        control: again,
    };
    owl.conn.send(at, &m, true).await.expect("send");
    let shown = owl.slot_redrawn(at).await;
    assert!(shown.iter().any(|t| t.contains("Clicked 2 times")), "{shown:?}");

    // Presses on screens it no longer keeps are let go, however many.
    let gone: ScreenHash = thea_screen::AssetHash::of(b"a screen long gone");
    for _ in 0..30 {
        let m = ToServer::Pressed {
            hash: gone,
            control: again,
        };
        owl.conn.send(at, &m, true).await.expect("send");
    }
    owl.press_in(at, "A").await;
    let shown = owl.slot_redrawn(at).await;
    assert!(shown.iter().any(|t| t.contains("Clicked 3 times")), "{shown:?}");
}

/// Runs one of `probe`'s commands for the member on `session`; what it
/// said, or why not.
async fn probe(
    board: &std::sync::Arc<thea_server::board::Board>,
    session: u32,
    command: &str,
) -> Result<String, String> {
    let visitor = thea_addon::Visitor {
        session: u64::from(session),
        member: None,
    };
    let command = thea_addon::Value::Text(command.into());
    match board
        .addons
        .act(board, "probe", move |i| i.function(&visitor, "run", &[command]))
        .await
        .expect("running")
    {
        Ok(thea_addon::Value::Text(s)) => Ok(s),
        Ok(other) => panic!("{other:?}"),
        Err(thea_addon::Error::Said(s)) => Err(s),
        Err(e) => panic!("{e:?}"),
    }
}

/// A screen whose condition asks an add-on to send the member to that
/// same screen moves them a few times, then stops: the member is not
/// trapped and the board does not spin (M7 test session, A1).
#[tokio::test(flavor = "multi_thread")]
async fn an_addon_cannot_keep_moving_a_visitor() {
    let b = board().await;
    let font = r#"font: Font(face: "sans", size: (0, 20)), color: "white""#;
    let trap = format!(
        r#"Screen(format: 1, title: "Trap", background: Solid("navy"), items: [
        If(when: "probe.run(\"go trap\") != blank", then: [Text(rect: (0, 0, 900, 40), text: "here", {font})]),
        Button(rect: (0, 100, 300, 60), style: Raised(caption: "&Main"), actions: [Goto("main")]),
    ])"#
    );
    put_screen(&b, "trap", &trap).await;
    install_addon(&b, "probe", &[]).await;
    let board = b.running.board.clone();
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.screen().await;
    let connection = board
        .who(None)
        .into_iter()
        .find(|c| c.username == "Night Owl")
        .expect("on")
        .connection;
    assert_eq!(probe(&board, connection, "go trap").await, Ok("going".into()));
    let end = std::time::Instant::now() + WAIT;
    while t.screen().await != "Trap" {
        assert!(std::time::Instant::now() < end, "never reached Trap");
    }
    // It settles: soon a while passes with no screen. (One more may come
    // first: installing the add-on changed the accounts version, which the
    // board notices within a second and which draws the screen again once.)
    let end = std::time::Instant::now() + WAIT;
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let got = t.sync().await;
        if !got.iter().any(|m| matches!(m, ToTerminal::ShowScreen { .. })) {
            break;
        }
        assert!(std::time::Instant::now() < end, "still moving: {got:?}");
    }
    // And the member can leave.
    assert_ne!(t.press("M").await, "Trap");
}

/// Each capability reaches the board, logs what it changes, and stops
/// where it should (M7 step 7.5).
#[tokio::test(flavor = "multi_thread")]
async fn addons_reach_the_board_through_their_capabilities() {
    let b = board().await;
    install_addon(&b, "probe", &[]).await;
    let board = b.running.board.clone();
    let store = &board.store;
    let sam = store
        .create_user("Sam", "a good password", false)
        .await
        .expect("sam");
    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    t.screen().await;
    let connection = board
        .who(None)
        .into_iter()
        .find(|c| c.username == "Night Owl")
        .expect("on")
        .connection;
    let owl = store
        .user_by_username("Night Owl")
        .await
        .expect("read")
        .expect("owl")
        .id;
    let run = async |command: &str| probe(&board, connection, command).await;

    // users.read
    assert_eq!(run("who Sam").await, Ok(format!("Sam #{} admin=false", sam.id)));
    assert_eq!(
        run(&format!("who #{owl}")).await,
        Ok(format!("Night Owl #{owl} admin=true"))
    );
    assert_eq!(run("who Nobody").await, Err("no member Nobody".into()));

    // users.flags
    assert_eq!(run("flag Sam winner on").await, Ok("done".into()));
    assert_eq!(run("has Sam winner").await, Ok("true".into()));
    assert_eq!(run("flag Sam winner off").await, Ok("done".into()));
    assert_eq!(run("has Sam winner").await, Ok("false".into()));
    assert!(run("flag Sam no+good on").await.is_err());
    // Only the flags its manifest lists, and never admin.
    assert!(run("flag Sam admin on").await.is_err());
    assert!(run(&format!("flag Sam {} on", "trusted_uploader")).await.is_err());
    assert_eq!(run("has Sam admin").await, Ok("false".into()));

    // users.credits: never below nothing, never too much at once.
    assert_eq!(run("give Sam 5 a prize").await, Ok("5".into()));
    assert_eq!(run("balance Sam").await, Ok("5".into()));
    assert_eq!(run("give Sam -20 a forfeit").await, Ok("0".into()));
    assert!(run("give Sam 9223372036854775807 everything").await.is_err());
    assert_eq!(run("balance Sam").await, Ok("0".into()));

    // mail.send
    assert_eq!(run("mail Sam You won | Well played.").await, Ok("sent".into()));

    // notify: the member, a member, everyone.
    assert_eq!(run("tell me just you").await, Ok("told".into()));
    assert_eq!(t.notice(NoticeKind::Board).await, "Probe: just you");
    assert_eq!(run(&format!("tell #{owl} you by name")).await, Ok("told".into()));
    assert_eq!(t.notice(NoticeKind::Board).await, "Probe: you by name");
    assert_eq!(run("tell all everybody").await, Ok("told".into()));
    assert_eq!(t.notice(NoticeKind::Board).await, "Probe: everybody");

    // screens.navigate: not to the screens of signing in or running out
    // of time, nor to one that is not there; elsewhere, yes.
    for refused in ["login", "out_of_time", "no_such_screen", "parts/footer"] {
        assert_eq!(run(&format!("go {refused}")).await, Ok("going".into()));
    }
    assert_eq!(run("go files").await, Ok("going".into()));
    assert_eq!(t.screen().await, "File libraries");

    // log
    assert_eq!(run("note all quiet").await, Ok("noted".into()));

    // What changed something is in the activity log, under the add-on.
    let log: Vec<String> = store
        .activity(&thea_store::activity::Filter::default())
        .await
        .expect("log")
        .into_iter()
        .map(|e| e.text)
        .collect();
    for line in [
        "Probe gave the flag winner",
        "Probe took the flag winner",
        "+5 credits from Probe: a prize",
        "Probe mailed Sam: You won",
        "Probe: all quiet",
    ] {
        assert!(log.iter().any(|l| l == line), "no {line:?} in {log:?}");
    }
}

/// The right answer to a trivia question, read from the add-on's own list
/// (the first answer of each is the right one).
fn trivia_answer(question: &str) -> String {
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../addons/trivia/src/questions.rs"),
    )
    .expect("questions");
    let at = source.find(&format!("{question:?}")).expect("the question") + question.len() + 2;
    let rest = &source[at..];
    let open = rest.find('[').expect("answers") + 1;
    let first = rest[open..].find('"').expect("quote") + open + 1;
    let end = rest[first..].find('"').expect("quote") + first;
    rest[first..end].to_string()
}

impl Term {
    /// The hot key of the button in a slot whose caption holds `words`.
    fn key_in(&self, channel: u32, words: &str) -> String {
        self.slots[&channel]
            .1
            .items
            .iter()
            .find_map(|i| match i {
                RItem::Button {
                    look,
                    key: Some(RKey::Key(k)),
                    ..
                } if format!("{look:?}").contains(&format!("  {words}")) => Some(k.clone()),
                _ => None,
            })
            .expect("a button with those words")
    }

    /// Reads until the slot shows a text starting with `start`; its texts.
    async fn slot_until(&mut self, channel: u32, start: &str) -> Vec<String> {
        let end = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            let texts = self.slot_texts(channel);
            if texts.iter().any(|t| t.starts_with(start)) {
                return texts;
            }
            assert!(std::time::Instant::now() < end, "no {start:?} in {texts:?}");
            self.slot_redrawn(channel).await;
        }
    }
}

/// The sample game (M7 step 7.6): two players, one question, the quicker
/// right answer wins the prize, and the board hears who won.
#[tokio::test(flavor = "multi_thread")]
async fn two_members_play_a_game_of_trivia() {
    let b = board().await;
    let board = b.running.board.clone();
    let store = &board.store;
    let bob = store
        .create_user("Bob", "a good password", false)
        .await
        .expect("bob");
    let welcome = r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        Button(rect: (0, 100, 300, 60), style: Raised(caption: "&Trivia"), actions: [Plugin(name: "trivia")]),
    ])"#;
    put_screen(&b, "welcome", welcome).await;
    install_addon(
        &b,
        "trivia",
        &[("questions", "1"), ("seconds", "60"), ("prize", "7")],
    )
    .await;

    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.screen().await;
    owl.sign_in("Night Owl", "correct horse battery", false).await;
    owl.screen().await;
    let (mut bo, _) = Term::dial(b.port, None, None).await;
    bo.screen().await;
    bo.sign_in("Bob", "a good password", false).await;
    bo.screen().await;

    let at_owl = owl.open_addon("T").await;
    assert!(owl.slot_texts(at_owl).contains(&"Playing: Night Owl".to_string()));
    let at_bob = bo.open_addon("T").await;
    let both = bo.slot_texts(at_bob);
    assert!(
        both.iter()
            .any(|t| t.starts_with("Playing: ") && t.contains("Bob") && t.contains("Night Owl")),
        "{both:?}"
    );

    // Owl's window was drawn again when Bob came: press on that one.
    owl.slot_until(at_owl, "Playing: Night Owl, Bob").await;
    owl.press_in(at_owl, "S").await;
    let texts = owl.slot_until(at_owl, "Question 1 of 1").await;
    let question = texts[2].clone();
    let right = trivia_answer(&question);
    bo.slot_until(at_bob, "Question 1 of 1").await;
    let right_key = owl.key_in(at_owl, &right);
    owl.press_in(at_owl, &right_key).await;
    owl.slot_until(at_owl, "You answered").await;
    // Bob's letters are shuffled the same way: any other is wrong.
    let wrong = ["A", "B", "C", "D"]
        .into_iter()
        .find(|k| *k != right_key)
        .expect("wrong");
    bo.press_in(at_bob, wrong).await;

    // Both answered: the answer, then (five seconds on) the result.
    let shown = owl.slot_until(at_owl, "The answer: ").await;
    assert!(
        shown.iter().any(|t| t.starts_with("Right: Night Owl (+")),
        "{shown:?}"
    );
    let over = owl.slot_until(at_owl, "Game over").await;
    assert!(over.iter().any(|t| t.starts_with("1. Night Owl: ")), "{over:?}");
    assert!(over.contains(&"2. Bob: 0 points".to_string()), "{over:?}");
    assert!(over.contains(&"7 credits to Night Owl.".to_string()), "{over:?}");
    let won = bo.notice(NoticeKind::Board).await;
    assert!(
        won.starts_with("Trivia: Night Owl won a game of trivia with "),
        "{won}"
    );

    let owl_id = store
        .user_by_username("Night Owl")
        .await
        .expect("read")
        .expect("owl")
        .id;
    assert_eq!(store.balance(owl_id).await.expect("balance"), 7);
    assert_eq!(store.balance(bob.id).await.expect("balance"), 0);
    let value = async |member: i64, name: &'static str| {
        let visitor = thea_addon::Visitor {
            session: 0,
            member: Some(thea_addon::Member {
                id: member,
                username: String::new(),
                admin: false,
            }),
        };
        board
            .addons
            .call(&board, "trivia", move |i| i.value(&visitor, name).expect("value"))
            .await
            .expect("running")
    };
    assert_eq!(value(owl_id, "wins").await, Some(thea_addon::Value::Number(1)));
    assert_eq!(value(bob.id, "wins").await, Some(thea_addon::Value::Number(0)));
    assert_eq!(value(bob.id, "playing").await, Some(thea_addon::Value::Number(2)));
}

/// The sample form handler (M7 step 7.6): a member votes with the form
/// the poll makes, then sees the results; the poll's values follow.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_votes_in_the_poll() {
    let b = board().await;
    let font = r#"font: Font(face: "sans", size: (0, 20)), color: "white""#;
    let welcome = format!(
        r#"Screen(format: 1, title: "Welcome", background: Solid("navy"), items: [
        Text(rect: (0, 0, 900, 40), text: "{{poll.question}}|{{poll.votes}}|{{poll.leading}}", {font}),
        If(when: "poll.voted", then: [Text(rect: (0, 50, 900, 40), text: "voted", {font})]),
        Text(rect: (0, 100, 900, 40), text: "error={{form.error}}", {font}),
        Generated(plugin: "poll", args: "0 300 900"),
    ])"#
    );
    put_screen(&b, "welcome", &welcome).await;
    install_addon(
        &b,
        "poll",
        &[
            ("question", "Tea or coffee?"),
            ("answers", "Tea | Coffee | Neither"),
        ],
    )
    .await;

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screen().await;
    t.sign_in("Night Owl", "correct horse battery", false).await;
    assert_eq!(t.screen().await, "Welcome");
    let texts = t.texts();
    assert!(texts.contains(&"Tea or coffee?|0|".to_string()), "{texts:?}");
    assert!(!texts.contains(&"voted".to_string()), "{texts:?}");

    // Nothing picked: refused on the form.
    t.submit("V", vec![("Your answer", text(""))]).await;
    t.screen().await;
    assert!(
        t.texts().contains(&"error=Pick an answer first.".to_string()),
        "{:?}",
        t.texts()
    );

    t.submit("V", vec![("Your answer", text("Coffee"))]).await;
    let got = t.sync().await;
    assert!(
        got.iter().any(|m| matches!(m, ToTerminal::Dialog { kind: thea_proto::msg::DialogKind::Message(s), .. } if s.ends_with(": Thank you for voting."))),
        "{got:?}"
    );
    let texts = t.texts();
    assert!(
        texts.contains(&"Tea or coffee?|1|Coffee".to_string()),
        "{texts:?}"
    );
    assert!(texts.contains(&"voted".to_string()), "{texts:?}");
    assert!(texts.contains(&"1 (100%)".to_string()), "{texts:?}");
    assert!(
        texts.contains(&"1 vote. Thank you for voting.".to_string()),
        "{texts:?}"
    );
    assert!(!t.has_button("V"), "no form once voted");
}

/// A newer version installed while the board runs (M9 step 9.2): admins
/// on are told once, an admin signing in later is told, members aren't,
/// and `thea-conf` finds it in the board's settings.
#[tokio::test]
async fn admins_hear_of_an_update_waiting() {
    let b = board().await;
    member(&b, "Ann").await;
    let notice = "TheaBBS 9.9.9 is installed: close the board and open it again to use it.";
    let (mut owl, _) = Term::dial(b.port, None, None).await;
    owl.screen().await;
    owl.sign_in("Night Owl", "correct horse battery", false).await;
    owl.screen().await;
    let (mut ann, _) = Term::dial(b.port, None, None).await;
    ann.screen().await;
    ann.sign_in("Ann", "correct horse battery", false).await;
    ann.screen().await;

    let board = &b.running.board;
    board.note_update("9.9.9".into()).await;
    board.note_update("9.9.9".into()).await;
    let told = owl
        .until(|m| match m {
            ToTerminal::Notify(n) => Some(n.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(told, notice);
    assert_eq!(
        board
            .store
            .setting(thea_server::update::WAITING)
            .await
            .expect("db")
            .as_deref(),
        Some("\"9.9.9\"")
    );
    // The board looks at the activity log once a second.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let later = owl.sync().await;
    assert!(
        !later
            .iter()
            .any(|m| matches!(m, ToTerminal::Notify(n) if n.text == notice)),
        "told twice: {later:?}"
    );
    let heard = ann.sync().await;
    assert!(
        !heard
            .iter()
            .any(|m| matches!(m, ToTerminal::Notify(n) if n.text == notice)),
        "a member was told: {heard:?}"
    );

    // An admin signing in now is told as they arrive.
    let (mut again, _) = Term::dial(b.port, None, None).await;
    again.screen().await;
    again.sign_in("Night Owl", "correct horse battery", false).await;
    let told = again
        .until(|m| match m {
            ToTerminal::Notify(n) => Some(n.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(told, notice);
}

/// #27: switching the board to local connections ends those from outside,
/// and catches one that comes online just after.
#[tokio::test]
async fn local_only_ends_connections_from_outside() {
    use thea_server::board::Live;
    let b = board().await;
    let board = &b.running.board;
    let outside = board.online("Far Away", 1, false, "203.0.113.7");
    let home = board.online("Next Room", 1, false, "192.168.1.20");
    board
        .store
        .set_setting(thea_server::access::LOCAL_ONLY, "true")
        .await
        .expect("setting");
    board.refresh_access().await;
    let kicked = |l: &[Live]| l.iter().any(|l| matches!(l, Live::Kicked { .. }));
    assert!(kicked(&outside.mailbox.take()));
    assert!(!kicked(&home.mailbox.take()));
    let late = board.online("Late Comer", 1, false, "198.51.100.9");
    assert!(kicked(&late.mailbox.take()));
    // Already local-only: reading the setting again ends nobody new.
    let local = board.online("Upstairs", 1, false, "127.0.0.1");
    board.refresh_access().await;
    assert!(!kicked(&local.mailbox.take()));
}

/// #22: a `Persistent` screen sent on one visit is shown from the
/// terminal's cache on the next; a terminal that lost it asks again.
#[tokio::test]
async fn persistent_screens_come_from_the_cache_on_a_later_visit() {
    let b = board().await;
    member(&b, "Pat").await;
    let main = b._dir.path().join("screens/main.screen/screen.ron");
    let text = std::fs::read_to_string(&main).expect("read");
    let text = text.replacen("    format: 1,\n", "    format: 1,\n    cache: Persistent,\n", 1);
    std::fs::write(&main, text).expect("write");

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.sign_in_to_main("Pat", "correct horse battery").await;
    let main_hash = t.hash.expect("main");
    let kept = t.screens.clone();
    drop(t);

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.screens = kept; // as the terminal's disk cache would have it
    t.screen().await;
    t.sign_in("Pat", "correct horse battery", false).await;
    let ToTerminal::SignedIn { .. } = t.next_main().await else {
        panic!("expected SignedIn")
    };
    assert_eq!(t.screen().await, "Welcome");
    let control = t.button("F2");
    let hash = t.hash.expect("welcome");
    t.send(ToServer::Pressed { hash, control }).await;
    let got = t
        .until(|m| match m {
            ToTerminal::ShowCached { hash } => Some((*hash, true)),
            ToTerminal::ShowScreen { hash, .. } => Some((*hash, false)),
            _ => None,
        })
        .await;
    assert_eq!(got, (main_hash, true), "from the cache, not sent again");

    // Lost from the cache since: the board sends it whole.
    t.send(ToServer::GetScreen { hash: main_hash }).await;
    let again = t
        .until(|m| match m {
            ToTerminal::ShowScreen { hash, .. } => Some(*hash),
            _ => None,
        })
        .await;
    assert_eq!(again, main_hash);
}

#[tokio::test]
async fn play_sound_names_the_sound_and_the_steps_after_it_run() {
    use thea_proto::msg::DialogKind;
    use thea_screen::resolve::AssetHash;
    let b = board().await;
    member(&b, "Pat").await;
    let dir = b._dir.path().join("screens/main.screen");
    std::fs::create_dir_all(dir.join("snd")).expect("snd");
    let ding = b"OggS a short ding".to_vec();
    std::fs::write(dir.join("snd/ding.ogg"), &ding).expect("ding");
    let main = dir.join("screen.ron");
    let text = std::fs::read_to_string(&main).expect("read");
    let button = r#"    items: [
        Button(rect: (0, 0, 10, 10), style: Hotspot, key: Some(Key("F9")),
               actions: [PlaySound("snd/ding.ogg"), Message("After the ding.")]),
"#;
    let text = text.replacen("    items: [\n", button, 1);
    std::fs::write(&main, text).expect("write");

    let (mut t, _) = Term::dial(b.port, None, None).await;
    t.sign_in_to_main("Pat", "correct horse battery").await;
    let hash = t.hash.expect("main");
    let control = t.button("F9");
    t.send(ToServer::Pressed { hash, control }).await;
    let sound = t
        .until(|m| match m {
            ToTerminal::PlaySound { hash } => Some(*hash),
            _ => None,
        })
        .await;
    assert_eq!(sound, AssetHash::of(&ding));
    t.until(|m| match m {
        ToTerminal::Dialog {
            kind: DialogKind::Message(text),
            ..
        } if text == "After the ding." => Some(()),
        _ => None,
    })
    .await;
    // Not at hand: the terminal asks for it like a picture.
    t.send(ToServer::GetAsset { hash: sound }).await;
    let data = t
        .until(|m| match m {
            ToTerminal::Asset { hash, data, .. } if *hash == sound => Some(data.clone()),
            _ => None,
        })
        .await;
    assert_eq!(data, ding);
}
