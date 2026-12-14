//! Placeholder formats that work on any value's text (expressions.md §4):
//! `thousands`, `upper`, `lower` and `count(word)` / `count(word, plural)`.
//!
//! Formats that need the clock or a time zone (`date`, `time`, `relative`)
//! are the server's; [`known`] lists every format so screens can be checked.

/// Formats the server applies to times.
pub const TIME_FORMATS: [&str; 3] = ["date", "time", "relative"];

/// Applies a text format; `None` if `format` is not one of them, or does
/// not suit the value (the caller then shows the value as it is).
pub fn apply(value: &str, format: &str) -> Option<String> {
    let format = format.trim();
    match format {
        "upper" => return Some(value.to_uppercase()),
        "lower" => return Some(value.to_lowercase()),
        "thousands" => return value.trim().parse::<i64>().ok().map(thousands),
        _ => {}
    }
    let (singular, plural) = count_words(format)?;
    let n: i64 = value.trim().parse().ok()?;
    let word = if n == 1 || n == -1 { singular } else { plural };
    Some(format!("{} {word}", thousands(n)))
}

/// Whether a placeholder format is one RetroBBS knows.
pub fn known(format: &str) -> bool {
    let f = format.trim();
    ["upper", "lower", "thousands"].contains(&f) || TIME_FORMATS.contains(&f) || count_words(f).is_some()
}

/// `count(member)` → ("member", "members"); `count(person, people)`.
fn count_words(format: &str) -> Option<(String, String)> {
    let inner = format.strip_prefix("count(")?.strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim);
    let one = parts.next().filter(|w| !w.is_empty())?.to_string();
    let many = match parts.next() {
        Some(w) if !w.is_empty() => w.to_string(),
        Some(_) => return None,
        None => format!("{one}s"),
    };
    if parts.next().is_some() {
        return None;
    }
    Some((one, many))
}

pub fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(apply("1", "count(member)").as_deref(), Some("1 member"));
        assert_eq!(apply("3", "count(member)").as_deref(), Some("3 members"));
        assert_eq!(apply("0", "count(member)").as_deref(), Some("0 members"));
        assert_eq!(apply("2", "count(person, people)").as_deref(), Some("2 people"));
        assert_eq!(apply("12345", "count(call)").as_deref(), Some("12,345 calls"));
        assert_eq!(apply("1234567", "thousands").as_deref(), Some("1,234,567"));
        assert_eq!(apply("-1000", "thousands").as_deref(), Some("-1,000"));
        assert_eq!(apply("Ann", "upper").as_deref(), Some("ANN"));
        assert_eq!(apply("many", "count(x)"), None);
        assert_eq!(apply("1", "shout"), None);
        for f in ["date", "relative", "count(a, b)", " upper "] {
            assert!(known(f), "{f}");
        }
        for f in ["count()", "count(a,)", "count(a, b, c)", "loud"] {
            assert!(!known(f), "{f}");
        }
    }
}
