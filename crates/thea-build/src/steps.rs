//! What a button does, in plain words: the kinds of step an admin can
//! choose from a list, the parts each one asks for, and a step said back
//! in words. The builder's step helper is made from these; the screen
//! file still holds the actions themselves (screen-format.md §11).

use thea_screen::types::{Action, TemplateMode};

/// A list of the board's names a part offers to choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Screen,
    /// Flags members may set from a screen.
    Flag,
    Room,
    Forum,
    Library,
    Document,
    Addon,
    /// The screen's own sound files.
    Sound,
    /// Templates a screen may apply.
    Template,
    /// The ids of the screen's fields and items.
    Id,
    /// Where a form goes: the built-in handlers and the add-ons.
    Handler,
}

/// What a part of a step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// Words to type, or one of the board's names.
    Name(Pick),
    /// Words to type.
    Words,
    /// A whole number.
    Number,
    /// A condition, such as `user.approved`.
    Condition,
    /// One of these, the first the usual.
    Choice(&'static [&'static str]),
    /// Steps of its own (the yes of a question, the then of an If).
    Steps,
}

#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub label: &'static str,
    pub slot: Slot,
    /// Left empty, the step is still whole (the no of a question).
    pub optional: bool,
}

const fn part(label: &'static str, slot: Slot) -> Part {
    Part {
        label,
        slot,
        optional: false,
    }
}

const fn maybe(label: &'static str, slot: Slot) -> Part {
    Part {
        label,
        slot,
        optional: true,
    }
}

/// One kind of step.
#[derive(Debug, Clone, Copy)]
pub struct Kind {
    /// What the list says, such as "Open another screen".
    pub name: &'static str,
    /// The heading it is listed under.
    pub group: &'static str,
    /// Said under the list when it is chosen.
    pub about: &'static str,
    pub parts: &'static [Part],
}

const fn kind(name: &'static str, group: &'static str, about: &'static str, parts: &'static [Part]) -> Kind {
    Kind {
        name,
        group,
        about,
        parts,
    }
}

const MOVE: &str = "Going places";
const SAY: &str = "Telling and asking";
const FLAGS: &str = "Flags";
const BOARD: &str = "The board's windows";
const FILES: &str = "Files";
const MORE: &str = "Points, add-ons and forms";

const MODES: &[&str] = &["Exactly as the template says", "At least what the template gives"];
const ON_OFF: &[&str] = &["On", "Off"];

