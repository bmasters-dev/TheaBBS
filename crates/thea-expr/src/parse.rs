//! The syntax tree and the parser (expressions.md §2).

use crate::Error;
use crate::lex::{Tok, Token, lex};
use std::fmt;

/// Deepest nesting allowed.
pub const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Or(Vec<Node>),
    And(Vec<Node>),
    Not(Box<Node>),
    Cmp(CmpOp, Box<Node>, Box<Node>),
    In {
        item: Box<Node>,
        list: Box<Node>,
        negated: bool,
    },
    Add(Box<Node>, Box<Node>),
    Sub(Box<Node>, Box<Node>),
    Int(i64),
    Text(String),
    Bool(bool),
    Blank,
    List(Vec<Node>),
    /// A flag: a bare name, or `flag.<name>`.
    Flag(String),
    /// A dotted value name such as `user.visits`.
    Name(String),
    Call(String, Vec<Node>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub expr: Expr,
    /// Byte offset where it starts.
    pub at: usize,
}

pub fn parse(src: &str) -> Result<Node, Error> {
    if src.len() > crate::MAX_LEN {
        return Err(Error::new(
            0,
            format!("longer than {} characters", crate::MAX_LEN),
        ));
    }
    let tokens = lex(src)?;
    if tokens.is_empty() {
        return Err(Error::new(0, "empty"));
    }
    let mut p = Parser {
        t: tokens,
        i: 0,
        depth: 0,
        end: src.len(),
    };
    let e = p.or()?;
    if let Some(t) = p.t.get(p.i) {
        return Err(Error::new(
            t.at,
            "unexpected text after the end (missing \"and\" or \"or\"?)",
        ));
    }
    Ok(e)
}

