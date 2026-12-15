//! A screen's menu bar as one tree the builder's helper can show
//! indented, add to, change and reorder, and its timers in words
//! (screen-format.md §8, §9.3). Menus hold items, lines and submenus;
//! condition groups hold either menus (on the bar) or items (in a menu).

use crate::plain::{condition_say, condition_split};
use crate::steps;
use thea_screen::types::{Action, MenuBarEntry, MenuEntry, Timer};

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Menu {
        title: String,
    },
    Item {
        text: String,
        tip: String,
        actions: Vec<Action>,
    },
    Line,
    Submenu {
        title: String,
    },
    /// Shows `then` only when the condition holds, `otherwise` if not.
    Group {
        when: String,
    },
}

/// One entry and what is inside it: a menu's or submenu's entries in
/// `then`, a group's in `then` and `otherwise`.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub what: What,
    pub then: Vec<Node>,
    pub otherwise: Vec<Node>,
}

impl Node {
    pub fn new(what: What) -> Node {
        Node {
            what,
            then: Vec::new(),
            otherwise: Vec::new(),
        }
    }

    fn holds(&self) -> bool {
        matches!(
            self.what,
            What::Menu { .. } | What::Submenu { .. } | What::Group { .. }
        )
    }
}

/// A step down: into the `otherwise` list (true) or the `then` list, at
/// an index. The bar itself is a `then` list.
pub type Path = Vec<(bool, usize)>;

pub fn from_bar(bar: &[MenuBarEntry]) -> Vec<Node> {
    bar.iter()
        .map(|e| match e {
            MenuBarEntry::Menu { title, items } => Node {
                what: What::Menu { title: title.clone() },
                then: from_entries(items),
                otherwise: Vec::new(),
            },
            MenuBarEntry::If {
                when,
                then,
                otherwise,
            } => Node {
                what: What::Group { when: when.clone() },
                then: from_bar(then),
                otherwise: from_bar(otherwise),
            },
        })
        .collect()
}

fn from_entries(items: &[MenuEntry]) -> Vec<Node> {
    items
        .iter()
        .map(|e| match e {
            MenuEntry::Item { text, tip, actions } => Node::new(What::Item {
                text: text.clone(),
                tip: tip.clone(),
                actions: actions.clone(),
            }),
            MenuEntry::Separator => Node::new(What::Line),
            MenuEntry::Submenu { title, items } => Node {
                what: What::Submenu { title: title.clone() },
                then: from_entries(items),
                otherwise: Vec::new(),
            },
            MenuEntry::If {
                when,
                then,
                otherwise,
            } => Node {
                what: What::Group { when: when.clone() },
                then: from_entries(then),
                otherwise: from_entries(otherwise),
            },
        })
        .collect()
}

pub fn to_bar(nodes: &[Node]) -> Result<Vec<MenuBarEntry>, String> {
    nodes
        .iter()
        .map(|n| {
            Ok(match &n.what {
                What::Menu { title } => MenuBarEntry::Menu {
                    title: title.clone(),
                    items: to_entries(&n.then)?,
                },
                What::Group { when } => MenuBarEntry::If {
                    when: when.clone(),
                    then: to_bar(&n.then)?,
                    otherwise: to_bar(&n.otherwise)?,
                },
                _ => return Err("only menus go on the menu bar".to_string()),
            })
        })
        .collect()
}

fn to_entries(nodes: &[Node]) -> Result<Vec<MenuEntry>, String> {
    nodes
        .iter()
        .map(|n| {
            Ok(match &n.what {
                What::Item { text, tip, actions } => MenuEntry::Item {
                    text: text.clone(),
                    tip: tip.clone(),
                    actions: actions.clone(),
                },
                What::Line => MenuEntry::Separator,
                What::Submenu { title } => MenuEntry::Submenu {
                    title: title.clone(),
                    items: to_entries(&n.then)?,
                },
                What::Group { when } => MenuEntry::If {
                    when: when.clone(),
                    then: to_entries(&n.then)?,
                    otherwise: to_entries(&n.otherwise)?,
                },
                What::Menu { .. } => return Err("a menu can't go inside a menu: use a submenu".to_string()),
            })
        })
        .collect()
}

pub fn node<'a>(nodes: &'a [Node], path: &[(bool, usize)]) -> Option<&'a Node> {
    let (&(_, i), rest) = path.split_first()?;
    let n = nodes.get(i)?;
    match rest.first() {
        None => Some(n),
        Some(&(other, _)) => node(if other { &n.otherwise } else { &n.then }, rest),
    }
}

/// The list `path`'s node is in.
fn list_of<'a>(nodes: &'a mut Vec<Node>, path: &[(bool, usize)]) -> Option<&'a mut Vec<Node>> {
    match path {
        [] | [_] => Some(nodes),
        [first, rest @ ..] => {
            let n = nodes.get_mut(first.1)?;
            let (other, _) = rest[0];
            list_of(if other { &mut n.otherwise } else { &mut n.then }, rest)
        }
    }
}

