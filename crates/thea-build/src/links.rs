//! Which screens lead to a screen: by a Goto anywhere in what they do
//! (buttons, menus, timers, nested steps) or by including it. Asked
//! before a screen is deleted.

use thea_screen::types::{Action, Item, MenuBarEntry, MenuEntry, Screen};

fn in_actions(actions: &[Action], name: &str) -> bool {
    actions.iter().any(|a| match a {
        Action::Goto(n) => n == name,
        Action::Confirm { yes, no, .. } => in_actions(yes, name) || in_actions(no, name),
        Action::If { then, otherwise, .. } => in_actions(then, name) || in_actions(otherwise, name),
        Action::Purchase { then, .. } => in_actions(then, name),
        _ => false,
    })
}

fn in_items(items: &[Item], name: &str) -> bool {
    items.iter().any(|i| match i {
        Item::Button { actions, .. } => in_actions(actions, name),
        Item::If { then, otherwise, .. } => in_items(then, name) || in_items(otherwise, name),
        Item::Include(n) => n == name,
        _ => false,
    })
}

fn in_entries(entries: &[MenuEntry], name: &str) -> bool {
    entries.iter().any(|e| match e {
        MenuEntry::Item { actions, .. } => in_actions(actions, name),
        MenuEntry::Separator => false,
        MenuEntry::Submenu { items, .. } => in_entries(items, name),
        MenuEntry::If { then, otherwise, .. } => in_entries(then, name) || in_entries(otherwise, name),
    })
}

fn in_bar(bar: &[MenuBarEntry], name: &str) -> bool {
    bar.iter().any(|e| match e {
        MenuBarEntry::Menu { items, .. } => in_entries(items, name),
        MenuBarEntry::If { then, otherwise, .. } => in_bar(then, name) || in_bar(otherwise, name),
    })
}

/// Whether `screen` leads to the screen `name`.
pub fn leads_to(screen: &Screen, name: &str) -> bool {
    in_items(&screen.items, name)
        || in_bar(&screen.menus, name)
        || screen.timers.iter().any(|t| in_actions(&t.actions, name))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;

    fn screen(items: &str, rest: &str) -> Screen {
        thea_screen::package::parse(
            Path::new("t"),
            &format!(r##"(format: 1, background: Solid("#000000"), items: [{items}]{rest})"##),
        )
        .unwrap()
    }

    #[test]
    fn a_goto_anywhere_leads_there() {
        let nested = screen(
            r#"If(when: "user.approved", then: [Button(rect: (0,0,9,9), style: Hotspot,
                actions: [Confirm(text: "Go?", yes: [Goto("games")])])])"#,
            "",
        );
        assert!(leads_to(&nested, "games"));
        assert!(!leads_to(&nested, "mail"));
        let menu = screen(
            "",
            r#", menus: [Menu(title: "G", items: [Submenu(title: "S", items: [Item(text: "x", actions: [Goto("games")])])])]"#,
        );
        assert!(leads_to(&menu, "games"));
        let timer = screen("", r#", timers: [Timer(after: 3, actions: [Goto("games")])]"#);
        assert!(leads_to(&timer, "games"));
        assert!(leads_to(&screen(r#"Include("games")"#, ""), "games"));
    }
}
