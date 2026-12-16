//! Placeholders `{name}` and `{name:format}` (docs/screen-format.md §10) and
//! `&` hot keys in captions (§6.3).
//!
//! Text is split into literal pieces and placeholders **before** any value is
//! filled in, so a value (a member's handle, say) can never add a hot key or
//! another placeholder.

use serde::{Deserialize, Serialize};

/// A piece of template text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Text(String),
    Var { name: String, format: Option<String> },
}

/// Splits `s` into text and placeholders. `{{` and `}}` are literal braces;
/// a `{` without a matching `}` is literal text.
pub fn tokens(s: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") || rest.starts_with("}}") {
            text.push(c);
            rest = &rest[2..];
        } else if c == '{'
            && let Some(end) = rest.find('}')
            && is_var(&rest[1..end])
        {
            if !text.is_empty() {
                out.push(Token::Text(std::mem::take(&mut text)));
            }
            let inner = &rest[1..end];
            let (name, format) = match inner.split_once(':') {
                Some((n, f)) => (thea_expr::modern(n).to_string(), Some(f.to_string())),
                None => (thea_expr::modern(inner).to_string(), None),
            };
            out.push(Token::Var { name, format });
            rest = &rest[end + 1..];
        } else {
            text.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !text.is_empty() {
        out.push(Token::Text(text));
    }
    out
}

/// `name` or `name:format`, with dotted ASCII names.
fn is_var(inner: &str) -> bool {
    let name = inner.split_once(':').map_or(inner, |(n, _)| n);
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
        && !name.starts_with('.')
        && !name.ends_with('.')
}

/// Whether a placeholder's value changes as time passes, with nothing
/// else happening: the board fills such text in again each minute (#57).
pub fn ticks(name: &str) -> bool {
    name.starts_with("time.")
        || name.starts_with("date.")
        || name == "session.minutes_on"
        || name == "session.time_left"
}

/// Whether text has a placeholder that [`ticks`].
pub fn has_ticking(s: &str) -> bool {
    tokens(s)
        .iter()
        .any(|t| matches!(t, Token::Var { name, .. } if ticks(name)))
}

/// Looks up placeholder values.
pub trait Values {
    /// The value of `name`, formatted with `format`; `None` if unknown.
    fn value(&self, name: &str, format: Option<&str>) -> Option<String>;
}

/// Fills in placeholders. Unknown ones stay as written and are added to `unknown`.
pub fn fill(s: &str, values: &dyn Values, unknown: &mut Vec<String>) -> String {
    let mut out = String::new();
    for t in tokens(s) {
        match t {
            Token::Text(t) => out.push_str(&t),
            Token::Var { name, format } => out.push_str(&fill_one(&name, format.as_deref(), values, unknown)),
        }
    }
    out
}

/// [`fill`], but with the placeholders that [`ticks`] left empty: the
/// text as it is whatever the minute, so a screen kept by the member's
/// terminal is the same screen a minute later (the board patches the
/// ticking text in right after).
pub fn fill_steady(s: &str, values: &dyn Values, unknown: &mut Vec<String>) -> String {
    let mut out = String::new();
    for t in tokens(s) {
        match t {
            Token::Text(t) => out.push_str(&t),
            Token::Var { name, .. } if ticks(&name) => {}
            Token::Var { name, format } => out.push_str(&fill_one(&name, format.as_deref(), values, unknown)),
        }
    }
    out
}

/// One placeholder's text: its value, or the placeholder as written if unknown.
fn fill_one(name: &str, format: Option<&str>, values: &dyn Values, unknown: &mut Vec<String>) -> String {
    values.value(name, format).unwrap_or_else(|| {
        unknown.push(name.to_string());
        match format {
            Some(f) => format!("{{{name}:{f}}}"),
            None => format!("{{{name}}}"),
        }
    })
}

/// A caption with its hot key marked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caption {
    /// The text to show, without `&` markers.
    pub text: String,
    /// Index (in characters) of the underlined letter.
    pub underline: Option<usize>,
}

