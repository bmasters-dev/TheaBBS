//! Tokens (expressions.md §2).

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    /// An identifier, folded to lower case.
    Ident(String),
    Int(i64),
    Str(String),
    LParen,
    RParen,
    LBrack,
    RBrack,
    Comma,
    Dot,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    And,
    Or,
    Not,
    In,
    True,
    False,
    Blank,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub tok: Tok,
    /// Byte offset in the source.
    pub at: usize,
}

pub const KEYWORDS: [&str; 7] = ["and", "or", "not", "in", "true", "false", "blank"];

pub fn lex(src: &str) -> Result<Vec<Token>, Error> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let at = i;
        let one = |tok| Token { tok, at };
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'(' => (out.push(one(Tok::LParen)), i += 1).1,
            b')' => (out.push(one(Tok::RParen)), i += 1).1,
            b'[' => (out.push(one(Tok::LBrack)), i += 1).1,
            b']' => (out.push(one(Tok::RBrack)), i += 1).1,
            b',' => (out.push(one(Tok::Comma)), i += 1).1,
            b'.' => (out.push(one(Tok::Dot)), i += 1).1,
            b'+' => (out.push(one(Tok::Plus)), i += 1).1,
            b'-' => (out.push(one(Tok::Minus)), i += 1).1,
            b'=' if b.get(i + 1) == Some(&b'=') => (out.push(one(Tok::Eq)), i += 2).1,
            b'=' => return Err(Error::new(at, "use == to compare")),
            b'!' if b.get(i + 1) == Some(&b'=') => (out.push(one(Tok::Ne)), i += 2).1,
            b'!' => return Err(Error::new(at, "use \"not\" instead of !")),
            b'<' if b.get(i + 1) == Some(&b'=') => (out.push(one(Tok::Le)), i += 2).1,
            b'<' => (out.push(one(Tok::Lt)), i += 1).1,
            b'>' if b.get(i + 1) == Some(&b'=') => (out.push(one(Tok::Ge)), i += 2).1,
            b'>' => (out.push(one(Tok::Gt)), i += 1).1,
            b'"' => {
                i += 1;
                let mut s = String::new();
                loop {
                    let Some(ch) = src[i..].chars().next() else {
                        return Err(Error::new(at, "a string without its closing \""));
                    };
                    i += ch.len_utf8();
                    match ch {
                        '"' => break,
                        '\\' => {
                            let Some(e) = src[i..].chars().next() else {
                                return Err(Error::new(at, "a string without its closing \""));
                            };
                            i += e.len_utf8();
                            s.push(match e {
                                'n' => '\n',
                                't' => '\t',
                                '"' | '\\' => e,
                                _ => {
                                    return Err(Error::new(
                                        i - 2,
                                        "unknown escape (use \\\" \\\\ \\n or \\t)",
                                    ));
                                }
                            });
                        }
                        _ => s.push(ch),
                    }
                }
                out.push(one(Tok::Str(s)));
            }
            b'0'..=b'9' => {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'_') {
                    return Err(Error::new(at, "a name cannot start with a digit"));
                }
                let n = src[at..i]
                    .parse::<i64>()
                    .map_err(|_| Error::new(at, "number too large"))?;
                out.push(one(Tok::Int(n)));
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                let word = src[at..i].to_ascii_lowercase();
                out.push(one(match word.as_str() {
                    "and" => Tok::And,
                    "or" => Tok::Or,
                    "not" => Tok::Not,
                    "in" => Tok::In,
                    "true" => Tok::True,
                    "false" => Tok::False,
                    "blank" => Tok::Blank,
                    _ => Tok::Ident(word),
                }));
            }
            _ => {
                let ch = src[i..].chars().next().unwrap_or('?');
                return Err(Error::new(at, format!("{ch:?} is not part of the language")));
            }
        }
    }
    Ok(out)
}
