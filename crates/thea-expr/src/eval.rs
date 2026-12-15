//! Values and evaluation (expressions.md §2).
//!
//! Evaluation never loops and changes nothing. A mistake that only shows
//! at run time (a missing value compared with `<`, an overflow) is an
//! error; [`crate::Expression::holds`] turns it into `false`.

use crate::parse::{CmpOp, Expr, Node};
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
    /// Unix seconds.
    Time(i64),
    /// Seconds.
    Duration(i64),
    List(Vec<Value>),
    /// No value: unlimited, no expiry, an empty field.
    Blank,
}

impl Value {
    /// `blank` matches a missing value, empty text and an empty list.
    pub fn is_blank(&self) -> bool {
        match self {
            Value::Blank => true,
            Value::Text(t) => t.trim().is_empty(),
            Value::List(l) => l.is_empty(),
            _ => false,
        }
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}

impl From<i64> for Value {
    fn from(i: i64) -> Value {
        Value::Int(i)
    }
}

impl From<u32> for Value {
    fn from(i: u32) -> Value {
        Value::Int(i64::from(i))
    }
}

impl From<u64> for Value {
    fn from(i: u64) -> Value {
        Value::Int(i64::try_from(i).unwrap_or(i64::MAX))
    }
}

impl From<usize> for Value {
    fn from(i: usize) -> Value {
        Value::Int(i64::try_from(i).unwrap_or(i64::MAX))
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Text(s.to_string())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::Text(s)
    }
}

impl From<&String> for Value {
    fn from(s: &String) -> Value {
        Value::Text(s.clone())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(o: Option<T>) -> Value {
        o.map_or(Value::Blank, Into::into)
    }
}

/// What an expression can ask about the member.
pub trait Env {
    /// A dotted value; `Blank` when there is none.
    fn value(&self, name: &str) -> Value;
    fn flag(&self, name: &str) -> bool;
    /// `has_flag`, `online` and add-on functions.
    fn call(&self, _name: &str, _args: &[Value]) -> Option<Value> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunError {
    pub at: usize,
    pub message: String,
}

fn fail<T>(n: &Node, msg: impl Into<String>) -> Result<T, RunError> {
    Err(RunError {
        at: n.at,
        message: msg.into(),
    })
}

pub fn eval(n: &Node, env: &dyn Env) -> Result<Value, RunError> {
    Ok(match &n.expr {
        Expr::Or(parts) => {
            for p in parts {
                if truth(p, env)? {
                    return Ok(Value::Bool(true));
                }
            }
            Value::Bool(false)
        }
        Expr::And(parts) => {
            for p in parts {
                if !truth(p, env)? {
                    return Ok(Value::Bool(false));
                }
            }
            Value::Bool(true)
        }
        Expr::Not(e) => Value::Bool(!truth(e, env)?),
        Expr::Int(i) => Value::Int(*i),
        Expr::Text(t) => Value::Text(t.clone()),
        Expr::Bool(b) => Value::Bool(*b),
        Expr::Blank => Value::Blank,
        Expr::Flag(f) => Value::Bool(env.flag(f)),
        Expr::Name(name) => env.value(name),
        Expr::List(items) => Value::List(items.iter().map(|i| eval(i, env)).collect::<Result<_, _>>()?),
        Expr::Cmp(op, a, b) => {
            let (x, y) = (eval(a, env)?, eval(b, env)?);
            let r = match op {
                CmpOp::Eq => equal(&x, &y),
                CmpOp::Ne => !equal(&x, &y),
                _ => {
                    let Some(o) = order(&x, &y) else {
                        return fail(n, format!("cannot compare {x:?} with {y:?}"));
                    };
                    match op {
                        CmpOp::Lt => o == Ordering::Less,
                        CmpOp::Le => o != Ordering::Greater,
                        CmpOp::Gt => o == Ordering::Greater,
                        _ => o != Ordering::Less,
                    }
                }
            };
            Value::Bool(r)
        }
        Expr::In { item, list, negated } => {
            let x = eval(item, env)?;
            let found = match eval(list, env)? {
                Value::List(l) => l.iter().any(|v| equal(&x, v)),
                Value::Blank => false,
                other => return fail(n, format!("\"in\" needs a list, not {other:?}")),
            };
            Value::Bool(found != *negated)
        }
        Expr::Add(a, b) | Expr::Sub(a, b) => {
            let add = matches!(n.expr, Expr::Add(..));
            let (x, y) = (eval(a, env)?, eval(b, env)?);
            let r = |v: Option<i64>| {
                v.ok_or(RunError {
                    at: n.at,
                    message: "number too large".into(),
                })
            };
            match (x, y, add) {
                (Value::Int(p), Value::Int(q), true) => Value::Int(r(p.checked_add(q))?),
                (Value::Int(p), Value::Int(q), false) => Value::Int(r(p.checked_sub(q))?),
                (Value::Time(t), Value::Duration(d), true) | (Value::Duration(d), Value::Time(t), true) => {
                    Value::Time(r(t.checked_add(d))?)
                }
                (Value::Time(t), Value::Duration(d), false) => Value::Time(r(t.checked_sub(d))?),
                (Value::Duration(p), Value::Duration(q), true) => Value::Duration(r(p.checked_add(q))?),
                (Value::Duration(p), Value::Duration(q), false) => Value::Duration(r(p.checked_sub(q))?),
                (Value::Time(p), Value::Time(q), false) => Value::Duration(r(p.checked_sub(q))?),
                (Value::Blank, _, _) | (_, Value::Blank, _) => return fail(n, "no value to count with"),
                (x, y, _) => return fail(n, format!("cannot combine {x:?} and {y:?}")),
            }
        }
        Expr::Call(name, args) => {
            let args: Vec<Value> = args.iter().map(|a| eval(a, env)).collect::<Result<_, _>>()?;
            match (name.as_str(), args.as_slice()) {
                ("date", [Value::Text(s)]) => match parse_date(s) {
                    Some(t) => Value::Time(t),
                    None => return fail(n, format!("{s:?} is not a date")),
                },
                ("days", [Value::Int(d)]) => Value::Duration(scale(n, *d, 86_400)?),
                ("hours", [Value::Int(h)]) => Value::Duration(scale(n, *h, 3600)?),
                ("minutes", [Value::Int(m)]) => Value::Duration(scale(n, *m, 60)?),
                ("len", [Value::List(l)]) => Value::Int(l.len() as i64),
                ("len", [Value::Text(t)]) => Value::Int(t.chars().count() as i64),
                ("len", [Value::Blank]) => Value::Int(0),
                ("lower", [Value::Text(t)]) => Value::Text(t.to_lowercase()),
                ("contains", [Value::Text(t), Value::Text(p)]) => {
                    Value::Bool(t.to_lowercase().contains(&p.to_lowercase()))
                }
                ("starts_with", [Value::Text(t), Value::Text(p)]) => {
                    Value::Bool(t.to_lowercase().starts_with(&p.to_lowercase()))
                }
                (_, args) => match env.call(name, args) {
                    Some(v) => v,
                    None => return fail(n, format!("{name}() has no answer")),
                },
            }
        }
    })
}

fn scale(n: &Node, v: i64, by: i64) -> Result<i64, RunError> {
    v.checked_mul(by).ok_or(RunError {
        at: n.at,
        message: "number too large".into(),
    })
}

fn truth(n: &Node, env: &dyn Env) -> Result<bool, RunError> {
    match eval(n, env)? {
        Value::Bool(b) => Ok(b),
        other => fail(n, format!("{other:?} is not true or false")),
    }
}

/// Equality as the language sees it: text ignores case; `blank` matches
/// anything that has no value.
pub fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Blank, x) | (x, Value::Blank) => x.is_blank(),
        (Value::Text(x), Value::Text(y)) => x.to_lowercase() == y.to_lowercase(),
        (Value::List(x), Value::List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| equal(p, q)),
        _ => a == b,
    }
}

fn order(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Int(x), Value::Int(y))
        | (Value::Time(x), Value::Time(y))
        | (Value::Duration(x), Value::Duration(y)) => Some(x.cmp(y)),
        (Value::Text(x), Value::Text(y)) => Some(x.to_lowercase().cmp(&y.to_lowercase())),
        _ => None,
    }
}

/// `"2027-01-31"` as Unix seconds at midnight UTC.
pub fn parse_date(s: &str) -> Option<i64> {
    let mut it = s.trim().splitn(3, '-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let d: u32 = it.next()?.parse().ok()?;
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400)
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (Howard Hinnant's method).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
