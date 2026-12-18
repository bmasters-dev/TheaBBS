#![allow(clippy::unwrap_used)]
//! Golden-image tests: render screens and compare them with the pictures in
//! `tests/golden/`. To accept new pictures after a deliberate change, run
//! `THEABBS_ACCEPT_GOLDEN=1 cargo test -p thea-render` and look at them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use thea_expr::check::{Type, builtin};
use thea_expr::{Env, Value};
use thea_render::fonts::Fonts;
use thea_render::{Frame, Renderer, UiState};
use thea_screen::package::Package;
use thea_screen::placeholder::Values;
use thea_screen::resolve::{Facts, NoLibrary, resolve};

struct Visitor;

impl Values for Visitor {
    fn value(&self, name: &str, _format: Option<&str>) -> Option<String> {
        match name {
            "user.username" => Some("Ann".into()),
            "bbs.name" => Some("Castle BBS".into()),
            _ => None,
        }
    }
}

/// Every flag is off and every true-or-false value is false.
impl Env for Visitor {
    fn value(&self, name: &str) -> Value {
        match builtin(name) {
            Some(Type::Bool) => Value::Bool(false),
            _ => Value::Blank,
        }
    }
    fn flag(&self, _name: &str) -> bool {
        false
    }
}

impl Facts for Visitor {}

