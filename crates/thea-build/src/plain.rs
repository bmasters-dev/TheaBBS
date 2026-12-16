//! A button's look, a field's kind and a condition, in plain words, for
//! the builder's helpers beside those fields (as `steps` is for what a
//! button does). Each comes apart into choices and goes back together
//! as screen format.

use crate::props;
use thea_screen::types::{FieldKind, Highlight};

/// The looks a button can take while pointed at or pressed.
pub const LOOKS: &[&str] = &[
    "Nothing",
    "Lighter (a soft glow)",
    "Darker (as if pushed in)",
    "A line round it",
    "A wash of color",
];

/// Which look `text` is, and its color for the last two; none for text
/// that isn't a look.
pub fn look_split(text: &str) -> Option<(usize, String)> {
    if text.trim().is_empty() {
        return Some((0, String::new()));
    }
    Some(match props::ron_value::<Highlight>(text).ok()? {
        Highlight::Glow => (1, String::new()),
        Highlight::Darken => (2, String::new()),
        Highlight::Outline(c) => (3, c),
        Highlight::Tint(c) => (4, c),
    })
}

/// The look as screen format.
pub fn look_text(look: usize, color: &str) -> String {
    match look {
        1 => "Glow".into(),
        2 => "Darken".into(),
        3 => format!("Outline({color:?})"),
        4 => format!("Tint({color:?})"),
        _ => String::new(),
    }
}

/// The kinds of field, in words.
pub const FIELD_KINDS: &[&str] = &[
    "A line of text",
    "Several lines of text",
    "A password",
    "A number",
    "A check box",
    "A choice from a list",
];

/// A field's kind, taken apart.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldParts {
    pub kind: usize,
    /// Most letters, for text.
    pub max: u32,
    /// Smallest and largest, for a number.
    pub low: i64,
    pub high: i64,
    /// What a choice offers.
    pub choices: Vec<String>,
}

impl Default for FieldParts {
    fn default() -> FieldParts {
        FieldParts {
            kind: 0,
            max: 40,
            low: 0,
            high: 100,
            choices: Vec::new(),
        }
    }
}

pub fn field_split(k: &FieldKind) -> FieldParts {
    let d = FieldParts::default();
    match k {
        FieldKind::Text { max } => FieldParts {
            kind: 0,
            max: *max,
            ..d
        },
        FieldKind::MultiLine { max } => FieldParts {
            kind: 1,
            max: *max,
            ..d
        },
        FieldKind::Password => FieldParts { kind: 2, ..d },
        FieldKind::Number { min, max } => FieldParts {
            kind: 3,
            low: *min,
            high: *max,
            ..d
        },
        FieldKind::Check => FieldParts { kind: 4, ..d },
        FieldKind::Choice(c) => FieldParts {
            kind: 5,
            choices: c.clone(),
            ..d
        },
    }
}

pub fn field_build(p: &FieldParts) -> Result<FieldKind, String> {
    Ok(match p.kind {
        0 => FieldKind::Text { max: p.max.max(1) },
        1 => FieldKind::MultiLine { max: p.max.max(1) },
        2 => FieldKind::Password,
        3 if p.low > p.high => return Err("the smallest is over the largest".into()),
        3 => FieldKind::Number {
            min: p.low,
            max: p.high,
        },
        4 => FieldKind::Check,
        _ => {
            let c: Vec<String> = p
                .choices
                .iter()
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            if c.is_empty() {
                return Err("give it something to choose, one a line".into());
            }
            FieldKind::Choice(c)
        }
    })
}

/// Yes-or-no facts a condition can test, with what they mean.
pub const FACTS: &[(&str, &str)] = &[
    ("user.approved", "the member is approved"),
    ("session.new_member", "it is a new member's first visit"),
    ("session.guest", "it is a visitor, not a member"),
    ("session.new_mail", "there is new mail"),
    ("session.adult", "the member is an adult"),
    ("session.out_of_time", "the member's time is up"),
    ("session.expired", "the membership has run out"),
    ("user.two_step", "the member uses two-step sign-in"),
    ("bbs.admin_available", "the admin is free to chat"),
    ("client.current", "the member's terminal is up to date"),
];

