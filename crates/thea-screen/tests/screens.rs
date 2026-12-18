#![allow(clippy::unwrap_used)]
//! Loading, checking, packing and resolving screens.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use thea_expr::{Env, Value};
use thea_screen::check::{Board, Named, check, check_key};
use thea_screen::package::{LoadError, Package};
use thea_screen::placeholder::Values;
use thea_screen::resolve::{Control, Facts, Library, NoLibrary, RButtonLook, RItem, RKey, resolve};
use thea_screen::types::Screen;

const SPEC: &str = include_str!("../../../docs/screen-format.md");

/// Appendix A of the spec, as text.
fn appendix_a() -> &'static str {
    let start = SPEC.find("// screens/welcome.screen").unwrap();
    let body = &SPEC[start..];
    &body[..body.find("```").unwrap()]
}

/// A board with some screens and shared assets.
#[derive(Default)]
struct TestBoard {
    screens: BTreeMap<String, Screen>,
    shared: BTreeSet<String>,
}

impl TestBoard {
    fn with(names: &[&str]) -> TestBoard {
        let blank = Package::from_source(Path::new("blank"), BLANK).unwrap().screen;
        TestBoard {
            screens: names.iter().map(|n| (n.to_string(), blank.clone())).collect(),
            shared: BTreeSet::new(),
        }
    }
}

impl Board for TestBoard {
    fn screen_exists(&self, name: &str) -> bool {
        self.screens.contains_key(name)
    }
    fn load_screen(&self, name: &str) -> Option<Screen> {
        self.screens.get(name).cloned()
    }
    fn shared_asset_exists(&self, path: &str) -> bool {
        self.shared.contains(path)
    }
}

const BLANK: &str = r##"Screen(format: 1, background: Solid("black"))"##;

fn pkg(source: &str, assets: &[&str]) -> Package {
    let mut p = Package::from_source(Path::new("test.screen"), source).unwrap_or_else(|e| panic!("{e}"));
    for a in assets {
        // A sound must look like one (#121); pictures are not opened.
        let data = if a.starts_with("snd/") {
            [b"OggS", a.as_bytes()].concat()
        } else {
            a.as_bytes().to_vec()
        };
        p.assets.insert(a.to_string(), data);
    }
    p
}

/// The problems, each with its place in the file (exact, for tests).
fn messages(source: &str, assets: &[&str], board: &TestBoard) -> Vec<String> {
    check("test", &pkg(source, assets), board)
        .into_iter()
        .map(|p| format!("{}: {}", p.at, p.message))
        .collect()
}

#[test]
fn problems_name_the_item_in_words() {
    let board = TestBoard::with(&["main"]);
    let src = r##"Screen(format: 1, background: Solid("#000000"), items: [
        If(when: "user.approved", then: [
            Button(rect: (0,0,9,9), style: Raised(caption: "Go Away"), actions: [Back, Goto("nowhere")]),
        ]),
    ], timers: [Timer(after: 3, actions: [Goto("elsewhere")])])"##;
    let said: Vec<String> = check("test", &pkg(src, &[]), &board)
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    assert_eq!(
        said,
        [
            "timer 1, step 1 of what it does: screen \"elsewhere\" does not exist",
            "the button \"Go Away\", step 2 of what it does: screen \"nowhere\" does not exist",
        ]
    );
}

/// A board that knows its templates, rooms and so on, and has the add-on
/// `weather`, which gives `weather.today`.
struct KnowingBoard(TestBoard, thea_expr::Declared);

fn knowing() -> KnowingBoard {
    let mut d = thea_expr::Declared::default();
    d.names.insert("weather.today".into(), thea_expr::Type::Text);
    d.functions.insert(
        "weather.rain".into(),
        (vec![thea_expr::Type::Text], thea_expr::Type::Bool),
    );
    KnowingBoard(TestBoard::default(), d)
}

impl Board for KnowingBoard {
    fn screen_exists(&self, name: &str) -> bool {
        self.0.screen_exists(name)
    }
    fn load_screen(&self, name: &str) -> Option<Screen> {
        self.0.load_screen(name)
    }
    fn shared_asset_exists(&self, path: &str) -> bool {
        self.0.shared_asset_exists(path)
    }
    fn known(&self, kind: Named, name: &str) -> Option<bool> {
        Some(match kind {
            Named::Template => name == "vip",
            Named::Room => name == "lobby",
            Named::Document => name == "rules",
            Named::Library => name == "uploads",
            Named::Forum => name == "main",
            Named::Field => name == "town",
            Named::AddOn => name == "weather",
            Named::Flag => name == "beta" || name == "vip_only",
            Named::ScreenFlag => name == "beta",
            Named::ScreenTemplate => false,
        })
    }
    fn schema(&self) -> &dyn thea_expr::Schema {
        &self.1
    }
}