/// A 64×48 picture made here, so the tests carry no image files of their own.
fn test_png() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(64, 48, |x, y| {
        let check = ((x / 8) + (y / 8)) % 2 == 0;
        let r = (x * 4) as u8;
        let g = (y * 5) as u8;
        if check {
            image::Rgba([r, g, 200, 255])
        } else {
            image::Rgba([255 - r, 64, g, 255])
        }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A 32×32 icon: a gold disc with a dark ring, clear corners.
fn test_icon() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(32, 32, |x, y| {
        let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
        let d = (dx * dx + dy * dy).sqrt();
        if d > 15.0 {
            image::Rgba([0, 0, 0, 0])
        } else if d > 12.0 {
            image::Rgba([60, 40, 0, 255])
        } else {
            image::Rgba([240, 200, 40, 255])
        }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

const GALLERY: &str = r##"
Screen(
    format: 1,
    canvas: (640, 480),
    background: Solid("teal"),
    margin: Some(Solid("#202020")),
    items: [
        Rect(rect: (10, 10, 140, 90), pen: Some(Pen(color: "white", width: 3)), fill: Solid("navy")),
        RoundRect(rect: (160, 10, 140, 90), radius: (20, 20), pen: Some(Pen(color: "black")), fill: Hatch(Cross, "red", Some("yellow"))),
        Ellipse(rect: (310, 10, 140, 90), pen: Some(Pen(color: "black", width: 2)),
                fill: Gradient(Radial(center: (380, 55), radius: 70, stops: [(0.0, "white"), (1.0, "purple")]))),
        Pie(rect: (460, 10, 90, 90), start: (550, 55), end: (505, 10), pen: Some(Pen(color: "black")), fill: Solid("olive")),
        Chord(rect: (550, 10, 80, 90), start: (630, 55), end: (590, 10), pen: Some(Pen(color: "black")), fill: Pattern("bricks", "maroon", "silver")),
        Arc(rect: (10, 110, 100, 80), start: (110, 150), end: (10, 150), pen: Pen(color: "yellow", width: 4)),
        Line(points: [(120, 110), (200, 190), (280, 110)], pen: Pen(color: "white", width: 2, style: Dash)),
        Polygon(points: [(300, 190), (340, 110), (380, 190), (290, 140), (390, 140)], winding: false,
                pen: Some(Pen(color: "black")),
                fill: Gradient(Linear(from: (300, 110), to: (300, 190), stops: [(0.0, "fuchsia"), (1.0, "#0000ff80")]))),
        Bezier(points: [(400, 190), (430, 100), (470, 200), (500, 110)], pen: Pen(color: "aqua", width: 3)),
        Dots(points: [(520, 120), (530, 130), (540, 140), (550, 150)], color: "white"),
        Image(rect: (560, 110, 70, 80), src: "img/pic.png", fit: Cover, radius: 10),
        Text(rect: (10, 200, 620, 50), text: "Welcome to {bbs.name}, {user.username}!",
             font: Font(face: "serif", size: (0, 36), style: [Bold, Italic]),
             color: "yellow", align: Center, shadow: Some(Shadow(depth: 3, color: "black"))),
        Text(rect: (10, 250, 300, 60), text: "Raised relief text, wrapped onto a second line.",
             font: Font(face: "sans", size: (0, 20)), color: "silver", wrap: true, relief: Raised),
        Text(rect: (330, 250, 300, 30), text: "Underlined mono",
             font: Font(face: "mono", size: (0, 20), style: [Underline]), color: "white", align: Right),
        Text(rect: (40, 330, 200, 30), text: "Slanted", angle: 15.0,
             font: Font(face: "sans", size: (0, 24), style: [Bold]), color: "red"),
        Card(rect: (330, 290, 50, 70), card: "QH"),
        Card(rect: (390, 290, 50, 70), card: "10S"),
        Card(rect: (450, 290, 50, 70), card: "BACK1"),
        Button(id: "go", rect: (20, 400, 140, 50), style: Raised(caption: "&Go on"), actions: []),
        Button(id: "flat", rect: (170, 400, 140, 50), style: Flat(caption: "&Flat"), actions: []),
        Field(id: "name", rect: (330, 370, 290, 30), kind: Text(max: 40), label: "Your name"),
        Field(id: "pw", rect: (330, 405, 140, 30), kind: Password, label: "Password"),
        Field(id: "pick", rect: (480, 405, 140, 30), kind: Choice(["Red", "Green"]), label: "Color"),
        Field(id: "tick", rect: (330, 440, 290, 30), kind: Check, label: "Remember me"),
    ],
)
"##;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn render(source: &str, size: (u32, u32), ui: &UiState) -> Frame {
    let mut pkg = Package::from_source(Path::new("gallery.screen"), source).unwrap_or_else(|e| panic!("{e}"));
    pkg.assets.insert("img/pic.png".into(), test_png());
    pkg.assets.insert("img/icon.png".into(), test_icon());
    let r = resolve("gallery", &Arc::new(pkg), &Visitor, &NoLibrary);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let mut renderer = Renderer::new(Fonts::bundled().unwrap());
    let frame = renderer.render(&r.screen, &r.assets, size, ui).unwrap();
    assert!(frame.warnings.is_empty(), "{:?}", frame.warnings);
    frame
}

/// Compares with the golden picture, allowing a little rounding drift.
fn compare(name: &str, frame: &Frame) {
    let path = golden_dir().join(format!("{name}.png"));
    if std::env::var_os("THEABBS_ACCEPT_GOLDEN").is_some() {
        std::fs::create_dir_all(golden_dir()).unwrap();
        frame.pixmap.save_png(&path).unwrap();
        return;
    }
    let want = tiny_skia::Pixmap::load_png(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (run with THEABBS_ACCEPT_GOLDEN=1 to create it)",
            path.display()
        )
    });
    let got = &frame.pixmap;
    assert_eq!(
        (want.width(), want.height()),
        (got.width(), got.height()),
        "{name}: size"
    );
    let differ = want
        .data()
        .chunks(4)
        .zip(got.data().chunks(4))
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 2))
        .count();
    let allowed = (got.width() * got.height()) as usize / 1000;
    if differ > allowed {
        let out = std::env::temp_dir().join(format!("theabbs-golden-{name}.png"));
        got.save_png(&out).unwrap();
        panic!(
            "{name}: {differ} pixels differ (allowed {allowed}); this run's picture is at {}",
            out.display()
        );
    }
}

