//! The RetroBBS expression language (docs/expressions.md): conditions for
//! screens, permissions and scheduled jobs, and the formats placeholders use.
//!
//! ```
//! use retrobbs_expr::{Builtin, Expression};
//! let e = Expression::condition("user.calls > 50 or sysop", &Builtin).unwrap();
//! assert!(e.names().contains(&"user.calls".to_string()));
//! ```
//!
//! [`Expression::condition`] parses and type-checks once, when a screen is
//! loaded; [`Expression::holds`] evaluates it for one caller.

pub mod check;
pub mod eval;
pub mod format;
pub mod lex;
pub mod parse;

pub use check::{Builtin, Schema, Type};
pub use eval::{Env, RunError, Value};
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
