//! The add-on item rule (`addons.md` §4, `screen-format.md` §9.2): what an
//! add-on draws is a screen in the board's format, and its buttons may
//! only hand clicks back to the add-on (`Callback`), or, with
//! `screens.navigate`, go to a screen (`Goto`, `Back`, `Home`). Anything
//! else could hand out flags, templates or credits through a button.
//! Items generated for a board's screen may also send the screen's form
//! to the add-on that made them (`Submit(to: "<itself>")`), so a poll can
//! make its own voting form.

use std::path::Path;
use thea_screen::types::{Action, FieldKind, Item, Screen};

/// The most an add-on's screen may be, as text.
pub const MAX_TEXT: usize = 256 * 1024;
/// The most items it may hold, counting those inside `If`.
pub const MAX_ITEMS: usize = 2000;

/// Reads an add-on's screen and checks it against the rule; says why not.
pub fn check(text: &str, navigate: bool) -> Result<Screen, String> {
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
    let mut count = 0;
    items(&screen.items, navigate, None, &mut count)?;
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
    items(&screen.items, navigate, Some(addon), &mut count)?;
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
fn items(list: &[Item], navigate: bool, own: Option<&str>, count: &mut usize) -> Result<(), String> {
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
                items(then, navigate, own, count)?;
                items(otherwise, navigate, own, count)?;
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
            Item::Image { .. } | Item::Sound { .. } => {
                return Err("add-on windows cannot show pictures or play sounds yet".into());
            }
            _ => {}
        }
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