#[test]
fn names_the_board_does_not_have_are_reported() {
    let source = r##"Screen(format: 1, background: Solid("black"), items: [
        Text(rect: (0, 0, 10, 10), text: "{bbs.name} {user.field.town} {weather.today} {form.anything}", font: Font(face: "sans", size: (0, 20)), color: "white"),
        Text(rect: (0, 0, 10, 10), text: "{user.shoe_size} {user.field.pet} {user.allow.minutes.day} {weather.tomorrow} {chess.move}", font: Font(face: "sans", size: (0, 20)), color: "white"),
        Button(rect: (0, 0, 1, 1), style: Hotspot, actions: [
            ApplyTemplate(id: "vip", mode: Absolute), Chat("lobby"), Document(name: "rules", title: "Rules"),
            Upload("uploads"), OpenLibraries(conference: "main", title: "Main"),
            ApplyTemplate(id: "gold", mode: Absolute), Chat("attic"), Document(name: "nowhere", title: "Gone"),
            Upload("vault"), OpenForums(conference: "staff", title: "Staff"),
            SetFlag("beta"), SetFlag("vip_only"), ToggleFlag("nosuchflag"),
        ]),
        If(when: "weather.rain(user.field.town) and weather.today == \"sun\"", then: []),
        If(when: "weather.snow", then: []),
        Generated(plugin: "chess", args: ""),
    ])"##;
    let plain = messages(source, &[], &TestBoard::default());
    // Alone, a folder cannot know add-ons: their names in conditions are unknown.
    assert_eq!(plain.len(), 3, "{plain:#?}");
    assert!(plain[2].contains("user.shoe_size"), "{plain:#?}");
    let problems: Vec<String> = check("test", &pkg(source, &[]), &knowing())
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    for bad in [
        "\"gold\"",
        "\"attic\"",
        "\"nowhere\"",
        "\"vault\"",
        "\"staff\"",
        "\"pet\"",
        "user.shoe_size",
        "{weather.tomorrow}: the add-on weather has no value",
        "{chess.move}: no add-on called chess",
        "weather.snow",
        "add-on \"chess\" does not exist",
    ] {
        assert!(problems.iter().any(|p| p.contains(bad)), "{bad}: {problems:#?}");
    }
    // A flag screens may not change, or one that doesn't exist; a template
    // screens may not apply. A flag they may change is fine.
    for bad in [
        "screens may not change the flag \"vip_only\"",
        "flag \"nosuchflag\" does not exist",
        "screens may not apply the template \"vip\"",
    ] {
        assert!(problems.iter().any(|p| p.contains(bad)), "{bad}: {problems:#?}");
    }
    assert!(!problems.iter().any(|p| p.contains("\"beta\"")), "{problems:#?}");
    assert_eq!(problems.len(), 14, "{problems:#?}");
}