#[test]
fn gallery() {
    // Wider than 4:3, so the margins show on the left and right.
    let frame = render(GALLERY, (800, 480), &UiState::default());
    assert_eq!(frame.scale, 1.0);
    assert_eq!(frame.canvas.left(), 80.0);
    compare("gallery", &frame);
}

#[test]
fn gallery_scaled_with_state() {
    // Controls are numbered in screen order: go, flat, name, pw, pick, tick.
    let number = |want: &str| {
        ["go", "flat", "name", "pw", "pick", "tick"]
            .iter()
            .position(|n| *n == want)
            .unwrap() as u32
    };
    let mut ui = UiState {
        pressed: Some(number("go")),
        hover: Some(number("flat")),
        focus: Some(number("name")),
        ..UiState::default()
    };
    ui.values.insert(number("name"), "Ann".into());
    ui.values.insert(number("pw"), "secret".into());
    ui.on.insert(number("tick"));
    let frame = render(GALLERY, (320, 300), &ui);
    assert_eq!(frame.scale, 0.5);
    compare("gallery-small-state", &frame);
}

#[test]
fn hits_follow_the_canvas() {
    let frame = render(GALLERY, (1280, 960), &UiState::default());
    assert_eq!(frame.scale, 2.0);
    // The Go button sits at (20, 400) on the canvas: (40, 800) in pixels.
    assert_eq!(frame.hit(41.0, 801.0), Some(0));
    assert_eq!(frame.hit(39.0, 801.0), None);
    assert_eq!(frame.hits.len(), 6);
}

const FADED: &str = r##"
Screen(
    format: 1,
    canvas: (640, 480),
    background: Image(src: "img/pic.png", fit: Tile, opacity: Some(0.35), color: Some("navy")),
    items: [
        Text(rect: (0, 200, 640, 80), text: "Navy shows through",
             font: Font(face: "sans", size: (0, 48), style: [Bold]), color: "white", align: Center),
    ],
)
"##;

#[test]
fn faded_background_over_a_color() {
    // Taller than 4:3: the margins above and below get the same faded image.
    let frame = render(FADED, (640, 600), &UiState::default());
    compare("faded-background", &frame);
}

const HOTSPOTS: &str = r##"
Screen(
    format: 1,
    canvas: (640, 480),
    background: Image(src: "img/pic.png", fit: Stretch),
    items: [
        Button(id: "glow", rect: (40, 40, 240, 160), style: Hotspot, on_hover: Some(Glow), actions: []),
        Button(id: "dark", rect: (360, 40, 240, 160), style: Hotspot, on_press: Some(Darken), actions: []),
        Button(id: "line", rect: (40, 280, 240, 160), style: Hotspot, on_hover: Some(Outline("gold")), actions: []),
        Button(id: "tint", rect: (360, 280, 240, 160), style: Hotspot, on_press: Some(Tint("#ff000060")), actions: []),
        Button(id: "none", rect: (290, 210, 60, 60), style: Hotspot, actions: []),
    ],
)
"##;

#[test]
fn hotspot_effects() {
    // Controls in order: glow 0, dark 1, line 2, tint 3, none 4.
    let mut ui = UiState {
        hover: Some(0),
        pressed: Some(1),
        ..UiState::default()
    };
    // Selected counts as pressed; with no on_press, on_hover is used.
    ui.on.insert(2);
    ui.on.insert(3);
    // A hotspot with no effects shows nothing, even when pressed.
    ui.on.insert(4);
    let frame = render(HOTSPOTS, (640, 480), &ui);
    compare("hotspots", &frame);
}