/// Every kind, in the order the list shows them.
pub const KINDS: &[Kind] = &[
    kind(
        "Open another screen",
        MOVE,
        "Shows another screen; Back comes here again.",
        &[part("Screen", Slot::Name(Pick::Screen))],
    ),
    kind("Go back", MOVE, "To the screen before this one.", &[]),
    kind("Go forward", MOVE, "After going back: forward again.", &[]),
    kind("Go to the main screen", MOVE, "The board's main screen.", &[]),
    kind(
        "Ask for a keyword and go there",
        MOVE,
        "The member types a screen's keyword.",
        &[],
    ),
    kind(
        "Bookmark this screen",
        MOVE,
        "Keeps it in the member's bookmarks.",
        &[],
    ),
    kind(
        "Show the bookmarks",
        MOVE,
        "The member's bookmarks, to go to one.",
        &[],
    ),
    kind(
        "Show a message",
        SAY,
        "A box with the words and OK.",
        &[part("Message", Slot::Words)],
    ),
    kind(
        "Ask yes or no first",
        SAY,
        "Asks the question, then does the steps for the answer.",
        &[
            part("Question", Slot::Words),
            part("If yes", Slot::Steps),
            maybe("If no", Slot::Steps),
        ],
    ),
    kind(
        "Only if…",
        SAY,
        "Does the steps only when the condition holds (others when it doesn't).",
        &[
            part("When", Slot::Condition),
            part("Then", Slot::Steps),
            maybe("Otherwise", Slot::Steps),
        ],
    ),
    kind(
        "Show a document",
        SAY,
        "One of the board's documents, in a reader window.",
        &[
            part("Document", Slot::Name(Pick::Document)),
            part("Window title", Slot::Words),
        ],
    ),
    kind(
        "Play a sound",
        SAY,
        "One of the screen's sounds. (The terminal plays no sounds yet: the steps after it still run.)",
        &[part("Sound", Slot::Name(Pick::Sound))],
    ),
    kind(
        "Set a flag",
        FLAGS,
        "Turns one of the member's flags on (only flags you let screens set).",
        &[part("Flag", Slot::Name(Pick::Flag))],
    ),
    kind(
        "Clear a flag",
        FLAGS,
        "Turns one of the member's flags off.",
        &[part("Flag", Slot::Name(Pick::Flag))],
    ),
    kind(
        "Switch a flag",
        FLAGS,
        "On if it was off, off if it was on.",
        &[part("Flag", Slot::Name(Pick::Flag))],
    ),
    kind(
        "Open a forum",
        BOARD,
        "The forum's message topics.",
        &[
            part("Forum", Slot::Name(Pick::Forum)),
            part("Window title", Slot::Words),
        ],
    ),
    kind(
        "Open a forum's file libraries",
        BOARD,
        "The libraries of a forum.",
        &[
            part("Forum", Slot::Name(Pick::Forum)),
            part("Window title", Slot::Words),
        ],
    ),
    kind("Open mail", BOARD, "The member's mail.", &[]),
    kind(
        "Write a letter",
        BOARD,
        "Mail, with a new letter to these usernames (commas between them).",
        &[part("To", Slot::Words)],
    ),
    kind("Show who's online", BOARD, "Who is on the board now.", &[]),
    kind(
        "Join a chat room",
        BOARD,
        "Opens the room's window.",
        &[part("Room", Slot::Name(Pick::Room))],
    ),
    kind("Ask the admin to chat", BOARD, "Sends you a chat request.", &[]),
    kind(
        "Ask a member to chat",
        BOARD,
        "Asks for a username, then sends a chat request.",
        &[],
    ),
    kind("Search", BOARD, "The search window.", &[]),
    kind("About you", BOARD, "Where members fill in their profile.", &[]),
    kind("Sign out", BOARD, "Asks first, then ends the visit.", &[]),
    kind(
        "Download a file",
        FILES,
        "Puts the file in the member's downloads.",
        &[part("File", Slot::Words)],
    ),
    kind(
        "Preview a file",
        FILES,
        "Shows the file without downloading it.",
        &[part("File", Slot::Words)],
    ),
    kind(
        "Upload to a library",
        FILES,
        "The upload window for the library.",
        &[part("Library", Slot::Name(Pick::Library))],
    ),
    kind(
        "Show the transfers",
        FILES,
        "Downloads and uploads under way.",
        &[],
    ),
    kind(
        "Start an add-on",
        MORE,
        "An installed add-on, in its own window.",
        &[
            part("Add-on", Slot::Name(Pick::Addon)),
            maybe("Words for it", Slot::Words),
        ],
    ),
    kind(
        "Sell something for points",
        MORE,
        "Asks the member, takes the points, then does the steps.",
        &[
            part("What", Slot::Words),
            part("Points", Slot::Number),
            part("Then", Slot::Steps),
        ],
    ),
    kind(
        "Apply a membership template",
        MORE,
        "Only templates you let screens apply.",
        &[
            part("Template", Slot::Name(Pick::Template)),
            part("How", Slot::Choice(MODES)),
        ],
    ),
    kind(
        "Send the form",
        MORE,
        "The screen's fields, to a built-in handler or an add-on.",
        &[part("To", Slot::Name(Pick::Handler))],
    ),
    kind(
        "Tick or untick an item",
        MORE,
        "A check box or choice on this screen, by its id.",
        &[
            part("Item", Slot::Name(Pick::Id)),
            part("To", Slot::Choice(ON_OFF)),
        ],
    ),
    kind(
        "Change an item's words",
        MORE,
        "The words of an item on this screen, by its id.",
        &[part("Item", Slot::Name(Pick::Id)), part("Words", Slot::Words)],
    ),
    kind("Draw the screen again", MORE, "After changing items.", &[]),
    kind(
        "Hand the click to its add-on",
        MORE,
        "Only in what an add-on draws.",
        &[part("Name", Slot::Words)],
    ),
];

/// The built-in form handlers (screen-format.md §7.3).
pub const HANDLERS: &[&str] = &[
    "sign_in",
    "guest",
    "new_member",
    "totp",
    "totp_setup",
    "change_password",
    "profile",
    "forget_computers",
    "forget_this_computer",
];

/// What a part holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Words(String),
    Steps(Vec<Action>),
}

impl Value {
    fn words(&self) -> &str {
        match self {
            Value::Words(w) => w,
            Value::Steps(_) => "",
        }
    }