#[test]
fn appendix_a_loads_and_checks_clean() {
    let board = TestBoard::with(&["main", "new_member", "admin/console"]);
    let problems = messages(appendix_a(), &["img/castle.jpg"], &board);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn appendix_a_without_its_picture_is_reported() {
    let board = TestBoard::with(&["main", "new_member", "admin/console"]);
    let problems = messages(appendix_a(), &[], &board);
    assert_eq!(
        problems,
        ["background: \"img/castle.jpg\" isn't one of the screen's files"]
    );
}

const KITCHEN_SINK: &str = r##"
Screen(
    format: 1,
    title: "Kitchen sink",
    canvas: (1920, 1080),
    background: Image(src: "img/castle.jpg", fit: Cover),
    margin: Some(Solid("#101010")),
    cache: Persistent,
    transition: Venetian(Horizontal),
    transition_ms: Some(400),
    menus: [
        Menu(title: "&Go", items: [
            Item(text: "&Main menu", tip: "Back to the main menu", actions: [Goto("main")]),
            Separator,
            Submenu(title: "&Games", items: [ Item(text: "Chess", actions: [Plugin(name: "chess")]) ]),
            If(when: "admin", then: [ Item(text: "Console", actions: [Goto("main")]) ]),
        ]),
        If(when: "admin", then: [ Menu(title: "&Sysop", items: []) ]),
    ],
    timers: [ Timer(after: 5, actions: [Goto("main")]) ],
    items: [
        Rect(rect: (20, 20, 200, 80), pen: Some(Pen(color: "white", width: 2)), fill: Solid("navy"), note: "frame"),
        RoundRect(rect: (0, 0, 10, 10), radius: (12, 12), fill: Hatch(Cross, "red", None)),
        Ellipse(rect: (0, 0, 10, 10), fill: Pattern("bricks", "red", "black")),
        Arc(rect: (0, 0, 100, 100), start: (100, 50), end: (50, 0), pen: Pen(color: "lime")),
        Pie(rect: (0, 0, 100, 100), start: (100, 50), end: (50, 0), fill: Solid("olive")),
        Chord(rect: (0, 0, 100, 100), start: (100, 50), end: (50, 0), fill: Solid("teal")),
        Polygon(points: [(0,0),(10,0),(5,5)], winding: true,
                fill: Gradient(Linear(from: (0, 0), to: (0, 100), stops: [(0.0, "navy"), (1.0, "#000000c0")]))),
        Bezier(points: [(0,0),(10,0),(10,10),(20,10)], pen: Pen(color: "fuchsia")),
        Dots(points: [(1,1),(2,2)], color: "aqua"),
        Line(points: [(0,0),(10,10)], pen: Pen(color: "red", style: Dash)),
        Text(id: "hello", rect: (240, 80, 1440, 120), text: "Welcome to {bbs.name}!",
             font: Font(face: "sans", size: (0, 64), style: [Bold]),
             color: "yellow", align: Center, wrap: true, shadow: Some(Shadow(depth: 2, color: "black")),
             relief: Raised, angle: 0, lang: { "de": "Willkommen bei {bbs.name}!" }),
        Image(rect: (0, 0, 1920, 1080), src: "img/castle.jpg", fit: Stretch, radius: 16, opacity: Some(0.8)),
        Card(rect: (0,0,10,10), card: "QH"),
        Card(rect: (0,0,10,10), card: "10S"),
        Button(id: "files", rect: (40, 960, 240, 80), style: Raised(caption: "&Files"),
               tip: "Browse the file libraries", actions: [ OpenLibraries(conference: "main", title: "Main") ]),
        Button(rect: (0,0,1,1), style: ImageButton(normal: "img/castle.jpg", hover: "shared:img/glow.png"), key: AnyKey, actions: [
            If(when: "vip", then: [ ApplyTemplate(id: "vip", mode: Minimum) ], else: [ Message("Sorry") ]),
            Confirm(text: "Sure?", yes: [Logoff]),
            Purchase(item: "VIP month", price: 50, then: [ApplyTemplate(id: "vip", mode: Absolute)]),
            Chat("lobby"), Upload("uploads"), Callback("move"), SetText(id: "hello", text: "Bye"),
            Select(id: "files", on: true), PlaySound("snd/ding.ogg"), Submit(to: "profile"),
        ]),
        Field(id: "realname", rect: (0,0,1,1), kind: Text(max: 60), label: "Real name", required: true,
              pattern: "[A-Za-z ]+", hint: "Letters and spaces"),
        Field(id: "color", rect: (0,0,1,1), kind: Choice(["Red", "Green"])),
        If(when: "session.new_member", then: [ Include("parts/common"), Button(id: "x", rect: (0,0,1,1), style: Hotspot, actions: []) ],
           else: [ Button(id: "x", rect: (0,0,1,1), style: Hotspot, actions: []) ]),
        Generated(plugin: "stats", args: "top10"),
        Sound(src: "snd/ding.ogg", repeat: false),
    ],
)
"##;

#[test]
fn kitchen_sink_checks_clean() {
    let mut board = TestBoard::with(&["main", "parts/common"]);
    board.shared.insert("img/glow.png".into());
    let problems = messages(KITCHEN_SINK, &["img/castle.jpg", "snd/ding.ogg"], &board);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn syntax_errors_have_line_and_column() {
    let src = "Screen(\n  format: 1,\n  background: Solid(\"black\"),\n  items: [ Rect(rect: (0, 0, 1, 1), color: \"red\") ],\n)";
    let err = Package::from_source(Path::new("bad.screen"), src).unwrap_err();
    match err {
        LoadError::Syntax { line, message, .. } => {
            assert_eq!(line, 4, "{message}");
            assert!(message.contains("color"), "{message}");
        }
        other => panic!("expected a syntax error, got {other}"),
    }
}

#[test]
fn unknown_format_is_rejected() {
    let err =
        Package::from_source(Path::new("x"), r#"Screen(format: 2, background: Solid("black"))"#).unwrap_err();
    assert!(err.to_string().contains("format 2 is not supported"), "{err}");
}

#[test]
fn background_opacity_and_color_are_checked() {
    let board = TestBoard::with(&[]);
    let src = r##"Screen(format: 1, background: Image(src: "img/a.png", opacity: Some(1.5), color: Some("bluish")))"##;
    assert_eq!(
        messages(src, &["img/a.png"], &board),
        [
            "background: opacity must be between 0 and 1",
            "background: \"bluish\" is not a color: use \"#rrggbb\", \"#rrggbbaa\" or a color name such as \"gold\""
        ]
    );
    let ok = r##"Screen(format: 1, background: Image(src: "img/a.png", fit: Tile, opacity: Some(0.3), color: Some("navy")))"##;
    assert!(messages(ok, &["img/a.png"], &board).is_empty());
}

#[test]
fn hotspot_effect_colors_are_checked() {
    let board = TestBoard::with(&[]);
    let src = r##"Screen(format: 1, background: Solid("black"), items: [
        Button(rect: (0,0,9,9), style: Hotspot, on_hover: Some(Glow), on_press: Some(Tint("pinkish")), actions: []),
        Button(rect: (0,0,9,9), style: Hotspot, on_hover: Some(Outline("#ffd700")), actions: []),
    ])"##;
    let got = messages(src, &[], &board);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].starts_with("items[0].on_press: \"pinkish\" is not a color"),
        "{got:?}"
    );
}

#[test]
fn broken_screens_give_the_right_problems() {
    let board = TestBoard::with(&["main"]);
    let src = r##"Screen(format: 1, background: Solid("purpleish"), items: [
        Button(rect: (0,0,1,1), style: Raised(caption: "&Go"), key: Some(Key("Esc")), actions: [Goto("nowhere"), Goto("Bad Name")]),
        Button(id: "a", rect: (0,0,-5,1), style: Flat(caption: "x"), actions: [SetText(id: "ghost", text: "")]),
        Text(id: "a", rect: (0,0,1,1), text: "dup", font: Font(face: "sans", size: (0, 0)), color: "white"),
        Field(id: "pw", rect: (0,0,1,1), kind: Password, pattern: "("),
        Image(rect: (0,0,1,1), src: "pictures/x.png"),
        Card(rect: (0,0,1,1), card: "11H"),
        If(when: " ", then: []),
        Polygon(points: [(0,0),(1,1)]),
        Button(rect: (0,0,1,1), style: Hotspot, actions: [Submit(to: "Not-An-Addon"), SetFlag("bad flag")]),
        If(when: "user.username > 5", then: []),
        Text(rect: (0,0,1,1), text: "{bbs.users:count(membr} {bbs.users:thousnds} {bbs.users:count(member)}", font: Font(face: "sans", size: (0, 9)), color: "white"),
        Image(rect: (0,0,1,1), src: "generated:totp_qr"),
        Button(rect: (300, 1100, 260, 56), style: Flat(caption: "Lost"), actions: [Back]),
        Button(rect: (1900, 1060, 260, 56), style: Flat(caption: "Half in"), actions: [Back]),
        AddOn(rect: (0, 0, 640, 480), name: "Not An Addon"),
    ])"##;
    let got = messages(src, &[], &board);
    let expect = [
        "background: \"purpleish\" is not a color",
        "items[0].key: key \"Esc\" is reserved for the terminal",
        "items[0].actions[0]: screen \"nowhere\" does not exist",
        "items[0].actions[1]: \"Bad Name\" is not a valid screen name",
        "items[1]: width and height cannot be negative",
        "items[2]: id \"a\" is used twice",
        "items[2].font: font height must be above 0",
        "items[3]: a Password field cannot have a pattern",
        "items[3].pattern: not a valid pattern",
        "items[4]: \"pictures/x.png\" must be inside img/, snd/ or fonts/",
        "items[4]: \"pictures/x.png\" isn't one of the screen's files",
        "items[5]: \"11H\" is not a card name",
        "items[6].when: condition is empty",
        "items[7]: a Polygon needs at least three points",
        "items[8].actions[0]: \"Not-An-Addon\" is neither a built-in handler nor an add-on name",
        "items[8].actions[1]: \"bad flag\" is not a flag name",
        "items[9].when: at character 15: ",
        "{bbs.users:count(membr}: unknown format",
        "{bbs.users:thousnds}: unknown format",
        "items[11]: \"generated:totp_qr\": generated: images come only from the server",
        "items[12]: it is off the screen, whose canvas is 1920 × 1080",
        "items[14]: \"Not An Addon\" is not a valid add-on name",
        "items[1].actions[0]: no item has id \"ghost\"",
    ];
    for e in expect {
        assert!(got.iter().any(|g| g.starts_with(e)), "missing {e:?} in {got:#?}");
    }
    assert_eq!(got.len(), expect.len(), "{got:#?}");
}