struct Parser {
    t: Vec<Token>,
    i: usize,
    depth: usize,
    end: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i).map(|t| &t.tok)
    }

    fn at(&self) -> usize {
        self.t.get(self.i).map_or(self.end, |t| t.at)
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        if self.peek() == Some(tok) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, tok: &Tok, what: &str) -> Result<(), Error> {
        if self.eat(tok) {
            Ok(())
        } else {
            Err(Error::new(self.at(), format!("expected {what}")))
        }
    }

    fn deeper(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::new(self.at(), "nested too deeply"));
        }
        Ok(())
    }

    fn or(&mut self) -> Result<Node, Error> {
        self.deeper()?;
        let at = self.at();
        let mut parts = vec![self.and()?];
        while self.eat(&Tok::Or) {
            parts.push(self.and()?);
        }
        self.depth -= 1;
        Ok(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Node {
                expr: Expr::Or(parts),
                at,
            }
        })
    }

    fn and(&mut self) -> Result<Node, Error> {
        let at = self.at();
        let mut parts = vec![self.not()?];
        while self.eat(&Tok::And) {
            parts.push(self.not()?);
        }
        Ok(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Node {
                expr: Expr::And(parts),
                at,
            }
        })
    }

    fn not(&mut self) -> Result<Node, Error> {
        let at = self.at();
        if self.eat(&Tok::Not) {
            self.deeper()?;
            let inner = self.not()?;
            self.depth -= 1;
            return Ok(Node {
                expr: Expr::Not(Box::new(inner)),
                at,
            });
        }
        self.compare()
    }

    fn compare(&mut self) -> Result<Node, Error> {
        let left = self.sum()?;
        // A comparison's mistakes are reported at its operator.
        let at = self.at();
        let op = match self.peek() {
            Some(Tok::Eq) => Some(CmpOp::Eq),
            Some(Tok::Ne) => Some(CmpOp::Ne),
            Some(Tok::Lt) => Some(CmpOp::Lt),
            Some(Tok::Le) => Some(CmpOp::Le),
            Some(Tok::Gt) => Some(CmpOp::Gt),
            Some(Tok::Ge) => Some(CmpOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.i += 1;
            let right = self.sum()?;
            return Ok(Node {
                expr: Expr::Cmp(op, Box::new(left), Box::new(right)),
                at,
            });
        }
        let negated =
            self.peek() == Some(&Tok::Not) && self.t.get(self.i + 1).map(|t| &t.tok) == Some(&Tok::In);
        if negated || self.peek() == Some(&Tok::In) {
            self.i += if negated { 2 } else { 1 };
            let list = self.sum()?;
            return Ok(Node {
                expr: Expr::In {
                    item: Box::new(left),
                    list: Box::new(list),
                    negated,
                },
                at,
            });
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Node, Error> {
        let mut left = self.term()?;
        loop {
            let at = left.at;
            if self.eat(&Tok::Plus) {
                let r = self.term()?;
                left = Node {
                    expr: Expr::Add(Box::new(left), Box::new(r)),
                    at,
                };
            } else if self.eat(&Tok::Minus) {
                let r = self.term()?;
                left = Node {
                    expr: Expr::Sub(Box::new(left), Box::new(r)),
                    at,
                };
            } else {
                return Ok(left);
            }
        }
    }

    fn term(&mut self) -> Result<Node, Error> {
        let at = self.at();
        let Some(tok) = self.peek().cloned() else {
            return Err(Error::new(at, "the expression stops too early"));
        };
        self.i += 1;
        let expr = match tok {
            Tok::LParen => {
                self.deeper()?;
                let e = self.or()?;
                self.depth -= 1;
                self.expect(&Tok::RParen, ")")?;
                return Ok(e);
            }
            Tok::Int(n) => Expr::Int(n),
            Tok::Minus => match self.peek().cloned() {
                Some(Tok::Int(n)) => {
                    self.i += 1;
                    Expr::Int(-n)
                }
                _ => return Err(Error::new(at, "a minus sign needs a number after it")),
            },
            Tok::Str(s) => Expr::Text(s),
            Tok::True => Expr::Bool(true),
            Tok::False => Expr::Bool(false),
            Tok::Blank => Expr::Blank,
            Tok::LBrack => {
                let mut items = Vec::new();
                if !self.eat(&Tok::RBrack) {
                    loop {
                        self.deeper()?;
                        items.push(self.or()?);
                        self.depth -= 1;
                        if self.eat(&Tok::RBrack) {
                            break;
                        }
                        self.expect(&Tok::Comma, ", or ]")?;
                    }
                }
                Expr::List(items)
            }
            Tok::Ident(first) => {
                let mut name = first;
                let mut dotted = false;
                while self.eat(&Tok::Dot) {
                    match self.peek().cloned() {
                        Some(Tok::Ident(part)) => {
                            self.i += 1;
                            name.push('.');
                            name.push_str(&part);
                            dotted = true;
                        }
                        _ => return Err(Error::new(self.at(), "expected a name after the dot")),
                    }
                }
                if self.eat(&Tok::LParen) {
                    let mut args = Vec::new();
                    if !self.eat(&Tok::RParen) {
                        loop {
                            self.deeper()?;
                            args.push(self.or()?);
                            self.depth -= 1;
                            if self.eat(&Tok::RParen) {
                                break;
                            }
                            self.expect(&Tok::Comma, ", or )")?;
                        }
                    }
                    Expr::Call(name, args)
                } else if !dotted {
                    if name.len() > 32 {
                        return Err(Error::new(at, "a flag name has at most 32 characters"));
                    }
                    Expr::Flag(crate::modern_flag(&name).to_string())
                } else if let Some(flag) = name.strip_prefix("flag.") {
                    if flag.contains('.') {
                        return Err(Error::new(at, "a flag name has no dots"));
                    }
                    Expr::Flag(crate::modern_flag(flag).to_string())
                } else {
                    Expr::Name(crate::modern(&name).to_string())
                }
            }
            _ => return Err(Error::new(at, "expected a value, a name or (")),
        };
        Ok(Node { expr, at })
    }
}

impl fmt::Display for CmpOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CmpOp::Eq => "==",
            CmpOp::Ne => "!=",
            CmpOp::Lt => "<",
            CmpOp::Le => "<=",
            CmpOp::Gt => ">",
            CmpOp::Ge => ">=",
        })
    }
}

fn list(f: &mut fmt::Formatter<'_>, items: &[Node], sep: &str) -> fmt::Result {
    for (i, n) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(sep)?;
        }
        write!(f, "{n}")?;
    }
    Ok(())
}

/// Prints fully bracketed, so the result parses to the same tree.
impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.expr {
            Expr::Or(p) => (f.write_str("("), list(f, p, " or "), f.write_str(")")).2,
            Expr::And(p) => (f.write_str("("), list(f, p, " and "), f.write_str(")")).2,
            Expr::Not(e) => write!(f, "(not {e})"),
            Expr::Cmp(op, a, b) => write!(f, "({a} {op} {b})"),
            Expr::In { item, list, negated } => {
                write!(f, "({item} {}in {list})", if *negated { "not " } else { "" })
            }
            Expr::Add(a, b) => write!(f, "({a} + {b})"),
            Expr::Sub(a, b) => write!(f, "({a} - {b})"),
            Expr::Int(n) => write!(f, "{n}"),
            Expr::Text(s) => write!(
                f,
                "\"{}\"",
                s.replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
                    .replace('\t', "\\t")
            ),
            Expr::Bool(b) => write!(f, "{b}"),
            Expr::Blank => f.write_str("blank"),
            Expr::List(items) => (f.write_str("["), list(f, items, ", "), f.write_str("]")).2,
            Expr::Flag(n) => write!(f, "flag.{n}"),
            Expr::Name(n) => f.write_str(n),
            Expr::Call(n, args) => (write!(f, "{n}("), list(f, args, ", "), f.write_str(")")).2,
        }
    }
}
