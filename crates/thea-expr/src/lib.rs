//! The TheaBBS expression language (docs/expressions.md): conditions for
//! screens, permissions and scheduled jobs, and the formats placeholders use.
//!
//! ```
//! use thea_expr::{Builtin, Expression};
//! let e = Expression::condition("user.visits > 50 or admin", &Builtin).unwrap();
//! assert!(e.names().contains(&"user.visits".to_string()));
//! ```
//!
//! Add-ons' names come in through [`Declared`]; [`Expression::calls`]
//! finds their function calls, innermost first, to ask for the answers
//! before evaluating:
//!
//! ```
//! use thea_expr::{Declared, Expression, Type};
//! let mut d = Declared::default();
//! d.functions.insert("trivia.rank".into(), (vec![Type::Text], Type::Int));
//! let e = Expression::condition("trivia.rank(user.username) < 3", &d).unwrap();
//! assert_eq!(e.calls()[0].0, "trivia.rank");
//! assert!(Expression::condition("trivia.rank(1) < 3", &d).is_err());
//! ```
//!
//! [`Expression::condition`] parses and type-checks once, when a screen is
//! loaded; [`Expression::holds`] evaluates it for one member.

pub mod check;
pub mod eval;
pub mod format;
pub mod lex;
pub mod names;
pub mod parse;

pub use check::{Builtin, Declared, Schema, Type};
pub use eval::{Env, RunError, Value};
pub use names::{modern, modern_flag};
pub use parse::{Expr, Node};

use std::fmt;

/// Longest expression accepted, in bytes.
pub const MAX_LEN: usize = 2000;

/// A mistake in an expression, with where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Byte offset in the expression.
    pub at: usize,
    pub message: String,
}

impl Error {
    pub fn new(at: usize, message: impl Into<String>) -> Error {
        Error {
            at,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at character {}: {}", self.at + 1, self.message)
    }
}

impl std::error::Error for Error {}

/// A parsed and checked expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub tree: Node,
    pub ty: Type,
}

impl Expression {
    /// Parses and checks a value of any type.
    pub fn value(src: &str, schema: &dyn Schema) -> Result<Expression, Error> {
        let tree = parse::parse(src)?;
        let ty = check::type_of(&tree, schema)?;
        Ok(Expression { tree, ty })
    }

    /// Parses and checks a condition: it must be true or false.
    pub fn condition(src: &str, schema: &dyn Schema) -> Result<Expression, Error> {
        let e = Expression::value(src, schema)?;
        if e.ty != Type::Bool {
            return Err(Error::new(
                0,
                format!("a condition must be true or false, and this is {}", e.ty),
            ));
        }
        Ok(e)
    }

    pub fn eval(&self, env: &dyn Env) -> Result<Value, RunError> {
        eval::eval(&self.tree, env)
    }

    /// Evaluates a condition; a run-time mistake counts as false, and is
    /// given back for the log.
    pub fn holds(&self, env: &dyn Env) -> (bool, Option<RunError>) {
        match self.eval(env) {
            Ok(Value::Bool(b)) => (b, None),
            Ok(other) => (
                false,
                Some(RunError {
                    at: 0,
                    message: format!("{other:?} is not true or false"),
                }),
            ),
            Err(e) => (false, Some(e)),
        }
    }

    /// Every dotted value name used, in first-use order.
    pub fn names(&self) -> Vec<String> {
        self.tree.names()
    }

    /// Every flag used, in first-use order.
    pub fn flags(&self) -> Vec<String> {
        self.tree.flags()
    }

    /// Every call of a dotted (add-on) function: its name and arguments,
    /// innermost first.
    pub fn calls(&self) -> Vec<(String, Vec<Node>)> {
        let mut out = Vec::new();
        walk_after(&self.tree, &mut |n| {
            if let Expr::Call(name, args) = &n.expr
                && name.contains('.')
            {
                out.push((name.clone(), args.clone()));
            }
        });
        out
    }
}

/// Visits every connection, children before their parent.
fn walk_after(n: &Node, f: &mut dyn FnMut(&Node)) {
    match &n.expr {
        Expr::Or(p) | Expr::And(p) | Expr::List(p) | Expr::Call(_, p) => {
            p.iter().for_each(|c| walk_after(c, f))
        }
        Expr::Not(e) => walk_after(e, f),
        Expr::Cmp(_, a, b) | Expr::Add(a, b) | Expr::Sub(a, b) => {
            walk_after(a, f);
            walk_after(b, f);
        }
        Expr::In { item, list, .. } => {
            walk_after(item, f);
            walk_after(list, f);
        }
        _ => {}
    }
    f(n);
}

impl Node {
    /// Every dotted value name used, in first-use order.
    pub fn names(&self) -> Vec<String> {
        self.collect(|e| match e {
            Expr::Name(n) => Some(n),
            _ => None,
        })
    }

    /// Every flag used, in first-use order.
    pub fn flags(&self) -> Vec<String> {
        self.collect(|e| match e {
            Expr::Flag(n) => Some(n),
            _ => None,
        })
    }

    fn collect(&self, pick: impl Fn(&Expr) -> Option<&String>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        walk(self, &mut |e| {
            if let Some(n) = pick(e)
                && !out.contains(n)
            {
                out.push(n.clone());
            }
        });
        out
    }
}

fn walk(n: &Node, f: &mut dyn FnMut(&Expr)) {
    f(&n.expr);
    match &n.expr {
        Expr::Or(p) | Expr::And(p) | Expr::List(p) | Expr::Call(_, p) => p.iter().for_each(|c| walk(c, f)),
        Expr::Not(e) => walk(e, f),
        Expr::Cmp(_, a, b) | Expr::Add(a, b) | Expr::Sub(a, b) => {
            walk(a, f);
            walk(b, f);
        }
        Expr::In { item, list, .. } => {
            walk(item, f);
            walk(list, f);
        }
        _ => {}
    }
}