#[test]
fn a_function_call_in_text_is_reported() {
    let board = TestBoard::default();
    let src = r##"Screen(format: 1, background: Solid("black"), items: [
        Text(rect: (0,0,1,1), text: "Rank: {hello.shout(user.username)} and {{not.this(x)}}", font: Font(face: "sans", size: (0, 9)), color: "white"),
    ])"##;
    let got = messages(src, &[], &board);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert!(
        got[0].starts_with("{hello.shout(…)}: text can't call a function"),
        "{got:#?}"
    );
}

#[test]
fn caption_hot_key_is_checked_too() {
    let board = TestBoard::default();
    let src = r##"Screen(format: 1, background: Solid("black"), items: [
        Button(rect: (0,0,1,1), style: Raised(caption: "Price: &$5"), actions: []),
    ])"##;
    let got = messages(src, &[], &board);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert!(got[0].contains("caption hot key"), "{got:#?}");
}

#[test]
fn key_names() {
    for ok in ["F", "7", "F1", "F24", "Enter", "Space", "PageDown"] {
        assert!(check_key(ok).is_ok(), "{ok}");
    }
    for bad in ["Esc", "Tab", "Left", "Alt+Left", "F25", "Ctrl+C", "Shift", "é"] {
        assert!(check_key(bad).is_err(), "{bad}");
    }
}

#[test]
fn include_cycles_are_found() {
    let mut board = TestBoard::default();
    let inc = |n: &str| {
        Package::from_source(
            Path::new("x"),
            &format!(r##"Screen(format: 1, background: Solid("black"), items: [Include("{n}")])"##),
        )
        .unwrap()
        .screen
    };
    board.screens.insert("a".into(), inc("b"));
    board.screens.insert("b".into(), inc("a"));
    let got = messages(
        r##"Screen(format: 1, background: Solid("black"), items: [Include("a")])"##,
        &[],
        &board,
    );
    assert_eq!(got, ["items: Include cycle: test -> a -> b -> a"]);
}

// ---------------------------------------------------------------- packages

fn write_folder(dir: &Path, files: &[(&str, &[u8])]) {
    for (name, data) in files {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }
}

#[test]
fn pack_and_unpack_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("welcome.screen");
    write_folder(
        &folder,
        &[
            ("screen.ron", appendix_a().as_bytes()),
            ("img/castle.jpg", b"not really a jpeg"),
            ("snd/x.ogg", b"ogg"),
        ],
    );
    let unpacked = Package::load(&folder).unwrap();
    assert_eq!(unpacked.assets.len(), 2);

    let packed_path = tmp.path().join("packed.screen");
    unpacked.write_packed(&packed_path).unwrap();
    let packed = Package::load(&packed_path).unwrap();
    assert_eq!(packed.screen, unpacked.screen);
    assert_eq!(packed.assets, unpacked.assets);

    let again = tmp.path().join("again.screen");
    packed.write_unpacked(&again).unwrap();
    assert_eq!(Package::load(&again).unwrap().assets, unpacked.assets);
}

#[test]
fn folders_ignore_clutter_but_reject_strangers() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("a.screen");
    write_folder(
        &folder,
        &[
            ("screen.ron", BLANK.as_bytes()),
            (".DS_Store", b""),
            ("screen.ron~", b""),
        ],
    );
    assert!(Package::load(&folder).is_ok());
    write_folder(&folder, &[("notes/todo.txt", b"")]);
    let err = Package::load(&folder).unwrap_err().to_string();
    assert!(err.contains("folder \"notes\" is not allowed"), "{err}");
}

#[cfg(unix)]
#[test]
fn links_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("a.screen");
    write_folder(&folder, &[("screen.ron", BLANK.as_bytes())]);
    std::fs::create_dir(folder.join("img")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", folder.join("img/p.png")).unwrap();
    let err = Package::load(&folder).unwrap_err().to_string();
    assert!(err.contains("is a link"), "{err}");
}

/// A zip entry: name and contents.
type Entry<'a> = (&'a str, &'a [u8]);

