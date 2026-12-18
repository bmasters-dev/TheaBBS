//! The add-on item rule (`addons.md` §4, `screen-format.md` §9.2): what an
//! add-on draws is a screen in the board's format, and its buttons may
//! only hand clicks back to the add-on (`Callback`), or, with
//! `screens.navigate`, go to a screen (`Goto`, `Back`, `Home`). Anything
//! else could hand out flags, templates or credits through a button.
//! Items generated for a board's screen may also send the screen's form
//! to the add-on that made them (`Submit(to: "<itself>")`), so a poll can
//! make its own voting form.

use crate::files::Files;
use std::path::Path;
use thea_screen::types::{Action, Background, ButtonStyle, FieldKind, Item, Screen};

/// The most an add-on's screen may be, as text.
pub const MAX_TEXT: usize = 256 * 1024;
/// The most items it may hold, counting those inside `If`.
pub const MAX_ITEMS: usize = 2000;

/// Reads an add-on's screen and checks it against the rule; says why not.
/// For an add-on with no pictures of its own.
pub fn check(text: &str, navigate: bool) -> Result<Screen, String> {
    check_with(text, navigate, &Files::default())
}

/// [`check`] for an add-on whose own pictures are `files` (interface 1.1):
/// `Image` items and image backgrounds may show those, and nothing else.
pub fn check_with(text: &str, navigate: bool, files: &Files) -> Result<Screen, String> {
    if text.len() > MAX_TEXT {
        return Err("the screen is larger than 256 KB".into());
    }
    let screen = thea_screen::package::parse(Path::new("add-on screen"), text).map_err(|e| e.to_string())?;
    if !screen.menus.is_empty() {
        return Err("add-on windows have no menus".into());
    }
    if !screen.timers.is_empty() {
        return Err("add-on windows have no timers: the add-on's tick does that".into());
    }
    if let Some((w, h)) = screen.canvas
        && !((100..=4000).contains(&w) && (100..=4000).contains(&h))
    {
        return Err("a window's canvas is 100 to 4000 units each way".into());
    }
    for src in pictures(&screen) {
        picture(src, files)?;
    }
    let mut count = 0;
    items(&screen.items, navigate, None, Some(files), &mut count)?;
    Ok(screen)
}

/// Reads the items an add-on generates for `Generated(plugin, args)` (a
/// RON list) and checks them against the same rule. Each `Callback` is
/// given the add-on's name in front, `trivia/next`, so a click on the
/// board's screen finds its way back.
pub fn check_generated(text: &str, addon: &str, navigate: bool) -> Result<Vec<Item>, String> {
    if text.len() > MAX_TEXT {
        return Err("the items are larger than 256 KB".into());
    }
    let wrapped = format!("Screen(format: 1, background: Solid(\"black\"), items: {text})");
    let screen =
        thea_screen::package::parse(Path::new("generated items"), &wrapped).map_err(|e| e.to_string())?;
    let mut count = 0;
    items(&screen.items, navigate, Some(addon), None, &mut count)?;
    let mut list = screen.items;
    tag(&mut list, addon);
    Ok(list)
}

/// `Callback("next")` → `Callback("trivia/next")`, inside `If` too.
fn tag(list: &mut [Item], addon: &str) {
    for item in list {
        match item {
            Item::Button { actions, .. } => {
                for a in actions {
                    if let Action::Callback(name) = a {
                        *name = format!("{addon}/{name}");
                    }
                }
            }
            Item::If { then, otherwise, .. } => {
                tag(then, addon);
                tag(otherwise, addon);
            }
            _ => {}
        }
    }
}

/// `own`: the add-on's name, for items generated on a board's screen.
/// `files`: its pictures, for a window; none on a board's screen.
fn items(
    list: &[Item],
    navigate: bool,
    own: Option<&str>,
    files: Option<&Files>,
    count: &mut usize,
) -> Result<(), String> {
    for item in list {
        *count += 1;
        if *count > MAX_ITEMS {
            return Err(format!("more than {MAX_ITEMS} items"));
        }
        match item {
            Item::Button { actions, .. } => {
                for a in actions {
                    action(a, navigate, own)?;
                }
            }
            Item::If { then, otherwise, .. } => {
                items(then, navigate, own, files, count)?;
                items(otherwise, navigate, own, files, count)?;
            }
            Item::Field {
                kind: FieldKind::Password,
                ..
            } => {
                // A password box drawn by an add-on could pass for the
                // board's own sign-in and hand it what is typed.
                return Err("add-ons may not ask for passwords".into());
            }
            Item::Include(_) => return Err("add-on windows cannot include other screens".into()),
            Item::Generated { .. } => return Err("add-on windows cannot hold generated items".into()),
            Item::AddOn { .. } => return Err("add-ons cannot put add-on boxes in what they draw".into()),
            // A window's pictures are checked by `pictures`.
            Item::Image { .. } if files.is_some() => {}
            Item::Image { .. } => return Err("pictures show only in an add-on's own window".into()),
            Item::Sound { .. } => {
                return Err("add-ons play sounds with ui.play-sound, not Sound items".into());
            }
            _ => {}
        }
    }
    Ok(())
}

