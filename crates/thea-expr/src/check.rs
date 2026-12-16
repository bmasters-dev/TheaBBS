//! Types, the built-in names, and checking (expressions.md §2.1, §3).

use crate::Error;
use crate::parse::{CmpOp, Expr, Node};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Bool,
    Int,
    Text,
    Time,
    Duration,
    List(Box<Type>),
    /// The literal `blank`, which compares with any value.
    Blank,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Bool => f.write_str("true or false"),
            Type::Int => f.write_str("a number"),
            Type::Text => f.write_str("text"),
            Type::Time => f.write_str("a date and time"),
            Type::Duration => f.write_str("a length of time"),
            Type::List(t) => write!(f, "a list of {t}"),
            Type::Blank => f.write_str("blank"),
        }
    }
}

/// First names an add-on may not take (expressions.md §2).
pub const RESERVED: [&str; 9] = [
    "user", "session", "client", "bbs", "time", "date", "form", "flag", "totp",
];

/// Where names and functions get their types. [`Builtin`] knows the
/// built-in names; the server can wrap it to add more (form fields, add-ons).
pub trait Schema {
    fn name(&self, name: &str) -> Option<Type>;
    /// An add-on function: argument types and result.
    fn function(&self, _name: &str) -> Option<(Vec<Type>, Type)> {
        None
    }
}

/// The built-in names plus what add-ons declare (expressions.md §2.1):
/// `trivia.score`, `trivia.rank(text)`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Declared {
    pub names: std::collections::BTreeMap<String, Type>,
    pub functions: std::collections::BTreeMap<String, (Vec<Type>, Type)>,
}

impl Declared {
    /// Whether any add-on value or function has this first name.
    pub fn has_root(&self, root: &str) -> bool {
        let under = |k: &String| k.split('.').next() == Some(root);
        self.names.keys().any(under) || self.functions.keys().any(under)
    }
}

impl Schema for Declared {
    fn name(&self, name: &str) -> Option<Type> {
        builtin(name).or_else(|| self.names.get(name).cloned())
    }
    fn function(&self, name: &str) -> Option<(Vec<Type>, Type)> {
        self.functions.get(name).cloned()
    }
}

/// The names of expressions.md §3.
#[derive(Debug, Clone, Copy, Default)]
pub struct Builtin;

const RESOURCES: [&str; 6] = [
    "minutes",
    "download_bytes",
    "download_files",
    "stream_bytes",
    "music_bytes",
    "view_files",
];
const PERIODS: [&str; 5] = ["visit", "day", "week", "month", "ever"];
/// The admin's powers, `admin.<power>` (accounts.md §4.2).
const POWERS: [&str; 7] = [
    "users", "files", "forums", "screens", "settings", "chat", "monitor",
];

impl Schema for Builtin {
    fn name(&self, name: &str) -> Option<Type> {
        builtin(name)
    }
}

pub fn builtin(name: &str) -> Option<Type> {
    use Type::*;
    let t = match name {
        "user.id"
        | "user.visits"
        | "user.age"
        | "user.days_left"
        | "user.balance"
        | "user.uploads"
        | "user.upload_bytes"
        | "user.downloads"
        | "user.download_bytes"
        | "user.ratio.bytes"
        | "user.ratio.files"
        | "user.new.mail"
        | "user.new.files"
        | "user.new.messages"
        | "user.remembered" => Int,
        "user.username"
        | "user.real_name"
        | "user.language"
        | "user.template"
        | "user.time_zone"
        | "user.location"
        | "user.about"
        | "user.remembered.list" => Text,
        "user.created_at" | "user.first_visit_at" | "user.last_visit_at" | "user.expires_at" => Time,
        "user.flags" => List(Box::new(Text)),
        "session.new_member"
        | "session.guest"
        | "session.local"
        | "session.expired"
        | "session.adult"
        | "session.out_of_time"
        | "session.new_mail"
        | "session.remembered" => Bool,
        "session.connection" | "session.minutes_on" => Int,
        "session.address" | "session.time_left" => Text,
        "client.current" => Bool,
        "client.version" | "client.os" => Text,
        "client.window_width" | "client.window_height" => Int,
        "bbs.name" | "bbs.admin" | "bbs.join_mode" => Text,
        "bbs.users" | "bbs.online" | "bbs.visits_today" | "bbs.files" | "bbs.messages" => Int,
        "bbs.admin_available" | "bbs.guests" | "bbs.hide_locked" => Bool,
        "user.approved" | "user.two_step" => Bool,
        // Only on the totp_setup screen, while two-step sign-in is being set up.
        "totp.secret" => Text,
        "time.now" | "date.today" => Time,
        "time.hour" | "time.minute" | "date.day" | "date.month" | "date.year" => Int,
        "date.weekday" => Text,
        _ => {
            let parts: Vec<&str> = name.split('.').collect();
            return match parts.as_slice() {
                ["user", "allow", r, p] if RESOURCES.contains(r) && PERIODS.contains(p) => Some(Int),
                ["user", "left", r] if RESOURCES.contains(r) => Some(Int),
                ["user", "left", "ratio_bytes" | "ratio_files"] => Some(Int),
                ["user", "ratio", "bytes" | "files"] => Some(Int),
                ["user", "left", r, p] if RESOURCES.contains(r) && PERIODS.contains(p) => Some(Int),
                ["user", "field", key] if valid_key(key) => Some(Text),
                ["user", "may", "admin", p] if POWERS.contains(p) => Some(Bool),
                // Typed by their Field where the server knows the form.
                ["form", key] if valid_key(key) => Some(Text),
                _ => None,
            };
        }
    };
    Some(t)
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 32
}