fn raw_zip(path: &Path, entries: &[Entry]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn hostile_zips_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let cases: [(&str, &[Entry], &str); 4] = [
        (
            "escape",
            &[("screen.ron", BLANK.as_bytes()), ("../evil", b"x")],
            "unsafe",
        ),
        (
            "absolute",
            &[("screen.ron", BLANK.as_bytes()), ("/etc/evil", b"x")],
            "unsafe",
        ),
        (
            "stranger",
            &[("screen.ron", BLANK.as_bytes()), ("run.sh", b"x")],
            "not allowed",
        ),
        ("empty", &[("img/a.png", b"x")], "no screen.ron"),
    ];
    for (name, entries, expect) in cases {
        let p = tmp.path().join(format!("{name}.screen"));
        raw_zip(&p, entries);
        let err = Package::load(&p).unwrap_err().to_string();
        assert!(err.contains(expect), "{name}: {err}");
    }
}

// ---------------------------------------------------------------- resolving

struct Visitor {
    flags: BTreeSet<&'static str>,
    lang: Option<&'static str>,
}

impl Values for Visitor {
    fn value(&self, name: &str, _format: Option<&str>) -> Option<String> {
        match name {
            "user.username" => Some("Ann & Co".into()),
            "bbs.name" => Some("Castle BBS".into()),
            _ => None,
        }
    }
}

impl Env for Visitor {
    /// Dotted names in `flags` (`session.new_member`) are true booleans.
    fn value(&self, name: &str) -> Value {
        if self.flags.contains(name) {
            Value::Bool(true)
        } else if name.starts_with("session.") {
            Value::Bool(false)
        } else {
            Value::Blank
        }
    }
    fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }
}

impl Facts for Visitor {
    fn language(&self) -> Option<&str> {
        self.lang
    }
    fn generate(&self, plugin: &str, _args: &str) -> Vec<thea_screen::types::Item> {
        if plugin != "cover" {
            return Vec::new();
        }
        let text = r#"Screen(format: 1, background: Solid("black"), items: [
            Button(rect: (0, 0, 1920, 1080), style: Hotspot, actions: [Callback("covered")]),
            Text(rect: (0, 0, 100, 40), text: "made", font: Font(face: "sans", size: (0, 9)), color: "white"),
        ])"#;
        thea_screen::package::parse(std::path::Path::new("generated"), text)
            .expect("parse")
            .items
    }
}

/// An add-on's generated button covering the whole screen comes after the
/// screen's own buttons, so those still take their clicks (A21).
#[test]
fn generated_buttons_come_after_the_screens_own() {
    let text = r#"Screen(format: 1, background: Solid("black"), items: [
        Generated(plugin: "cover", args: ""),
        Button(rect: (0, 1000, 300, 60), style: Raised(caption: "&Main"), actions: [Goto("main")]),
    ])"#;
    let p = Arc::new(Package {
        screen: thea_screen::package::parse(std::path::Path::new("t"), text).expect("parse"),
        source: text.into(),
        assets: Default::default(),
        builder: None,
    });
    let visitor = Visitor {
        flags: BTreeSet::new(),
        lang: None,
    };
    let r = resolve("t", &p, &visitor, &NoLibrary);
    let kinds: Vec<&str> = r
        .screen
        .items
        .iter()
        .map(|i| match i {
            RItem::Text { .. } => "text",
            RItem::Button {
                look: RButtonLook::Hotspot,
                ..
            } => "hotspot",
            RItem::Button { .. } => "main",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["text", "main", "hotspot"]);
}

#[test]
fn appendix_a_resolves_per_visitor() {
    let mut p = pkg(appendix_a(), &[]);
    p.assets.insert("img/castle.jpg".into(), b"castle".to_vec());
    let p = Arc::new(p);

    let newbie = Visitor {
        flags: ["session.new_member"].into(),
        lang: None,
    };
    let r = resolve("welcome", &p, &newbie, &NoLibrary);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    // Text + one button (new member) = 2 items; no mail, not admin.
    assert_eq!(r.screen.items.len(), 2);
    match &r.screen.items[0] {
        RItem::Text { text, .. } => assert_eq!(text, "Welcome back, Ann & Co!"),
        other => panic!("{other:?}"),
    }
    match &r.screen.items[1] {
        RItem::Button {
            control, look, key, ..
        } => {
            assert_eq!(*control, 0);
            let RButtonLook::Raised(c) = look else { panic!() };
            assert_eq!(c.text, "New here? Start");
            assert_eq!(key, &Some(RKey::Key("N".into())));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(r.controls.len(), 1);
    assert_eq!(r.assets.len(), 1, "the background image travels by hash");
    assert_eq!(r.timers.len(), 1, "timers stay on the server");

    let admin = Visitor {
        flags: ["session.new_mail", "admin"].into(),
        lang: None,
    };
    let r = resolve("welcome", &p, &admin, &NoLibrary);
    // Text + mail + continue + admin = 4, controls numbered in order.
    assert_eq!(r.screen.items.len(), 4);
    let controls: Vec<u32> = r
        .screen
        .items
        .iter()
        .filter_map(|i| match i {
            RItem::Button { control, .. } => Some(*control),
            _ => None,
        })
        .collect();
    assert_eq!(controls, [0, 1, 2]);
    assert!(matches!(&r.controls[0], Control::Button { actions } if actions.len() == 1));
}

struct Lib(BTreeMap<String, Arc<Package>>);

impl Library for Lib {
    fn screen(&self, name: &str) -> Option<Arc<Package>> {
        self.0.get(name).cloned()
    }
    fn shared_asset(&self, _: &str) -> Option<Arc<Vec<u8>>> {
        None
    }
}

#[test]
fn includes_use_their_own_package_and_stop_at_cycles() {
    let mut part = pkg(
        r##"Screen(format: 1, background: Solid("black"), items: [
            Image(rect: (0,0,1,1), src: "img/logo.png"), Include("top")])"##,
        &[],
    );
    part.assets
        .insert("img/logo.png".into(), b"the part's logo".to_vec());
    let lib = Lib([("part".to_string(), Arc::new(part))].into());
    let top = Arc::new(pkg(
        r##"Screen(format: 1, background: Solid("black"), items: [Include("part"),
            Text(rect: (0,0,1,1), text: "Hi", lang: {"de": "Hallo"}, font: Font(face: "sans", size: (0, 10)), color: "white")])"##,
        &[],
    ));
    let german = Visitor {
        flags: BTreeSet::new(),
        lang: Some("de"),
    };
    let r = resolve("top", &top, &german, &lib);
    assert_eq!(r.screen.items.len(), 2);
    assert!(matches!(&r.screen.items[0], RItem::Image { .. }));
    assert!(matches!(&r.screen.items[1], RItem::Text { text, .. } if text == "Hallo"));
    assert_eq!(r.assets.values().next().unwrap().as_slice(), b"the part's logo");
    assert_eq!(r.warnings, ["Include cycle: top -> part -> top"]);
}

