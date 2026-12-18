//! The plain Rust types the board and an add-on pass each other.

use std::fmt;

/// One visit to the board: a visitor with the add-on open, or about to
/// open it. A member signed in twice has two.
pub type Session = u64;

/// A member, as add-ons see them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Member {
    pub id: i64,
    pub username: String,
    /// Whether they hold the admin's powers.
    pub admin: bool,
}

/// Who is asking: a session, and the member on it (none for a guest).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Visitor {
    pub session: Session,
    pub member: Option<Member>,
}

impl Visitor {
    /// The member's username, or "guest".
    pub fn name(&self) -> &str {
        self.member.as_ref().map_or("guest", |m| m.username.as_str())
    }

    /// The member's number, if it is a member.
    pub fn id(&self) -> Option<i64> {
        self.member.as_ref().map(|m| m.id)
    }
}

/// A value for screens' placeholders and conditions: `{trivia.score}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Value {
    Text(String),
    Number(i64),
    YesNo(bool),
}

impl From<&str> for Value {
    fn from(t: &str) -> Value {
        Value::Text(t.to_string())
    }
}

impl From<String> for Value {
    fn from(t: String) -> Value {
        Value::Text(t)
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Value {
        Value::Number(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::YesNo(b)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Text(t) => f.write_str(t),
            Value::Number(n) => write!(f, "{n}"),
            Value::YesNo(b) => f.write_str(if *b { "yes" } else { "no" }),
        }
    }
}

/// What a visitor did in the add-on's window.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Input {
    /// A button with `Callback(name)` was clicked.
    Click(String),
    /// A key, as screens name keys ("Enter", "Ctrl+N", "a"), when the
    /// screen has an `AnyKey` button.
    Key(String),
}

/// What a form sent to the add-on leads to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reply {
    /// Go to the screen named.
    Goto(String),
    /// Stay, saying this.
    Say(String),
}

/// Something a member did on the board. What a letter or a chat line
/// says, and who sent a letter, are never told.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Event {
    SignIn(Member),
    SignOut(Member),
    Joined(Member),
    /// A flag of theirs was set (`on`) or cleared.
    Flag {
        member: Member,
        flag: String,
        on: bool,
    },
    /// Credits given (or taken, below zero), and the new balance.
    Credits {
        member: Member,
        change: i64,
        balance: i64,
    },
    /// A file sent to a library.
    Upload {
        member: Member,
        library: String,
        file: String,
    },
    /// A file fetched.
    Download {
        member: Member,
        file: String,
    },
    /// A forum message, in a topic.
    Post {
        member: Member,
        forum: String,
        topic: String,
    },
    /// They got a letter.
    Mail(Member),
    /// They said something in a chat room.
    Chat {
        member: Member,
        room: String,
    },
}

impl Event {
    /// The member it is about.
    pub fn member(&self) -> &Member {
        match self {
            Event::SignIn(m) | Event::SignOut(m) | Event::Joined(m) | Event::Mail(m) => m,
            Event::Flag { member, .. }
            | Event::Credits { member, .. }
            | Event::Upload { member, .. }
            | Event::Download { member, .. }
            | Event::Post { member, .. }
            | Event::Chat { member, .. } => member,
        }
    }
}

/// Name and value pairs: the add-on's settings as the admin set them, or
/// the fields of a form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fields(pub Vec<(String, String)>);

impl Fields {
    /// The value named, if there is one.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// The value named, or `default` when it is missing.
    pub fn text(&self, name: &str, default: &str) -> String {
        self.get(name).unwrap_or(default).to_string()
    }

    /// The value named as a whole number, or `default` when it is missing
    /// or not a number.
    pub fn number(&self, name: &str, default: i64) -> i64 {
        self.get(name)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default)
    }

    /// The value named as yes or no ("yes", "true", "on", "1" are yes), or
    /// `default` when it is missing.
    pub fn yes_no(&self, name: &str, default: bool) -> bool {
        match self.get(name).map(|v| v.trim().to_ascii_lowercase()) {
            Some(v) => matches!(v.as_str(), "yes" | "true" | "on" | "1"),
            None => default,
        }
    }
}

impl<K: Into<String>, V: Into<String>> FromIterator<(K, V)> for Fields {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Fields {
        Fields(iter.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
    }
}

/// The add-on's settings, as the admin set them (each one's default from
/// `addon.toml` otherwise).
pub type Settings = Fields;