/// Values a condition can compare, with what they mean.
pub const VALUES: &[(&str, &str)] = &[
    ("user.visits", "the member's visits"),
    ("user.age", "the member's age"),
    ("user.balance", "the member's credits"),
    ("user.days_left", "days left of the membership"),
    ("user.new.mail", "new letters"),
    ("user.new.messages", "new messages"),
    ("user.new.files", "new files"),
    ("user.template", "the member's template"),
    ("time.hour", "the hour (0 to 23)"),
    ("date.weekday", "the weekday (such as Saturday)"),
    ("date.day", "the day of the month"),
    ("date.month", "the month (1 to 12)"),
    ("bbs.online", "how many are on the board"),
];

/// Comparisons, with their words.
pub const OPS: &[(&str, &str)] = &[
    ("==", "is"),
    ("!=", "is not"),
    ("<", "is under"),
    ("<=", "is at most"),
    (">", "is over"),
    (">=", "is at least"),
];

/// One test of a condition.
#[derive(Debug, Clone, PartialEq)]
pub enum Test {
    /// One of the member's flags, set (`on`) or not.
    Flag { name: String, on: bool },
    /// A yes-or-no fact, true (`on`) or not.
    Fact { name: String, on: bool },
    /// A value compared: `name op value`.
    Compare { name: String, op: usize, value: String },
}

fn meaning(name: &str, list: &[(&str, &str)]) -> String {
    list.iter()
        .find(|(n, _)| *n == name)
        .map(|(_, m)| m.to_string())
        .unwrap_or_else(|| name.to_string())
}

fn quoted_if_words(v: &str) -> String {
    let v = v.trim();
    if v.parse::<i64>().is_ok() || v.starts_with('"') || v.starts_with("date(") || v.starts_with("days(") {
        v.to_string()
    } else {
        format!("{v:?}")
    }
}

impl Test {
    fn text(&self) -> String {
        match self {
            Test::Flag { name, on } => format!("{}flag.{}", if *on { "" } else { "not " }, name.trim()),
            Test::Fact { name, on } => format!("{}{}", if *on { "" } else { "not " }, name.trim()),
            Test::Compare { name, op, value } => format!(
                "{} {} {}",
                name.trim(),
                OPS.get(*op).map(|o| o.0).unwrap_or("=="),
                quoted_if_words(value)
            ),
        }
    }

    /// In words, such as "the member's visits is over 10".
    pub fn say(&self) -> String {
        match self {
            Test::Flag { name, on: true } => format!("the member has the flag {name}"),
            Test::Flag { name, on: false } => format!("the member hasn't the flag {name}"),
            Test::Fact { name, on: true } => meaning(name, FACTS),
            Test::Fact { name, on: false } => format!("not: {}", meaning(name, FACTS)),
            Test::Compare { name, op, value } => format!(
                "{} {} {}",
                meaning(name, VALUES),
                OPS.get(*op).map(|o| o.1).unwrap_or("is"),
                value.trim().trim_matches('"')
            ),
        }
    }

    fn whole(&self) -> bool {
        match self {
            Test::Flag { name, .. } | Test::Fact { name, .. } => !name.trim().is_empty(),
            Test::Compare { name, value, .. } => !name.trim().is_empty() && !value.trim().is_empty(),
        }
    }
}

/// The tests joined: all must hold, or (`any`) one is enough. With none,
/// `true`: always shown, as it reads.
pub fn condition_text(tests: &[Test], any: bool) -> String {
    let parts: Vec<String> = tests.iter().filter(|t| t.whole()).map(Test::text).collect();
    if parts.is_empty() {
        return "true".into();
    }
    parts.join(if any { " or " } else { " and " })
}