pub fn node_mut<'a>(nodes: &'a mut Vec<Node>, path: &[(bool, usize)]) -> Option<&'a mut Node> {
    let i = path.last()?.1;
    list_of(nodes, path)?.get_mut(i)
}

/// Whether the list `path`'s node is in is on the bar (holds menus)
/// rather than in a menu (holds items).
fn on_bar(nodes: &[Node], path: &[(bool, usize)]) -> bool {
    let mut bar = true;
    for k in 1..path.len() {
        if let Some(n) = node(nodes, &path[..k])
            && matches!(n.what, What::Menu { .. } | What::Submenu { .. })
        {
            bar = false;
        }
    }
    bar
}

/// Where a new entry goes, from what is chosen in the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Chosen {
    Nothing,
    Node(Path),
    /// The "Otherwise:" line of the group at this path.
    Otherwise(Path),
}

/// Puts `new` where the choice says: into a chosen menu, submenu, group
/// or otherwise (at the end), else after the chosen entry. Gives where
/// it went, or why it can't go there.
pub fn add(nodes: &mut Vec<Node>, chosen: &Chosen, new: Node) -> Result<Path, String> {
    let menu = matches!(new.what, What::Menu { .. });
    let group = matches!(new.what, What::Group { .. });
    let wrong = |bar: bool| -> Option<String> {
        if group {
            None
        } else if menu && !bar {
            Some("Menus go on the menu bar: choose a menu (or nothing), not something in one.".into())
        } else if !menu && bar {
            Some("Choose the menu it goes in first.".into())
        } else {
            None
        }
    };
    // Into a list: the then of `inside`, or its otherwise.
    let into = |nodes: &mut Vec<Node>, inside: &Path, other: bool| -> Result<Path, String> {
        let bar = match node(nodes, inside) {
            Some(n) if matches!(n.what, What::Menu { .. } | What::Submenu { .. }) => false,
            Some(_) => on_bar(nodes, inside),
            None => return Err("nothing there".into()),
        };
        if let Some(e) = wrong(bar) {
            return Err(e);
        }
        let n = node_mut(nodes, inside).ok_or("nothing there")?;
        let list = if other { &mut n.otherwise } else { &mut n.then };
        list.push(new.clone());
        let mut p = inside.clone();
        p.push((other, list.len() - 1));
        Ok(p)
    };
    match chosen {
        Chosen::Nothing => {
            if let Some(e) = wrong(true) {
                return Err(e);
            }
            nodes.push(new);
            Ok(vec![(false, nodes.len() - 1)])
        }
        Chosen::Otherwise(g) => into(nodes, g, true),
        Chosen::Node(p) => {
            let n = node(nodes, p).ok_or("nothing there")?;
            let container = n.holds();
            // A menu chosen while adding a menu: the new one goes after it.
            let after = menu && matches!(n.what, What::Menu { .. }) || group || !container;
            if !after {
                return into(nodes, p, false);
            }
            if let Some(e) = wrong(on_bar(nodes, p)) {
                return Err(e);
            }
            let at = p.last().ok_or("nothing there")?;
            let list = list_of(nodes, p).ok_or("nothing there")?;
            list.insert(at.1 + 1, new);
            let mut q = p.clone();
            if let Some(last) = q.last_mut() {
                last.1 += 1;
            }
            Ok(q)
        }
    }
}

pub fn remove(nodes: &mut Vec<Node>, path: &Path) -> Option<Node> {
    let i = path.last()?.1;
    let list = list_of(nodes, path)?;
    (i < list.len()).then(|| list.remove(i))
}

/// Moves the entry up (`by` -1) or down (1) among those beside it.
pub fn shift(nodes: &mut Vec<Node>, path: &Path, by: isize) -> Option<Path> {
    let i = path.last()?.1;
    let list = list_of(nodes, path)?;
    let j = i.checked_add_signed(by).filter(|j| *j < list.len())?;
    list.swap(i, j);
    let mut q = path.clone();
    if let Some(last) = q.last_mut() {
        last.1 = j;
    }
    Some(q)
}

fn shown(title: &str) -> String {
    // `&` marks the key letter; `&&` is a real ampersand.
    title
        .replace("&&", "\u{1}")
        .replace('&', "")
        .replace('\u{1}', "&")
}

fn when_words(when: &str) -> String {
    match condition_split(when) {
        Some((tests, any)) if !tests.is_empty() => {
            let s = condition_say(&tests, any);
            s.strip_prefix("Shown when ").unwrap_or(&s).to_string()
        }
        _ => when.to_string(),
    }
}

/// One line of the helper's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub chosen: Chosen,
    pub depth: usize,
    pub words: String,
}

/// The whole tree as indented lines; each group has an "Otherwise:"
/// line, to add what shows when its condition doesn't hold.
pub fn rows(nodes: &[Node]) -> Vec<Row> {
    let mut out = Vec::new();
    walk(nodes, &mut Vec::new(), false, 0, &mut out);
    out
}