#[test]
fn passwords_are_marked_secret() {
    let p = Arc::new(pkg(
        r##"Screen(format: 1, background: Solid("black"), items: [
            Field(id: "handle", rect: (0,0,1,1), kind: Text(max: 30)),
            Field(id: "password", rect: (0,0,1,1), kind: Password)])"##,
        &[],
    ));
    let r = resolve(
        "login",
        &p,
        &Visitor {
            flags: BTreeSet::new(),
            lang: None,
        },
        &NoLibrary,
    );
    assert_eq!(
        r.controls,
        [
            Control::Field {
                id: "handle".into(),
                secret: false
            },
            Control::Field {
                id: "password".into(),
                secret: true
            },
        ]
    );
}

#[test]
fn british_keywords_from_older_files_still_load() {
    let old = r#"(
    format: 1, title: "Old", canvas: (640, 480),
    background: Image(src: "bg.png", fit: Centre, colour: Some("navy")),
    items: [
        Text(rect: (0, 0, 640, 40), text: "Hi", font: Font(face: "sans", size: (0, 20)), colour: "white", align: Centre),
        Rect(rect: (0, 50, 100, 100), pen: Some(Pen(colour: "black")), fill: Solid("grey")),
    ],
)"#;
    let new = old.replace("colour", "color").replace("Centre", "Center");
    let a = thea_screen::package::parse(std::path::Path::new("old.ron"), old).expect("old spelling");
    let b = thea_screen::package::parse(std::path::Path::new("new.ron"), &new).expect("new spelling");
    assert_eq!(a, b);
}

#[test]
fn buttons_and_menu_items_that_sign_out_are_marked() {
    let source = r##"Screen(
    format: 1,
    background: Solid("black"),
    menus: [
        Menu(title: "&Board", items: [
            Item(text: "&Home", actions: [Home]),
            Item(text: "&Sign out", actions: [Logoff]),
        ]),
    ],
    items: [
        Button(rect: (0, 0, 100, 40), style: Raised(caption: "Home"), actions: [Home]),
        Button(rect: (0, 50, 100, 40), style: Raised(caption: "Bye"), actions: [Logoff]),
        Button(rect: (0, 100, 100, 40), style: Raised(caption: "Maybe"),
            actions: [If(when: "admin", then: [Home], else: [Logoff])]),
    ],
)"##;
    let p = Arc::new(pkg(source, &[]));
    let visitor = Visitor {
        flags: BTreeSet::new(),
        lang: None,
    };
    let r = resolve("test", &p, &visitor, &NoLibrary);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let s = &r.screen;
    // Menu items are numbered first: Home 0, Sign out 1; then the buttons.
    let leaves: Vec<bool> = (0..5).map(|c| s.leaves(c)).collect();
    assert_eq!(leaves, [false, true, false, true, true]);
}

#[test]
fn text_with_the_clock_or_minutes_on_is_kept_for_ticking() {
    let source = r##"Screen(
    format: 1,
    background: Solid("black"),
    items: [
        Text(rect: (0, 0, 100, 40), text: "Hello {user.username}", font: Font(face: "sans", size: (0, 24), style: []), color: "white"),
        Text(rect: (0, 50, 100, 40), text: "{date.weekday} {time.now}", font: Font(face: "sans", size: (0, 24), style: []), color: "white"),
        Button(rect: (0, 100, 100, 40), style: Raised(caption: "Go"), actions: [Home]),
        Text(rect: (0, 150, 100, 40), text: "on for {session.minutes_on} min", font: Font(face: "sans", size: (0, 24), style: []), color: "white"),
        Text(rect: (0, 200, 100, 40), text: "{{time.now}} is literal", font: Font(face: "sans", size: (0, 24), style: []), color: "white"),
    ],
)"##;
    let p = Arc::new(pkg(source, &[]));
    let visitor = Visitor {
        flags: BTreeSet::new(),
        lang: None,
    };
    let r = resolve("test", &p, &visitor, &NoLibrary);
    assert_eq!(
        r.ticking,
        [
            (1, "{date.weekday} {time.now}".to_string()),
            (3, "on for {session.minutes_on} min".to_string())
        ]
    );
}