/// In words.
pub fn condition_say(tests: &[Test], any: bool) -> String {
    let parts: Vec<String> = tests.iter().filter(|t| t.whole()).map(Test::say).collect();
    match parts.len() {
        0 => "Always shown".into(),
        _ => format!(
            "Shown when {}",
            parts.join(if any { ", or when " } else { ", and " })
        ),
    }
}

fn test_of(piece: &str) -> Option<Test> {
    let p = piece.trim();
    if p.is_empty() || p.contains('(') {
        return None;
    }
    let words: Vec<&str> = p.splitn(3, ' ').collect();
    if let [name, op, value] = words.as_slice()
        && let Some(i) = OPS.iter().position(|o| o.0 == *op)
    {
        return Some(Test::Compare {
            name: name.to_string(),
            op: i,
            value: value.trim().trim_matches('"').to_string(),
        });
    }
    let (on, name) = match p.strip_prefix("not ") {
        Some(rest) => (false, rest.trim()),
        None => (true, p),
    };
    if name.contains(' ') {
        return None;
    }
    Some(match name.strip_prefix("flag.") {
        Some(f) => Test::Flag {
            name: f.to_string(),
            on,
        },
        None if !name.contains('.') => Test::Flag {
            name: name.to_string(),
            on,
        },
        None => Test::Fact {
            name: name.to_string(),
            on,
        },
    })
}

/// Takes a condition apart into tests, if it is one the helper can show:
/// plain tests all joined by `and`, or all by `or`.
pub fn condition_split(text: &str) -> Option<(Vec<Test>, bool)> {
    let t = text.trim();
    if t.is_empty() || t == "true" {
        return Some((Vec::new(), false));
    }
    let (ands, ors) = (t.contains(" and "), t.contains(" or "));
    if ands && ors {
        return None;
    }
    let pieces: Vec<&str> = t.split(if ors { " or " } else { " and " }).collect();
    let tests: Option<Vec<Test>> = pieces.into_iter().map(test_of).collect();
    Some((tests?, ors))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn looks_come_apart_and_back() {
        for t in [
            "",
            "Glow",
            "Darken",
            "Outline(\"#ffffff\")",
            "Tint(\"#ffd70060\")",
        ] {
            let (i, c) = look_split(t).unwrap();
            assert_eq!(look_text(i, &c), t);
        }
        assert_eq!(look_split("Sparkle"), None);
    }

    #[test]
    fn field_kinds_come_apart_and_back() {
        for k in [
            FieldKind::Text { max: 60 },
            FieldKind::MultiLine { max: 500 },
            FieldKind::Password,
            FieldKind::Number { min: 1, max: 9 },
            FieldKind::Check,
            FieldKind::Choice(vec!["Red".into(), "Blue".into()]),
        ] {
            assert_eq!(field_build(&field_split(&k)).unwrap(), k);
        }
        let empty = FieldParts {
            kind: 5,
            ..FieldParts::default()
        };
        assert!(field_build(&empty).is_err());
    }

    #[test]
    fn conditions_come_apart_into_tests_and_read_in_words() {
        let text = "user.approved and not flag.games and user.visits > 10 and date.weekday == \"Saturday\"";
        let (tests, any) = condition_split(text).unwrap();
        assert!(!any);
        assert_eq!(condition_text(&tests, any), text);
        assert!(props::check_condition(text).is_ok());
        assert_eq!(
            condition_say(&tests, any),
            "Shown when the member is approved, and the member hasn't the flag games, and the \
             member's visits is over 10, and the weekday (such as Saturday) is Saturday"
        );
        // A bare name is a flag; or joins.
        let (tests, any) = condition_split("games or session.guest").unwrap();
        assert!(any);
        assert_eq!(condition_text(&tests, any), "flag.games or session.guest");
        // No tests: always shown, which a group's condition can say.
        assert_eq!(condition_text(&[], false), "true");
        assert!(props::check_condition("true").is_ok());
        assert_eq!(condition_split("true"), Some((Vec::new(), false)));
        // Mixed, or with brackets: not for the helper.
        assert_eq!(condition_split("a and b or c"), None);
        assert_eq!(condition_split("(a or b) and c"), None);
    }
}
