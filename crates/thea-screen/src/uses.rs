//! What a screen uses that is worked out for each member: its conditions,
//! placeholders, generated items and included screens. The server reads
//! this before resolving a screen, to ask add-ons for what it needs first
//! (M7 step 7.3); resolving itself never waits.

use crate::placeholder::{Token, tokens};
use crate::types::{Item, MenuBarEntry, MenuEntry, Screen};

/// What one screen (not its includes) uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uses {
    /// Conditions decided when it is resolved (`If` items and menus).
    pub conditions: Vec<String>,
    /// Every `{name}` in its text, without formats.
    pub placeholders: Vec<String>,
    /// `Generated(plugin, args)`, in order.
    pub generated: Vec<(String, String)>,
    /// Screens it includes.
    pub includes: Vec<String>,
}

/// Reads what `screen` uses.
pub fn uses(screen: &Screen) -> Uses {
    let mut u = Uses::default();
    items(&screen.items, &mut u);
    for m in &screen.menus {
        bar(m, &mut u);
    }
    if let Ok(all) = ron::to_string(screen) {
        for t in tokens(&all) {
            if let Token::Var { name, .. } = t
                && !u.placeholders.contains(&name)
            {
                u.placeholders.push(name);
            }
        }
    }
    u
}

fn items(list: &[Item], u: &mut Uses) {
    for item in list {
        match item {
            Item::If {
                when,
                then,
                otherwise,
            } => {
                u.conditions.push(when.clone());
                items(then, u);
                items(otherwise, u);
            }
            Item::Include(name) => u.includes.push(name.clone()),
            Item::Generated { plugin, args } => u.generated.push((plugin.clone(), args.clone())),
            _ => {}
        }
    }
}

fn bar(m: &MenuBarEntry, u: &mut Uses) {
    match m {
        MenuBarEntry::Menu { items, .. } => items.iter().for_each(|e| entry(e, u)),
        MenuBarEntry::If {
            when,
            then,
            otherwise,
        } => {
            u.conditions.push(when.clone());
            then.iter().chain(otherwise).for_each(|m| bar(m, u));
        }
    }
}

fn entry(e: &MenuEntry, u: &mut Uses) {
    match e {
        MenuEntry::Submenu { items, .. } => items.iter().for_each(|e| entry(e, u)),
        MenuEntry::If {
            when,
            then,
            otherwise,
        } => {
            u.conditions.push(when.clone());
            then.iter().chain(otherwise).for_each(|e| entry(e, u));
        }
        MenuEntry::Item { .. } | MenuEntry::Separator => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_conditions_placeholders_and_generated() {
        let s = crate::package::parse(
            std::path::Path::new("t"),
            r#"Screen(format: 1, background: Solid("navy"), items: [
                Text(rect: (0, 0, 9, 9), text: "Score {trivia.score:thousands}", font: Font(face: "sans", size: (0, 20)), color: "white"),
                If(when: "trivia.rank(user.username) < 3", then: [Generated(plugin: "trivia", args: "top")]),
                Include("footer"),
            ], menus: [If(when: "user.visits > 1", then: [])])"#,
        )
        .expect("parse");
        let u = uses(&s);
        assert_eq!(
            u.conditions,
            ["trivia.rank(user.username) < 3", "user.visits > 1"]
        );
        assert_eq!(u.placeholders, ["trivia.score"]);
        assert_eq!(u.generated, [("trivia".to_string(), "top".to_string())]);
        assert_eq!(u.includes, ["footer"]);
    }
}