#[test]
fn button_icons_are_checked() {
    let board = TestBoard::with(&["main"]);
    let source = r##"
Screen(format: 1, background: Solid("black"), items: [
    Button(rect: (0, 0, 200, 60), style: Raised(caption: "Files"), icon: Some(Icon(src: "img/files.png", size: 32)), actions: []),
    Button(rect: (0, 80, 200, 60), style: Flat(caption: "Mail"), icon: Some(Icon(src: "img/mail.ico")), actions: []),
    Button(rect: (0, 160, 200, 60), style: Hotspot, icon: Some(Icon(src: "img/files.png", size: 4000, place: Above)), actions: []),
    Button(rect: (0, 240, 200, 60), style: ImageButton(normal: "img/files.png"), icon: Some(Icon(src: "img/files.png")), actions: []),
])"##;
    let problems = messages(source, &["img/files.png", "img/mail.ico"], &board);
    assert_eq!(
        problems,
        [
            "items[1].icon: \"img/mail.ico\": icons are pictures (PNG, JPEG, GIF, WebP or BMP), not .ico files",
            "items[2].icon.size: 4000 is not an icon size: use 8 to 512 (16, 32, 48 and 64 are usual)",
            "items[3].icon: an ImageButton is a picture already: its icon is not drawn",
        ],
        "{problems:#?}"
    );
    // Resolved, an icon carries its picture; one too big is drawn at the most.
    let p = Arc::new(pkg(source, &["img/files.png", "img/mail.ico"]));
    let visitor = Visitor {
        flags: BTreeSet::new(),
        lang: None,
    };
    let r = resolve("test", &p, &visitor, &NoLibrary);
    let icons: Vec<Option<u32>> = r
        .screen
        .items
        .iter()
        .filter_map(|i| match i {
            RItem::Button { icon, .. } => Some(icon.as_ref().map(|i| i.size)),
            _ => None,
        })
        .collect();
    assert_eq!(icons, [Some(32), Some(32), Some(512), Some(32)]);
}

#[test]
fn a_board_from_before_the_new_names_keeps_working() {
    // D-83: `sign_in.screen` is the sign-in screen when there is no
    // `sign_in.screen`, old action names still read, and an old Goto
    // finds a screen kept under its new name.
    let tmp = tempfile::tempdir().unwrap();
    let screen = |actions: &str| {
        format!(
            r#"Screen(format: 1, title: "x", background: Solid("black"), items: [
                Button(rect: (0, 0, 10, 10), style: Hotspot, actions: [{actions}]),
            ])"#
        )
    };
    write_folder(
        &tmp.path().join("login.screen"),
        &[(
            "screen.ron",
            screen(r#"Goto("whoison"), WhoIsOn, Page, PageUser, Logoff, Submit(to: "newuser")"#).as_bytes(),
        )],
    );
    write_folder(
        &tmp.path().join("whos_online.screen"),
        &[("screen.ron", screen("Back").as_bytes())],
    );
    let f = thea_screen::folder::Folder::new(tmp.path());
    assert_eq!(f.screens(), ["sign_in", "whos_online"]);
    let p = f.load("sign_in").expect("found under its old name");
    assert!(f.load("login").is_ok(), "and by its old name");
    let problems = check("sign_in", &p, &f);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn labels_alt_text_and_tab_order_reach_the_terminal() {
    let p = pkg(
        r##"(format: 1, background: Solid("#000000"), items: [
            Button(rect: (0, 0, 100, 30), style: Raised(caption: "&Go on"), actions: [Goto("x")]),
            Button(rect: (0, 40, 100, 30), style: Hotspot, label: "The castle gate", tab: 1, actions: [Goto("x")]),
            Field(id: "name", rect: (0, 80, 100, 30), kind: Text(max: 20), label: "Name", tab: 2),
            Image(rect: (0, 0, 10, 10), src: "img/a.png", alt: "A banner"),
            Image(rect: (0, 0, 10, 10), src: "img/a.png"),
        ])"##,
        &["img/a.png"],
    );
    let visitor = Visitor {
        flags: Default::default(),
        lang: None,
    };
    let r = resolve("x", &std::sync::Arc::new(p), &visitor, &NoLibrary);
    let said: Vec<(String, Option<u32>)> = r
        .screen
        .items
        .iter()
        .filter_map(|i| match i {
            RItem::Button { label, tab, .. } => Some((label.clone(), *tab)),
            RItem::Field { label, tab, .. } => Some((label.clone(), *tab)),
            _ => None,
        })
        .collect();
    // A captioned button without a label is read by its caption.
    assert_eq!(
        said,
        [
            ("Go on".to_string(), None),
            ("The castle gate".to_string(), Some(1)),
            ("Name".to_string(), Some(2)),
        ]
    );
    let alts: Vec<Option<String>> = r
        .screen
        .items
        .iter()
        .filter_map(|i| match i {
            RItem::Image { alt, .. } => Some(alt.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(alts, [Some("A banner".to_string()), None]);
}

#[test]
fn the_kitchen_sink_is_written_and_read_back_the_same() {
    let p = pkg(KITCHEN_SINK, &[]);
    let text = thea_screen::write::to_ron(&p.screen).unwrap_or_else(|e| panic!("{e}"));
    let again =
        Package::from_source(Path::new("again.screen"), &text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(p.screen, again.screen);
    if std::env::var_os("SHOW_RON").is_some() {
        println!("{text}");
    }
}

#[test]
fn screens_pack_and_unpack_in_place() {
    use thea_screen::package::{pack_in_place, unpack_in_place};
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("welcome.screen");
    write_folder(
        &path,
        &[
            ("screen.ron", appendix_a().as_bytes()),
            ("img/castle.jpg", b"jpeg"),
        ],
    );
    let before = Package::load(&path).unwrap();

    assert!(pack_in_place(&path).unwrap());
    assert!(path.is_file(), "packed into one file of the same name");
    assert!(!pack_in_place(&path).unwrap(), "packed already");
    let packed = Package::load(&path).unwrap();
    assert_eq!((&packed.screen, &packed.assets), (&before.screen, &before.assets));

    assert!(unpack_in_place(&path).unwrap());
    assert!(path.is_dir());
    assert!(path.join("img/castle.jpg").is_file());
    assert_eq!(Package::load(&path).unwrap().source, before.source);
    // Nothing left beside it.
    let names: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, ["welcome.screen"]);

    // A broken screen isn't packed, and is left as it was.
    std::fs::write(path.join("screen.ron"), "(format: 1, oops").unwrap();
    assert!(pack_in_place(&path).is_err());
    assert!(path.join("screen.ron").is_file());
}

#[test]
fn a_screen_put_back_with_an_older_file_is_noticed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("screens");
    let back = tmp.path().join("history");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&back).unwrap();
    let p = pkg(appendix_a(), &["img/castle.jpg"]);
    p.write_packed(&dir.join("welcome.screen")).unwrap();
    // The same bytes, with the same time, kept elsewhere (as history keeps them).
    std::fs::copy(dir.join("welcome.screen"), back.join("welcome.screen")).unwrap();
    let when = std::fs::metadata(dir.join("welcome.screen"))
        .unwrap()
        .modified()
        .unwrap();
    std::fs::File::options()
        .write(true)
        .open(back.join("welcome.screen"))
        .unwrap()
        .set_modified(when)
        .unwrap();
    let folder = thea_screen::folder::Folder::new(&dir);
    let before = folder.fingerprint();
    // Put back by renaming: same name, size and time; only the file differs.
    std::fs::rename(back.join("welcome.screen"), dir.join("welcome.screen")).unwrap();
    assert_ne!(folder.fingerprint(), before);
}