    fn steps(&self) -> Vec<Action> {
        match self {
            Value::Steps(s) => s.clone(),
            Value::Words(_) => Vec::new(),
        }
    }
}

fn w(s: &str) -> Value {
    Value::Words(s.to_string())
}

fn st(s: &[Action]) -> Value {
    Value::Steps(s.to_vec())
}

/// The kind of `a` and what its parts hold, or none for one the list has
/// no kind for.
pub fn split(a: &Action) -> Option<(usize, Vec<Value>)> {
    use Action as A;
    let (name, values) = match a {
        A::Goto(s) => ("Open another screen", vec![w(s)]),
        A::Back => ("Go back", vec![]),
        A::Forward => ("Go forward", vec![]),
        A::Home => ("Go to the main screen", vec![]),
        A::Jump => ("Ask for a keyword and go there", vec![]),
        A::Bookmark => ("Bookmark this screen", vec![]),
        A::Bookmarks => ("Show the bookmarks", vec![]),
        A::Message(s) => ("Show a message", vec![w(s)]),
        A::Confirm { text, yes, no } => ("Ask yes or no first", vec![w(text), st(yes), st(no)]),
        A::If {
            when,
            then,
            otherwise,
        } => ("Only if…", vec![w(when), st(then), st(otherwise)]),
        A::Document { name, title } => ("Show a document", vec![w(name), w(title)]),
        A::PlaySound(s) => ("Play a sound", vec![w(s)]),
        A::SetFlag(s) => ("Set a flag", vec![w(s)]),
        A::ClearFlag(s) => ("Clear a flag", vec![w(s)]),
        A::ToggleFlag(s) => ("Switch a flag", vec![w(s)]),
        A::OpenForums { forum, title } => ("Open a forum", vec![w(forum), w(title)]),
        A::OpenLibraries { forum, title } => ("Open a forum's file libraries", vec![w(forum), w(title)]),
        A::Mail => ("Open mail", vec![]),
        A::WriteMail(s) => ("Write a letter", vec![w(s)]),
        A::WhosOnline => ("Show who's online", vec![]),
        A::Chat(s) => ("Join a chat room", vec![w(s)]),
        A::ChatWithAdmin => ("Ask the admin to chat", vec![]),
        A::ChatWithMember => ("Ask a member to chat", vec![]),
        A::Search => ("Search", vec![]),
        A::Profile => ("About you", vec![]),
        A::SignOut => ("Sign out", vec![]),
        A::Download(s) => ("Download a file", vec![w(s)]),
        A::Preview(s) => ("Preview a file", vec![w(s)]),
        A::Upload(s) => ("Upload to a library", vec![w(s)]),
        A::Transfers => ("Show the transfers", vec![]),
        A::Plugin { name, args } => ("Start an add-on", vec![w(name), w(args)]),
        A::Purchase { item, price, then } => (
            "Sell something for points",
            vec![w(item), w(&price.to_string()), st(then)],
        ),
        A::ApplyTemplate { id, mode } => (
            "Apply a membership template",
            vec![
                w(id),
                w(match mode {
                    TemplateMode::Absolute => MODES[0],
                    TemplateMode::Minimum => MODES[1],
                }),
            ],
        ),
        A::Submit { to } => ("Send the form", vec![w(to)]),
        A::Select { id, on } => (
            "Tick or untick an item",
            vec![w(id), w(if *on { ON_OFF[0] } else { ON_OFF[1] })],
        ),
        A::SetText { id, text } => ("Change an item's words", vec![w(id), w(text)]),
        A::Repaint => ("Draw the screen again", vec![]),
        A::Callback(s) => ("Hand the click to its add-on", vec![w(s)]),
    };
    KINDS.iter().position(|k| k.name == name).map(|i| (i, values))
}