impl Caption {
    /// The hot key the caption marks, upper case.
    pub fn key(&self) -> Option<char> {
        let i = self.underline?;
        self.text.chars().nth(i).map(|c| c.to_ascii_uppercase())
    }
}

/// A caption's words as it shows them, without the `&` that marks its
/// key (`&&` is one `&`); placeholders stay as written.
pub fn caption_text(s: &str) -> String {
    struct Written;
    impl Values for Written {
        fn value(&self, _: &str, _: Option<&str>) -> Option<String> {
            None
        }
    }
    caption(s, &Written, &mut Vec::new()).text
}

/// Builds a caption: `&` marks the next letter (only the first counts),
/// `&&` is a literal `&`, and placeholders are filled in afterwards.
pub fn caption(s: &str, values: &dyn Values, unknown: &mut Vec<String>) -> Caption {
    let mut text = String::new();
    let mut len = 0usize;
    let mut underline = None;
    for t in tokens(s) {
        match t {
            Token::Text(piece) => {
                let mut chars = piece.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '&' {
                        match chars.peek() {
                            Some('&') => {
                                chars.next();
                                text.push('&');
                                len += 1;
                            }
                            Some(_) if underline.is_none() => underline = Some(len),
                            _ => {}
                        }
                        continue;
                    }
                    text.push(c);
                    len += 1;
                }
            }
            Token::Var { name, format } => {
                let one = fill_one(&name, format.as_deref(), values, unknown);
                len += one.chars().count();
                text.push_str(&one);
            }
        }
    }
    Caption { text, underline }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct V;
    impl Values for V {
        fn value(&self, name: &str, format: Option<&str>) -> Option<String> {
            match (name, format) {
                ("user.username", None) => Some("R&D {x}".into()),
                ("bbs.users", Some("thousands")) => Some("1,234".into()),
                _ => None,
            }
        }
    }

    #[test]
    fn fills_and_keeps_unknown() {
        let mut unknown = Vec::new();
        let s = fill(
            "Hi {user.username}, {bbs.users:thousands} users {{literal}} {nope}",
            &V,
            &mut unknown,
        );
        assert_eq!(s, "Hi R&D {x}, 1,234 users {literal} {nope}");
        assert_eq!(unknown, ["nope"]);
    }

    #[test]
    fn steady_text_leaves_the_minute_out() {
        let mut unknown = Vec::new();
        assert_eq!(
            fill_steady(
                "{user.username} · on for {session.minutes_on} min",
                &V,
                &mut unknown
            ),
            "R&D {x} · on for  min"
        );
        assert!(unknown.is_empty(), "a ticking name isn't unknown");
    }

    #[test]
    fn old_names_fill_as_the_new_ones() {
        let mut unknown = Vec::new();
        assert_eq!(fill("Hi {user.handle}", &V, &mut unknown), "Hi R&D {x}");
        assert!(unknown.is_empty());
    }

    #[test]
    fn lone_brace_is_text() {
        let mut unknown = Vec::new();
        assert_eq!(fill("a { b } c {", &V, &mut unknown), "a { b } c {");
        assert!(unknown.is_empty());
    }

    #[test]
    fn caption_marks_key_and_values_cannot() {
        let mut unknown = Vec::new();
        assert_eq!(caption_text("&Lab && more"), "Lab & more");
        let c = caption("&Files && more", &V, &mut unknown);
        assert_eq!(c.text, "Files & more");
        assert_eq!(c.key(), Some('F'));
        // The handle contains '&', which must stay literal and add no key.
        let c = caption("Hello {user.username}", &V, &mut unknown);
        assert_eq!(c.text, "Hello R&D {x}");
        assert_eq!(c.underline, None);
        let c = caption("{user.username} &go", &V, &mut unknown);
        assert_eq!(c.key(), Some('G'));
        assert_eq!(c.underline, Some(8));
    }
}