#[test]
fn play_sound_steps_are_resolved_to_their_sounds() {
    let text = r#"Screen(format: 1, background: Solid("black"), timers: [Timer(after: 5, actions: [PlaySound("snd/tick.ogg")])],
        items: [
        Button(rect: (0, 0, 10, 10), style: Hotspot, actions: [
            If(when: "true", then: [Confirm(text: "Sure?", yes: [PlaySound("snd/yes.wav")])]),
            PlaySound("snd/gone.ogg"),
        ]),
    ])"#;
    let mut p = pkg(text, &["snd/tick.ogg", "snd/yes.wav"]);
    p.assets
        .insert("snd/yes.wav".into(), b"RIFF\0\0\0\0WAVEfmt ".to_vec());
    let p = Arc::new(p);
    let visitor = Visitor {
        flags: BTreeSet::new(),
        lang: None,
    };
    let r = resolve("t", &p, &visitor, &NoLibrary);
    let names: Vec<&str> = r.sounds.keys().map(String::as_str).collect();
    assert_eq!(names, ["snd/tick.ogg", "snd/yes.wav"]);
    for h in r.sounds.values() {
        assert!(r.assets.contains_key(h), "a named sound is sent like any asset");
    }
    assert!(
        r.warnings.iter().any(|w| w.contains("snd/gone.ogg")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn a_file_that_is_not_a_sound_is_a_problem() {
    let text = r#"Screen(format: 1, background: Solid("black"), items: [Sound(src: "snd/broken.wav")])"#;
    let mut p = pkg(text, &[]);
    p.assets.insert("snd/broken.wav".into(), b"twelve bytes".to_vec());
    let problems: Vec<String> = check("t", &p, &TestBoard::with(&[]))
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    assert!(
        problems.iter().any(|p| p.contains("isn't a sound")),
        "{problems:#?}"
    );
}

#[test]
fn videos_name_a_library_file_and_a_poster() {
    let source = r##"Screen(format: 1, background: Solid("black"), items: [
        Video(rect: (0, 0, 640, 360), file: "uploads/clouds.mp4", poster: "img/poster.png", autoplay: true, muted: true),
        Video(rect: (0, 0, 640, 360), file: "vault/clouds.mp4"),
        Video(rect: (0, 0, 640, 360), file: "clouds.mp4"),
        Video(rect: (0, 0, 640, 360), file: "uploads/clouds.mp4", poster: "img/gone.png"),
    ])"##;
    let problems: Vec<String> = check("test", &pkg(source, &["img/poster.png"]), &knowing())
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    for bad in ["\"vault\"", "\"library/file name\"", "img/gone.png"] {
        assert!(problems.iter().any(|p| p.contains(bad)), "{bad}: {problems:#?}");
    }
    // The first is fine.
    assert_eq!(problems.len(), 3, "{problems:#?}");

    // Resolved: its library and file apart, its poster an asset, its own
    // control number, past the board's.
    let p = Arc::new(pkg(source, &["img/poster.png"]));
    let visitor = Visitor {
        flags: BTreeSet::new(),
        lang: None,
    };
    let r = resolve("t", &p, &visitor, &NoLibrary);
    let RItem::Video {
        control,
        library,
        name,
        poster: Some(poster),
        autoplay: true,
        muted: true,
        controls: true,
        repeat: false,
        ..
    } = &r.screen.items[0]
    else {
        panic!("{:?}", r.screen.items[0])
    };
    assert_eq!((library.as_str(), name.as_str()), ("uploads", "clouds.mp4"));
    assert!(r.assets.contains_key(poster));
    assert!(*control >= thea_screen::resolve::VIDEO_CONTROLS);
    // The one named badly is left out, with a warning.
    assert!(
        r.warnings.iter().any(|w| w.contains("clouds.mp4")),
        "{:?}",
        r.warnings
    );
}