#[test]
fn pointers() {
    use thea_render::Cursor;
    let frame = render(GALLERY, (640, 480), &UiState::default());
    let cursor = |x, y| frame.hit_at(x, y).map(|h| h.cursor);
    assert_eq!(cursor(30.0, 410.0), Some(Cursor::Hand), "button");
    assert_eq!(cursor(340.0, 380.0), Some(Cursor::Text), "text field");
    assert_eq!(cursor(340.0, 450.0), Some(Cursor::Hand), "tick box");
    assert_eq!(cursor(500.0, 415.0), Some(Cursor::Hand), "choice");
    assert_eq!(cursor(5.0, 5.0), None, "plain drawing: the normal arrow");
}

const FACES: &str = r##"
Screen(
    format: 1,
    canvas: (800, 520),
    background: Solid("ivory"),
    items: [
        Text(rect: (20, 10, 760, 70), text: "Logotype Regular", font: Font(face: "logotype", size: (0, 48)), color: "black"),
        Text(rect: (20, 80, 760, 70), text: "Logotype Bold", font: Font(face: "logotype", size: (0, 48), style: [Bold]), color: "black"),
        Text(rect: (20, 150, 760, 90), text: "Script: welcome, traveler", font: Font(face: "script", size: (0, 64)), color: "maroon"),
        Text(rect: (20, 250, 760, 60), text: "Symbol: α β γ ∑ ∫ √ ∞ ≠ ≤ π", font: Font(face: "symbol", size: (0, 40)), color: "navy"),
        Text(rect: (20, 320, 760, 60), text: "Dingbats: ★ ☎ ✈ ☞ ♔ ♞ ♠ ♥ ⚑ ☺ ♫ ⚓", font: Font(face: "dingbats", size: (0, 40)), color: "darkgreen"),
        Text(rect: (20, 400, 760, 50), text: "Serif · Sans · Mono", font: Font(face: "serif", size: (0, 32)), color: "black"),
        Text(rect: (20, 450, 760, 50), text: "Liberation Sans and Mono", font: Font(face: "sans", size: (0, 32), style: [Italic]), color: "black"),
    ],
)
"##;

#[test]
fn every_face() {
    let frame = render(FACES, (800, 520), &UiState::default());
    compare("faces", &frame);
}

const ICONS: &str = r##"
Screen(
    format: 1,
    canvas: (640, 480),
    background: Solid("#304060"),
    items: [
        Button(rect: (20, 20, 280, 60), style: Raised(caption: "&Files"), icon: Some(Icon(src: "img/icon.png", size: 32)), actions: []),
        Button(rect: (340, 20, 280, 60), style: Raised(caption: "Mail"), icon: Some(Icon(src: "img/icon.png", size: 32, place: Right)), actions: []),
        Button(rect: (20, 110, 160, 120), style: Raised(caption: "Chat"), icon: Some(Icon(src: "img/icon.png", size: 48, place: Above)), actions: []),
        Button(rect: (220, 110, 180, 60), style: Flat(caption: "Who"), icon: Some(Icon(src: "img/icon.png", size: 16)), actions: []),
        Button(rect: (440, 110, 64, 64), style: Raised(caption: ""), icon: Some(Icon(src: "img/icon.png", size: 32)), actions: []),
        Button(rect: (540, 110, 64, 64), style: Hotspot, icon: Some(Icon(src: "img/icon.png", size: 64)), actions: []),
        Button(rect: (20, 260, 280, 60), style: Raised(caption: "Pressed"), icon: Some(Icon(src: "img/icon.png", size: 32)), actions: []),
        Button(rect: (340, 260, 280, 40), style: Raised(caption: "Too big"), icon: Some(Icon(src: "img/icon.png", size: 128)), actions: []),
        Button(rect: (20, 360, 280, 60), style: Raised(caption: "No icon"), actions: []),
    ],
)
"##;

#[test]
fn button_icons() {
    // Controls in order; the seventh (6) is pressed.
    let ui = UiState {
        pressed: Some(6),
        ..UiState::default()
    };
    let frame = render(ICONS, (640, 480), &ui);
    compare("icons", &frame);
}