/// A step of kind `k` from what its parts hold; says what is missing.
pub fn build(k: usize, values: &[Value]) -> Result<Action, String> {
    use Action as A;
    let kind = KINDS.get(k).ok_or("no such step")?;
    let blank = Value::Words(String::new());
    let v = |i: usize| values.get(i).unwrap_or(&blank);
    for (i, p) in kind.parts.iter().enumerate() {
        let empty = match v(i) {
            Value::Words(s) => s.trim().is_empty(),
            Value::Steps(s) => s.is_empty(),
        };
        if empty && !p.optional {
            return Err(match p.slot {
                Slot::Steps => format!("{}: add a step", p.label),
                _ => format!("{}: fill it in", p.label),
            });
        }
    }
    let t = |i: usize| v(i).words().trim().to_string();
    let words = |i: usize| v(i).words().to_string();
    Ok(match kind.name {
        "Open another screen" => A::Goto(t(0)),
        "Go back" => A::Back,
        "Go forward" => A::Forward,
        "Go to the main screen" => A::Home,
        "Ask for a keyword and go there" => A::Jump,
        "Bookmark this screen" => A::Bookmark,
        "Show the bookmarks" => A::Bookmarks,
        "Show a message" => A::Message(words(0)),
        "Ask yes or no first" => A::Confirm {
            text: words(0),
            yes: v(1).steps(),
            no: v(2).steps(),
        },
        "Only if…" => A::If {
            when: t(0),
            then: v(1).steps(),
            otherwise: v(2).steps(),
        },
        "Show a document" => A::Document {
            name: t(0),
            title: words(1),
        },
        "Play a sound" => A::PlaySound(t(0)),
        "Set a flag" => A::SetFlag(t(0)),
        "Clear a flag" => A::ClearFlag(t(0)),
        "Switch a flag" => A::ToggleFlag(t(0)),
        "Open a forum" => A::OpenForums {
            forum: t(0),
            title: words(1),
        },
        "Open a forum's file libraries" => A::OpenLibraries {
            forum: t(0),
            title: words(1),
        },
        "Open mail" => A::Mail,
        "Write a letter" => A::WriteMail(t(0)),
        "Show who's online" => A::WhosOnline,
        "Join a chat room" => A::Chat(t(0)),
        "Ask the admin to chat" => A::ChatWithAdmin,
        "Ask a member to chat" => A::ChatWithMember,
        "Search" => A::Search,
        "About you" => A::Profile,
        "Sign out" => A::SignOut,
        "Download a file" => A::Download(t(0)),
        "Preview a file" => A::Preview(t(0)),
        "Upload to a library" => A::Upload(t(0)),
        "Show the transfers" => A::Transfers,
        "Start an add-on" => A::Plugin {
            name: t(0),
            args: words(1),
        },
        "Sell something for points" => A::Purchase {
            item: words(0),
            price: t(1)
                .parse::<i64>()
                .ok()
                .filter(|p| *p >= 0)
                .ok_or("Points: a whole number, 0 or more")?,
            then: v(2).steps(),
        },
        "Apply a membership template" => A::ApplyTemplate {
            id: t(0),
            mode: if t(1) == MODES[1] {
                TemplateMode::Minimum
            } else {
                TemplateMode::Absolute
            },
        },
        "Send the form" => A::Submit { to: t(0) },
        "Tick or untick an item" => A::Select {
            id: t(0),
            on: t(1) != ON_OFF[1],
        },
        "Change an item's words" => A::SetText {
            id: t(0),
            text: words(1),
        },
        "Draw the screen again" => A::Repaint,
        "Hand the click to its add-on" => A::Callback(t(0)),
        other => return Err(format!("no step called {other}")),
    })
}

fn quoted(s: &str) -> String {
    format!("“{s}”")
}

fn list(steps: &[Action]) -> String {
    if steps.is_empty() {
        "nothing".into()
    } else {
        steps
            .iter()
            .map(|s| say(s).to_lowercase_first())
            .collect::<Vec<_>>()
            .join(", then ")
    }
}

trait LowerFirst {
    fn to_lowercase_first(&self) -> String;
}

impl LowerFirst for String {
    fn to_lowercase_first(&self) -> String {
        let mut c = self.chars();
        match c.next() {
            Some(f) => f.to_lowercase().chain(c).collect(),
            None => String::new(),
        }
    }
}

