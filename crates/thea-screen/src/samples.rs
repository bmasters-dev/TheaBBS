//! Sample values for the viewer and the screen builder (docs/plan-m3.md §3.2, `ISSUES.md` #18).
//!
//! Conditions are decided with them, like on a real board: a tick box for
//! each flag and true-or-false name, and an editable text for every other
//! name. With "sample values" switched on, placeholders show them too, so
//! a footer that fits on a board fits in the viewer.

use crate::placeholder::Values;
use crate::resolve::Facts;
use std::cell::RefCell;
use std::collections::BTreeMap;
use thea_expr::check::{Type, builtin};
use thea_expr::eval::parse_date;
use thea_expr::{Env, Value, format};

/// How a name is edited in the side panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A flag or a true-or-false value.
    Tick,
    Text,
}

/// Whether `name` (a flag if it has no dot) is ticked or typed.
pub fn kind(name: &str) -> Kind {
    if !name.contains('.') || builtin(name) == Some(Type::Bool) {
        Kind::Tick
    } else {
        Kind::Text
    }
}

#[derive(Debug, Default)]
pub struct Samples {
    /// Placeholders show samples rather than their names.
    pub show: bool,
    /// Flags (bare names) and true-or-false values.
    pub ticks: BTreeMap<String, bool>,
    /// Every other value, as typed; empty is `blank`.
    pub text: BTreeMap<String, String>,
    /// Placeholder names asked for while resolving, in order.
    asked: RefCell<Vec<String>>,
}

impl Samples {
    /// Makes sure `name` has an entry, with its default.
    pub fn know(&mut self, name: &str) {
        match kind(name) {
            Kind::Tick => {
                self.ticks.entry(name.to_string()).or_insert(false);
            }
            Kind::Text => {
                self.text
                    .entry(name.to_string())
                    .or_insert_with(|| default_text(name).to_string());
            }
        }
    }

    /// The placeholder names asked for since the last call.
    pub fn take_asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.borrow_mut())
    }

    fn typed(&self, name: &str) -> Value {
        let Some(t) = self.text.get(name) else {
            return Value::Blank;
        };
        let t = t.trim();
        if t.is_empty() {
            return Value::Blank;
        }
        match builtin(name) {
            Some(Type::Int) => t.parse().map_or(Value::Blank, Value::Int),
            Some(Type::Time) => parse_time(t).map_or(Value::Blank, Value::Time),
            Some(Type::List(_)) => {
                Value::List(t.split(',').map(|s| Value::Text(s.trim().to_string())).collect())
            }
            _ => Value::Text(t.to_string()),
        }
    }
}

/// `2027-01-20` or `2027-01-20 19:30`.
fn parse_time(t: &str) -> Option<i64> {
    let (date, clock) = t.split_once(' ').unwrap_or((t, "00:00"));
    let (h, m) = clock.trim().split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return None;
    }
    Some(parse_date(date)? + h * 3600 + m * 60)
}

/// Believable values, so text can be judged for length.
fn default_text(name: &str) -> &'static str {
    match name {
        "user.username" => "Ann",
        "user.real_name" => "Ann Smith",
        "user.language" => "en",
        "user.template" => "new member",
        "user.time_zone" => "UTC",
        "user.visits" => "17",
        "user.age" => "34",
        "user.balance" => "250",
        "user.last_visit_at" | "user.first_visit_at" | "user.created_at" => "2027-01-18 21:05",
        "bbs.name" => "Castle BBS",
        "bbs.admin" => "Sam",
        "bbs.join_mode" => "open",
        "bbs.users" => "128",
        "bbs.online" => "3",
        "bbs.visits_today" => "42",
        "bbs.files" => "1532",
        "bbs.messages" => "8204",
        "time.now" => "2027-01-20 19:30",
        "time.hour" => "19",
        "time.minute" => "30",
        "date.today" => "2027-01-20",
        "date.weekday" => "wed",
        "date.day" => "20",
        "date.month" => "1",
        "date.year" => "2027",
        "session.connection" => "1",
        "session.minutes_on" => "12",
        "session.time_left" => "48 min left",
        "session.address" => "192.168.1.20",
        "client.version" => "0.1.0",
        "client.os" => "linux",
        "client.window_width" => "1920",
        "client.window_height" => "1080",
        n if n.starts_with("user.left.minutes") || n.starts_with("user.allow.minutes") => "60",
        n if n.starts_with("user.left.") || n.starts_with("user.allow.") => "20",
        n if n.starts_with("user.new.") => "2",
        _ => "",
    }
}