#[test]
fn icon_layout_keeps_the_caption_room() {
    use thea_render::icon_layout;
    use thea_screen::types::IconPlace;
    let r = (0, 0, 200, 60);
    // Left: a margin of 7, the icon, then the caption in what is left.
    assert_eq!(
        icon_layout(&r, 32, IconPlace::Left, true),
        ((39, 0, 161, 60), (7, 14, 32, 32))
    );
    // Too big for the button: it shrinks to fit inside the margins.
    assert_eq!(icon_layout(&r, 128, IconPlace::Right, true).1, (147, 7, 46, 46));
    // No caption: in the middle.
    assert_eq!(icon_layout(&r, 16, IconPlace::Above, false).1, (92, 22, 16, 16));
}

#[test]
fn margins_carry_the_pictures_edges() {
    // A picture background with no margin setting: the margins beside the
    // canvas take the colors along its edges, a little darker further out.
    let screen = r##"
Screen(
    format: 1,
    canvas: (640, 480),
    background: Image(src: "img/pic.png", fit: Stretch),
    items: [],
)
"##;
    let frame = render(screen, (960, 480), &UiState::default());
    let px = |x: u32, y: u32| {
        let p = frame.pixmap.pixel(x, y).unwrap().demultiply();
        [p.red() as i32, p.green() as i32, p.blue() as i32]
    };
    let (left, right) = (160, 800);
    for y in [40, 240, 440] {
        let edge = px(left, y);
        let near = px(left - 1, y);
        let far = px(0, y);
        let close = |a: [i32; 3], b: [i32; 3], d: i32| a.iter().zip(b).all(|(x, y)| (x - y).abs() <= d);
        assert!(close(near, edge, 60), "row {y}: {near:?} next to {edge:?}");
        assert!(
            far.iter().sum::<i32>() <= near.iter().sum::<i32>(),
            "row {y}: darker further out"
        );
        assert!(px(right, y) != [0, 0, 0], "row {y}: right margin filled");
    }
    // An explicit margin still wins.
    let black = screen.replace("background:", "margin: Some(Solid(\"black\")),\n    background:");
    let frame = render(&black, (960, 480), &UiState::default());
    let p = frame.pixmap.pixel(10, 240).unwrap();
    assert_eq!((p.red(), p.green(), p.blue()), (0, 0, 0));
}

#[test]
fn a_video_box_shows_its_poster_and_a_play_sign_and_takes_clicks() {
    // No poster: a dark box, the play sign in the middle, a control of the
    // terminal's own.
    let screen = r##"
Screen(
    format: 1,
    canvas: (640, 480),
    background: Solid("#3050a0"),
    items: [Video(rect: (100, 100, 400, 200), file: "skies/clouds.mp4")],
)
"##;
    let frame = render(screen, (640, 480), &UiState::default());
    let px = |f: &Frame, x: u32, y: u32| {
        let p = f.pixmap.pixel(x, y).unwrap();
        (p.red(), p.green(), p.blue())
    };
    assert_eq!(px(&frame, 110, 110), (0x12, 0x14, 0x1a), "the dark box");
    assert_eq!(px(&frame, 300, 200), (0xff, 0xff, 0xff), "the play sign's middle");
    assert_eq!(px(&frame, 50, 50), (0x30, 0x50, 0xa0), "outside it");
    let hit = frame
        .hits
        .iter()
        .find(|h| h.control >= thea_screen::resolve::VIDEO_CONTROLS);
    assert!(hit.is_some_and(|h| h.rect.left() == 100.0 && h.rect.width() == 400.0));
    // With a poster, the poster shows where the box was dark.
    let with = screen.replace(
        r#"file: "skies/clouds.mp4")"#,
        r#"file: "skies/clouds.mp4", poster: "img/pic.png", fit: Stretch)"#,
    );
    let frame = render(&with, (640, 480), &UiState::default());
    assert_ne!(px(&frame, 110, 110), (0x12, 0x14, 0x1a), "the poster");
}