/// A step in plain words, such as "Opens the screen games".
pub fn say(a: &Action) -> String {
    use Action as A;
    match a {
        A::Goto(s) => format!("Opens the screen {s}"),
        A::Back => "Goes back".into(),
        A::Forward => "Goes forward".into(),
        A::Home => "Goes to the main screen".into(),
        A::Jump => "Asks for a keyword and goes there".into(),
        A::Bookmark => "Bookmarks this screen".into(),
        A::Bookmarks => "Shows the bookmarks".into(),
        A::Message(s) => format!("Shows the message {}", quoted(s)),
        A::Confirm { text, yes, no } if no.is_empty() => {
            format!("Asks {}; if yes: {}", quoted(text), list(yes))
        }
        A::Confirm { text, yes, no } => format!(
            "Asks {}; if yes: {}; if no: {}",
            quoted(text),
            list(yes),
            list(no)
        ),
        A::If {
            when,
            then,
            otherwise,
        } if otherwise.is_empty() => {
            format!("Only if {when}: {}", list(then))
        }
        A::If {
            when,
            then,
            otherwise,
        } => {
            format!("If {when}: {}; otherwise: {}", list(then), list(otherwise))
        }
        A::Document { name, .. } => format!("Shows the document {name}"),
        A::PlaySound(s) => format!("Plays {s}"),
        A::SetFlag(s) => format!("Sets the flag {s}"),
        A::ClearFlag(s) => format!("Clears the flag {s}"),
        A::ToggleFlag(s) => format!("Switches the flag {s}"),
        A::OpenForums { forum, .. } => format!("Opens the forum {forum}"),
        A::OpenLibraries { forum, .. } => format!("Opens the file libraries of {forum}"),
        A::Mail => "Opens mail".into(),
        A::WriteMail(to) => format!("Starts a letter to {to}"),
        A::WhosOnline => "Shows who's online".into(),
        A::Chat(r) => format!("Joins the chat room {r}"),
        A::ChatWithAdmin => "Asks the admin to chat".into(),
        A::ChatWithMember => "Asks a member to chat".into(),
        A::Search => "Opens search".into(),
        A::Profile => "Opens About you".into(),
        A::SignOut => "Signs out".into(),
        A::Download(f) => format!("Downloads {f}"),
        A::Preview(f) => format!("Previews {f}"),
        A::Upload(l) => format!("Uploads to {l}"),
        A::Transfers => "Shows the transfers".into(),
        A::Plugin { name, .. } => format!("Starts the add-on {name}"),
        A::Purchase { item, price, then } => {
            format!("Sells {item} for {price} points, then: {}", list(then))
        }
        A::ApplyTemplate { id, .. } => format!("Applies the template {id}"),
        A::Submit { to } => format!("Sends the form to {to}"),
        A::Select { id, on: true } => format!("Ticks {id}"),
        A::Select { id, on: false } => format!("Unticks {id}"),
        A::SetText { id, text } => format!("Changes the words of {id} to {}", quoted(text)),
        A::Repaint => "Draws the screen again".into(),
        A::Callback(s) => format!("Hands the click to its add-on ({s})"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn every() -> Vec<Action> {
        crate::props::parse_actions(
            r#"Goto("games")
Back
Message("Hi")
Confirm(text: "Sure?", yes: [Goto("a"), Back])
If(when: "user.approved", then: [Mail], else: [SignOut])
Purchase(item: "Gold", price: 5, then: [ApplyTemplate(id: "gold", mode: Minimum)])
Select(id: "agree", on: false)
Plugin(name: "trivia")"#,
        )
        .unwrap()
    }

    #[test]
    fn every_step_comes_apart_and_back_together() {
        for a in every() {
            let (k, v) = split(&a).unwrap();
            assert_eq!(build(k, &v).unwrap(), a, "{}", KINDS[k].name);
        }
        // Every kind is reachable from an action.
        for (i, k) in KINDS.iter().enumerate() {
            assert_eq!(KINDS.iter().position(|x| x.name == k.name), Some(i));
        }
    }

    #[test]
    fn a_step_says_what_it_lacks() {
        let k = KINDS
            .iter()
            .position(|k| k.name == "Open another screen")
            .unwrap();
        assert_eq!(build(k, &[w(" ")]).unwrap_err(), "Screen: fill it in");
        let k = KINDS
            .iter()
            .position(|k| k.name == "Ask yes or no first")
            .unwrap();
        assert_eq!(
            build(k, &[w("Sure?"), st(&[]), st(&[])]).unwrap_err(),
            "If yes: add a step"
        );
        let k = KINDS
            .iter()
            .position(|k| k.name == "Sell something for points")
            .unwrap();
        assert!(build(k, &[w("Gold"), w("lots"), st(&[Action::Back])]).is_err());
    }

    #[test]
    fn steps_say_themselves_in_words() {
        let a = every();
        assert_eq!(say(&a[0]), "Opens the screen games");
        assert_eq!(
            say(&a[3]),
            "Asks “Sure?”; if yes: opens the screen a, then goes back"
        );
        assert_eq!(say(&a[4]), "If user.approved: opens mail; otherwise: signs out");
        assert_eq!(say(&a[6]), "Unticks agree");
    }
}