/// Built-in functions (expressions.md §2.2).
fn function(name: &str) -> Option<(Vec<Type>, Type)> {
    use Type::*;
    Some(match name {
        "date" => (vec![Text], Time),
        "days" | "hours" | "minutes" => (vec![Int], Duration),
        "lower" => (vec![Text], Text),
        "contains" | "starts_with" => (vec![Text, Text], Bool),
        "has_flag" => (vec![Text, Text], Bool),
        "online" => (vec![Text], Bool),
        _ => return None,
    })
}

/// Checks an expression and gives its type.
pub fn type_of(n: &Node, schema: &dyn Schema) -> Result<Type, Error> {
    use Type::*;
    let err = |msg: String| Err(Error::new(n.at, msg));
    match &n.expr {
        Expr::Or(parts) | Expr::And(parts) => {
            for p in parts {
                want(p, &Bool, schema, "\"and\" and \"or\" join conditions")?;
            }
            Ok(Bool)
        }
        Expr::Not(e) => {
            want(e, &Bool, schema, "\"not\" needs a condition")?;
            Ok(Bool)
        }
        Expr::Int(_) => Ok(Int),
        Expr::Text(_) => Ok(Text),
        Expr::Bool(_) => Ok(Bool),
        Expr::Blank => Ok(Blank),
        Expr::Flag(_) => Ok(Bool),
        Expr::Name(name) => match schema.name(name) {
            Some(t) => Ok(t),
            None => {
                let first = name.split('.').next().unwrap_or("");
                if RESERVED.contains(&first) {
                    err(format!("{name} is not a name TheaBBS knows"))
                } else {
                    err(format!("{name} is not known (add-on values come with add-ons)"))
                }
            }
        },
        Expr::List(items) => {
            let mut elem: Option<Type> = None;
            for i in items {
                let t = type_of(i, schema)?;
                match &elem {
                    None => elem = Some(t),
                    Some(e) if *e == t => {}
                    Some(e) => {
                        return Err(Error::new(
                            i.at,
                            format!("a list holds one kind of value: {e}, not {t}"),
                        ));
                    }
                }
            }
            Ok(List(Box::new(elem.unwrap_or(Text))))
        }
        Expr::Cmp(op, a, b) => {
            let (ta, tb) = (type_of(a, schema)?, type_of(b, schema)?);
            let ordered = !matches!(op, CmpOp::Eq | CmpOp::Ne);
            if ordered {
                if ta == tb && matches!(ta, Int | Time | Duration | Text) {
                    return Ok(Bool);
                }
                if ta == Blank || tb == Blank {
                    return err(format!(
                        "{op} cannot compare with blank: use == blank or != blank"
                    ));
                }
                return err(format!(
                    "{op} compares numbers, dates or lengths of time, not {ta} with {tb}"
                ));
            }
            if ta == tb || ta == Blank || tb == Blank {
                Ok(Bool)
            } else {
                err(format!("cannot compare {ta} with {tb}"))
            }
        }
        Expr::In { item, list, .. } => {
            let (ti, tl) = (type_of(item, schema)?, type_of(list, schema)?);
            match tl {
                List(e) if *e == ti => Ok(Bool),
                List(e) => err(format!("this list holds {e}, not {ti}")),
                other => Err(Error::new(
                    list.at,
                    format!("\"in\" needs a list after it, not {other}"),
                )),
            }
        }
        Expr::Add(a, b) | Expr::Sub(a, b) => {
            let add = matches!(n.expr, Expr::Add(..));
            match (type_of(a, schema)?, type_of(b, schema)?) {
                (Int, Int) => Ok(Int),
                (Time, Duration) => Ok(Time),
                (Duration, Duration) => Ok(Duration),
                (Duration, Time) if add => Ok(Time),
                (Time, Time) if !add => Ok(Duration),
                (x, y) => err(format!(
                    "cannot {} {y} {} {x}",
                    if add { "add" } else { "take" },
                    if add { "to" } else { "from" }
                )),
            }
        }
        Expr::Call(name, _) if name == "len" => len(n, schema),
        Expr::Call(name, args) => {
            let Some((params, result)) = function(name).or_else(|| schema.function(name)) else {
                return err(format!("{name}() is not a function TheaBBS knows"));
            };
            if args.len() != params.len() {
                return err(format!(
                    "{name}() takes {} value{}",
                    params.len(),
                    if params.len() == 1 { "" } else { "s" }
                ));
            }
            for (a, p) in args.iter().zip(&params) {
                want(a, p, schema, &format!("{name}() wants {p} here"))?;
            }
            if name == "date"
                && let Some(Expr::Text(s)) = args.first().map(|a| &a.expr)
                && crate::eval::parse_date(s).is_none()
            {
                return err(format!("{s:?} is not a date: write it as \"2027-01-31\""));
            }
            Ok(result)
        }
    }
}

/// `len` takes a list or text, which the table above cannot say.
fn len(n: &Node, schema: &dyn Schema) -> Result<Type, Error> {
    let Expr::Call(_, args) = &n.expr else {
        return Err(Error::new(n.at, "len"));
    };
    match args.as_slice() {
        [a] => match type_of(a, schema)? {
            Type::List(_) | Type::Text => Ok(Type::Int),
            t => Err(Error::new(a.at, format!("len() wants a list or text, not {t}"))),
        },
        _ => Err(Error::new(n.at, "len() takes 1 value")),
    }
}

fn want(n: &Node, t: &Type, schema: &dyn Schema, why: &str) -> Result<(), Error> {
    let got = type_of(n, schema)?;
    if got == *t || (got == Type::Blank && *t != Type::Bool) {
        Ok(())
    } else {
        Err(Error::new(n.at, format!("{why}: this is {got}")))
    }
}