const WEEKDAYS: [(&str, &str); 7] = [
    ("mon", "Monday"),
    ("tue", "Tuesday"),
    ("wed", "Wednesday"),
    ("thu", "Thursday"),
    ("fri", "Friday"),
    ("sat", "Saturday"),
    ("sun", "Sunday"),
];

impl Values for Samples {
    fn value(&self, name: &str, fmt: Option<&str>) -> Option<String> {
        {
            let mut asked = self.asked.borrow_mut();
            if !asked.iter().any(|a| a == name) {
                asked.push(name.to_string());
            }
        }
        if !self.show {
            return None;
        }
        let fmt = fmt.map(str::trim);
        if let Some(on) = self.ticks.get(name) {
            return Some(if *on { "yes" } else { "no" }.into());
        }
        // A name nobody typed a value for shows a believable one.
        let raw = match self.text.get(name) {
            Some(t) => t.trim().to_string(),
            None if !default_text(name).is_empty() => default_text(name).to_string(),
            None => return None,
        };
        if name == "date.weekday" {
            return Some(WEEKDAYS.iter().find(|w| w.0 == raw).map_or(raw, |w| w.1.into()));
        }
        if builtin(name) == Some(Type::Time) {
            let (date, clock) = raw.split_once(' ').unwrap_or((&raw, ""));
            let fmt = fmt.or(match name {
                "time.now" => Some("time"),
                "date.today" => Some("date"),
                _ => None,
            });
            return Some(match fmt {
                Some("date") => date.to_string(),
                Some("time") => clock.to_string(),
                Some("relative") => "2 days ago".to_string(),
                _ if raw.is_empty() => "never".to_string(),
                _ => raw.clone(),
            });
        }
        if raw.is_empty() && (name.starts_with("user.left.") || name.starts_with("user.allow.")) {
            return Some("\u{221e}".into());
        }
        Some(match fmt {
            Some(f) => format::apply(&raw, f).unwrap_or(raw),
            None => raw,
        })
    }
}

impl Env for Samples {
    fn value(&self, name: &str) -> Value {
        match self.ticks.get(name) {
            Some(on) => Value::Bool(*on),
            // A true-or-false value not ticked is false, as a flag is: not
            // blank, which `not` can't turn true (`not session.guest`).
            None if builtin(name) == Some(Type::Bool) => Value::Bool(false),
            None => self.typed(name),
        }
    }
    fn flag(&self, name: &str) -> bool {
        self.ticks.get(name).copied().unwrap_or(false)
    }
    /// Another user's flags and presence: no, in the viewer.
    fn call(&self, name: &str, _args: &[Value]) -> Option<Value> {
        matches!(name, "has_flag" | "online").then_some(Value::Bool(false))
    }
}

impl Facts for Samples {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_decide_and_fill() {
        let mut s = Samples::default();
        for n in [
            "admin",
            "session.new_member",
            "user.visits",
            "bbs.users",
            "user.last_visit_at",
            "form.error",
        ] {
            s.know(n);
        }
        assert_eq!(
            s.ticks.keys().collect::<Vec<_>>(),
            ["admin", "session.new_member"]
        );
        assert_eq!(Env::value(&s, "user.visits"), Value::Int(17));
        assert_eq!(Env::value(&s, "form.error"), Value::Blank);
        assert_eq!(
            Env::value(&s, "session.guest"),
            Value::Bool(false),
            "a true-or-false value nobody ticked is false"
        );
        assert_eq!(
            Env::value(&s, "user.last_visit_at"),
            Value::Time(parse_time("2027-01-18 21:05").unwrap_or(0))
        );
        assert_eq!(
            Values::value(&s, "user.visits", None),
            None,
            "names show until switched on"
        );
        s.show = true;
        assert_eq!(
            Values::value(&s, "bbs.users", Some("count(member)")).as_deref(),
            Some("128 members")
        );
        assert_eq!(
            Values::value(&s, "user.last_visit_at", Some("date")).as_deref(),
            Some("2027-01-18")
        );
        assert_eq!(Values::value(&s, "nobody.knows", None), None);
        assert_eq!(
            Values::value(&s, "bbs.name", None).as_deref(),
            Some("Castle BBS"),
            "a name not asked for before shows its sample"
        );
        assert_eq!(
            s.take_asked(),
            [
                "user.visits",
                "bbs.users",
                "user.last_visit_at",
                "nobody.knows",
                "bbs.name"
            ]
        );
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("1970-01-02 01:01"), Some(86_400 + 3660));
        assert_eq!(parse_time("1970-01-01"), Some(0));
        assert_eq!(parse_time("1970-01-01 24:00"), None);
    }
}