fn walk(nodes: &[Node], at: &mut Path, other: bool, depth: usize, out: &mut Vec<Row>) {
    for (i, n) in nodes.iter().enumerate() {
        at.push((other, i));
        let words = match &n.what {
            What::Menu { title } => format!("Menu: {}", shown(title)),
            What::Submenu { title } => format!("Submenu: {}", shown(title)),
            What::Line => "(a line)".into(),
            What::Item { text, actions, .. } if actions.is_empty() => {
                format!("{}: does nothing yet", shown(text))
            }
            What::Item { text, actions, .. } => format!(
                "{}: {}",
                shown(text),
                actions
                    .iter()
                    .map(|a| {
                        let s = steps::say(a);
                        let mut c = s.chars();
                        c.next()
                            .map(|f| f.to_lowercase().chain(c).collect::<String>())
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join(", then ")
            ),
            What::Group { when } => format!("Only when {}:", when_words(when)),
        };
        out.push(Row {
            chosen: Chosen::Node(at.clone()),
            depth,
            words,
        });
        walk(&n.then, at, false, depth + 1, out);
        if matches!(n.what, What::Group { .. }) {
            out.push(Row {
                chosen: Chosen::Otherwise(at.clone()),
                depth,
                words: "Otherwise:".into(),
            });
            walk(&n.otherwise, at, true, depth + 1, out);
        }
        at.pop();
    }
}

/// A timer in words, such as "After 5 seconds: opens the screen main".
pub fn say_timer(t: &Timer) -> String {
    let when = match t.after {
        0 => "At once".to_string(),
        1 => "After 1 second".to_string(),
        n => format!("After {n} seconds"),
    };
    let what = if t.actions.is_empty() {
        "nothing".to_string()
    } else {
        t.actions
            .iter()
            .map(|a| {
                let s = steps::say(a);
                let mut c = s.chars();
                c.next()
                    .map(|f| f.to_lowercase().chain(c).collect::<String>())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(", then ")
    };
    format!("{when}: {what}")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn bar() -> Vec<MenuBarEntry> {
        crate::props::ron_value(
            r#"[
            Menu(title: "&Go", items: [
                Item(text: "&Main", actions: [Goto("main")]),
                Separator,
                Submenu(title: "Games", items: [Item(text: "Chess", actions: [])]),
            ]),
            If(when: "user.approved", then: [Menu(title: "Extras", items: [])], else: []),
        ]"#,
        )
        .unwrap()
    }

    #[test]
    fn the_bar_comes_apart_into_a_tree_and_back() {
        let b = bar();
        let t = from_bar(&b);
        assert_eq!(to_bar(&t).unwrap(), b);
        let words: Vec<String> = rows(&t)
            .iter()
            .map(|r| format!("{}{}", " ".repeat(r.depth), r.words))
            .collect();
        assert_eq!(
            words,
            [
                "Menu: Go",
                " Main: opens the screen main",
                " (a line)",
                " Submenu: Games",
                "  Chess: does nothing yet",
                "Only when the member is approved:",
                " Menu: Extras",
                "Otherwise:",
            ]
        );
    }

    #[test]
    fn new_entries_go_where_they_belong() {
        let mut t = from_bar(&bar());
        let item = || {
            Node::new(What::Item {
                text: "New".into(),
                tip: String::new(),
                actions: vec![],
            })
        };
        // Into a chosen menu, at its end.
        let p = add(&mut t, &Chosen::Node(vec![(false, 0)]), item()).unwrap();
        assert_eq!(p, vec![(false, 0), (false, 3)]);
        // After a chosen item.
        let p = add(
            &mut t,
            &Chosen::Node(vec![(false, 0), (false, 0)]),
            Node::new(What::Line),
        )
        .unwrap();
        assert_eq!(p, vec![(false, 0), (false, 1)]);
        // An item with nothing chosen, or on the bar: no.
        assert!(add(&mut t, &Chosen::Nothing, item()).is_err());
        // A menu inside a menu: no; after a menu: yes.
        let menu = || Node::new(What::Menu { title: "M".into() });
        assert!(add(&mut t, &Chosen::Node(vec![(false, 0), (false, 0)]), menu()).is_err());
        assert_eq!(
            add(&mut t, &Chosen::Node(vec![(false, 0)]), menu()).unwrap(),
            vec![(false, 1)]
        );
        // Into a group's otherwise on the bar: a menu, not an item.
        let g = vec![(false, 2)];
        assert!(add(&mut t, &Chosen::Otherwise(g.clone()), item()).is_err());
        assert_eq!(
            add(&mut t, &Chosen::Otherwise(g.clone()), menu()).unwrap(),
            vec![(false, 2), (true, 0)]
        );
        assert!(to_bar(&t).is_ok());
        // Moving and removing.
        assert_eq!(shift(&mut t, &vec![(false, 1)], -1), Some(vec![(false, 0)]));
        assert!(remove(&mut t, &vec![(false, 0)]).is_some());
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn timers_say_themselves() {
        let t = Timer {
            after: 5,
            actions: vec![Action::Goto("welcome".into())],
        };
        assert_eq!(say_timer(&t), "After 5 seconds: opens the screen welcome");
    }
}