/// The pictures a screen names: its background's and margin's, its
/// `Image` items', and its buttons' pictures and icons, inside `If` too.
pub fn pictures(screen: &Screen) -> Vec<&str> {
    fn walk<'a>(list: &'a [Item], found: &mut Vec<&'a str>) {
        for i in list {
            match i {
                Item::Image { src, .. } => found.push(src),
                Item::Button { style, icon, .. } => {
                    if let ButtonStyle::ImageButton {
                        normal,
                        hover,
                        pressed,
                        ..
                    } = style
                    {
                        found.push(normal);
                        found.extend(hover.as_deref());
                        found.extend(pressed.as_deref());
                    }
                    found.extend(icon.as_ref().map(|i| i.src.as_str()));
                }
                Item::If { then, otherwise, .. } => {
                    walk(then, found);
                    walk(otherwise, found);
                }
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    for b in std::iter::once(&screen.background).chain(&screen.margin) {
        if let Background::Image { src, .. } = b {
            found.push(src.as_str());
        }
    }
    walk(&screen.items, &mut found);
    found
}

/// `src` names one of the add-on's own pictures.
fn picture(src: &str, files: &Files) -> Result<(), String> {
    if files.picture(src) {
        Ok(())
    } else if src.starts_with("img/") {
        Err(format!("{src:?} is not in the add-on's img folder"))
    } else {
        Err(format!(
            "{src:?}: an add-on shows only its own pictures, named like \"img/cards/ace.png\""
        ))
    }
}

fn action(a: &Action, navigate: bool, own: Option<&str>) -> Result<(), String> {
    match a {
        Action::Submit { to } if Some(to.as_str()) == own => Ok(()),
        Action::Callback(name) if !name.is_empty() && name.len() <= 200 => Ok(()),
        Action::Callback(_) => Err("a Callback needs a name, at most 200 bytes".into()),
        Action::Goto(_) | Action::Back | Action::Home if navigate => Ok(()),
        Action::Goto(_) | Action::Back | Action::Home => {
            Err("going to screens needs screens.navigate, which this add-on does not have".into())
        }
        other => Err(format!(
            "an add-on's buttons may only use Callback (and Goto, Back, Home with screens.navigate), not {}",
            name_of(other)
        )),
    }
}

/// The action's name as screens write it: "SetFlag".
fn name_of(a: &Action) -> String {
    let text = format!("{a:?}");
    text.split(['(', ' ', '{']).next().unwrap_or("").to_string()
}

/// The SDK's screen builder (`addons/theabbs-addon`), so its tests can
/// check that every helper writes items the board takes.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../addons/theabbs-addon/src/screen.rs"]
mod sdk_screen;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sdk_helpers_write_what_the_board_reads() {
        use super::sdk_screen::{Look, Screen};
        let mut s = Screen::new("Every helper", 800, 600);
        s.background("#102030");
        s.text((10, 10, 300, 30), "Plain", 20, "white")
            .text_with(
                (10, 50, 300, 30),
                "Styled",
                &Look::new(20, "gold").bold().italic().center().shadow().one_line(),
            )
            .rect((10, 90, 50, 50), "red")
            .round_rect((70, 90, 50, 50), 8, "green")
            .frame((130, 90, 50, 50), "white", 3)
            .line((10, 160), (200, 160), "yellow", 4)
            .card((10, 180, 80, 112), "QH")
            .button((100, 180, 120, 40), "Go", "go")
            .flat_button((100, 230, 120, 40), "Flat", "flat")
            .hotspot((10, 180, 80, 112), "card")
            .any_key();
        let text = s.to_string();
        if let Err(e) = check(&text, false) {
            panic!("{e}\n{text}");
        }
    }

    /// A window's screen holding the items of a RON list.
    fn screen_with(list: &str) -> String {
        screen(list.trim_start_matches('[').trim_end_matches(']'))
    }

    fn screen(items: &str) -> String {
        format!(
            "Screen(format: 1, title: \"Game\", canvas: (800, 600), background: Solid(\"navy\"), items: [{items}])"
        )
    }

    #[test]
    fn no_password_fields() {
        let field = r#"Field(id: "pw", rect: (0, 0, 300, 50), kind: Password, label: "Password")"#;
        assert!(
            check(&screen(field), false)
                .expect_err("refused")
                .contains("passwords")
        );
        assert!(check_generated(&format!("[{field}]"), "game", false).is_err());
        let text = r#"Field(id: "name", rect: (0, 0, 300, 50), kind: Text(max: 20), label: "Name")"#;
        assert!(check(&screen(text), false).is_ok());
    }

    #[test]
    fn callbacks_only_unless_navigating() {
        let ok = screen(
            "Text(rect: (10, 10, 200, 30), text: \"Hi\", font: Font(face: \"sans\", size: (0, 22), style: []), color: \"white\"), Button(rect: (10, 50, 100, 30), style: Raised(caption: \"Go\"), actions: [Callback(\"go\")])",
        );
        let s = check(&ok, false).expect("ok");
        assert_eq!(s.canvas(), (800, 600));

        let flag =
            screen("Button(rect: (0, 0, 9, 9), style: Raised(caption: \"x\"), actions: [SetFlag(\"vip\")])");
        let e = check(&flag, true).expect_err("refused");
        assert!(e.ends_with("not SetFlag"), "{e}");

        let goto =
            screen("Button(rect: (0, 0, 9, 9), style: Raised(caption: \"x\"), actions: [Goto(\"main\")])");
        assert!(check(&goto, false).is_err());
        assert!(check(&goto, true).is_ok());

        let hidden = screen(
            "If(when: \"true\", then: [Button(rect: (0, 0, 9, 9), style: Raised(caption: \"x\"), actions: [Purchase(item: \"vip\", price: 1, then: [])])])",
        );
        assert!(check(&hidden, true).is_err(), "inside If too");
        assert!(check(&screen("Include(\"footer\")"), true).is_err());
        let boxed = "AddOn(rect: (0, 0, 300, 200), name: \"trivia\")";
        assert!(check(&screen(boxed), true).is_err(), "no add-on boxes");
        assert!(check_generated(&format!("[{boxed}]"), "game", true).is_err());
        assert!(
            check(
                "Screen(format: 1, background: Solid(\"navy\"), timers: [Timer(after: 1, actions: [Back])])",
                true
            )
            .is_err()
        );
        assert!(check("not a screen", true).is_err());
    }

    #[test]
    fn generated_items_are_tagged() {
        let list =
            "[Button(rect: (0, 0, 9, 9), style: Raised(caption: \"x\"), actions: [Callback(\"next\")])]";
        let items = check_generated(list, "trivia", false).expect("ok");
        let Item::Button { actions, .. } = &items[0] else {
            panic!("{items:?}")
        };
        assert_eq!(actions, &[Action::Callback("trivia/next".into())]);
        assert!(check_generated("[Include(\"x\")]", "trivia", true).is_err());
        assert!(check_generated("Text()", "trivia", true).is_err());

        // A form may go to the add-on that made it, and to no other.
        let submit = |to: &str| {
            format!(
                "[Button(rect: (0, 0, 9, 9), style: Raised(caption: \"x\"), actions: [Submit(to: {to:?})])]"
            )
        };
        assert!(check_generated(&submit("poll"), "poll", false).is_ok());
        assert!(check_generated(&submit("login"), "poll", false).is_err());
        assert!(
            check(&screen_with(&submit("poll")), false).is_err(),
            "not in windows"
        );
    }

    #[test]
    fn only_its_own_pictures() {
        let mut map = std::collections::BTreeMap::new();
        map.insert("img/ace.png".to_string(), b"\x89PNG\r\n\x1a\n".to_vec());
        map.insert("sound/deal.ogg".to_string(), b"OggS".to_vec());
        let files = Files::from_map(map);
        let image = |src: &str| format!(r#"Image(rect: (0, 0, 100, 140), src: "{src}")"#);
        assert!(check_with(&screen(&image("img/ace.png")), false, &files).is_ok());
        for src in [
            "img/king.png",
            "sound/deal.ogg",
            "shared:img/logo.png",
            "generated:totp_qr",
        ] {
            assert!(check_with(&screen(&image(src)), false, &files).is_err(), "{src}");
        }
        assert!(
            check(&screen(&image("img/ace.png")), false)
                .expect_err("no files")
                .contains("img folder")
        );
        let back =
            r#"Screen(format: 1, canvas: (800, 600), background: Image(src: "img/ace.png"), items: [])"#;
        assert!(check_with(back, false, &files).is_ok());
        assert!(check(back, false).is_err());
        // On a board's screen, generated items show no pictures.
        assert!(check_generated(&format!("[{}]", image("img/ace.png")), "game", false).is_err());
        let card = |src: &str| {
            format!(
                r#"Button(rect: (0, 0, 100, 140), style: ImageButton(normal: "{src}"), actions: [Callback("play")])"#
            )
        };
        assert!(check_with(&screen(&card("img/ace.png")), false, &files).is_ok());
        assert!(check_with(&screen(&card("img/king.png")), false, &files).is_err());
        let sound = r#"Sound(src: "sound/deal.ogg")"#;
        assert!(
            check_with(&screen(sound), false, &files)
                .expect_err("refused")
                .contains("play-sound")
        );
    }
}
