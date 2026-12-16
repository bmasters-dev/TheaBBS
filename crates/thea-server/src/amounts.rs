//! Allowance amounts as people type them (ISSUES #78): `5 MB`, `1.5 GB`,
//! `30 min`, `2 h`, `10 files`, `3:1`, or `unlimited`. Sizes are counted
//! in 1024s, as the board writes them (`files::size_words`).

/// What a resource is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Bytes,
    Minutes,
    Count,
    Ratio,
}

/// The unit a resource of `templates::RESOURCES` or `RATIOS` is kept in.
pub fn unit(resource: &str) -> Unit {
    match resource {
        "download_bytes" | "stream_bytes" | "music_bytes" | "ratio_free_bytes" => Unit::Bytes,
        "minutes" => Unit::Minutes,
        "ratio_bytes" | "ratio_files" => Unit::Ratio,
        _ => Unit::Count,
    }
}

/// Reads an amount for `resource`; `None` is unlimited.
pub fn parse(resource: &str, text: &str) -> Result<Option<i64>, String> {
    let t = text.trim().to_ascii_lowercase();
    if t == "unlimited" || t == "none" {
        return Ok(None);
    }
    let split = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(t.len());
    let (number, rest) = t.split_at(split);
    let rest = rest.trim();
    let u = unit(resource);
    let times: Option<f64> = match u {
        Unit::Bytes => match rest {
            "" | "b" | "byte" | "bytes" => Some(1.0),
            "k" | "kb" | "kib" => Some(1024.0),
            "m" | "mb" | "mib" => Some(1024.0 * 1024.0),
            "g" | "gb" | "gib" => Some(1024.0 * 1024.0 * 1024.0),
            "t" | "tb" | "tib" => Some(1024.0 * 1024.0 * 1024.0 * 1024.0),
            _ => None,
        },
        Unit::Minutes => match rest {
            "" | "m" | "min" | "mins" | "minute" | "minutes" => Some(1.0),
            "h" | "hr" | "hrs" | "hour" | "hours" => Some(60.0),
            "d" | "day" | "days" => Some(1440.0),
            _ => None,
        },
        Unit::Count => match rest {
            "" | "file" | "files" | "picture" | "pictures" => Some(1.0),
            _ => None,
        },
        Unit::Ratio => match rest {
            "" | ":1" | "to 1" => Some(1.0),
            _ => None,
        },
    };
    let examples = match u {
        Unit::Bytes => "a size such as 500 KB, 5 MB or 1.5 GB",
        Unit::Minutes => "a time such as 30 min or 2 h",
        Unit::Count => "a whole number such as 10",
        Unit::Ratio => "a ratio such as 3 or 3:1",
    };
    let bad = || format!("{text:?} is not {examples}, or \"unlimited\"");
    let times = times.ok_or_else(bad)?;
    let n: f64 = number.parse().map_err(|_| bad())?;
    if !n.is_finite() || n < 0.0 || (number.contains('.') && matches!(u, Unit::Count | Unit::Ratio)) {
        return Err(bad());
    }
    let whole = (n * times).floor();
    if whole > 9.0e18 {
        return Err(format!("{text:?} is too large"));
    }
    #[expect(clippy::cast_possible_truncation, reason = "checked to fit above")]
    Ok(Some(whole as i64))
}

/// An allowance as people say it: "minutes per visit", "bytes downloaded
/// per week", "files viewed in all", "download ratio (bytes)". The old
/// period word "call" is said as "visit".
pub fn name(resource: &str, period: &str) -> String {
    let period = if period == "call" { "visit" } else { period };
    let what = match resource {
        "minutes" => "minutes",
        "download_bytes" => "bytes downloaded",
        "download_files" => "files downloaded",
        "stream_bytes" => "bytes streamed",
        "music_bytes" => "music streamed",
        "view_files" => "files viewed",
        "ratio_bytes" => return "download ratio (bytes)".into(),
        "ratio_files" => return "download ratio (files)".into(),
        "ratio_free_bytes" => return "free start (bytes)".into(),
        "ratio_free_files" => return "free start (files)".into(),
        other => return format!("{} per {period}", other.replace('_', " ")),
    };
    match period {
        "ever" => format!("{what} in all"),
        p => format!("{what} per {p}"),
    }
}

/// An amount as the board writes it: `5.0 MB`, `90 minutes`, `3:1`.
pub fn words(resource: &str, amount: Option<i64>) -> String {
    let Some(n) = amount else {
        return "unlimited".into();
    };
    match unit(resource) {
        Unit::Bytes => crate::files::size_words(u64::try_from(n).unwrap_or(0)),
        Unit::Minutes if n == 1 => "1 minute".into(),
        Unit::Minutes => format!("{n} minutes"),
        Unit::Count => n.to_string(),
        // Allowed, and easily misread: only the free amount, then nothing.
        Unit::Ratio if n == 0 => "0:1 (nothing beyond the free amount)".into(),
        Unit::Ratio => format!("{n}:1"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_people_read() {
        assert_eq!(name("minutes", "visit"), "minutes per visit");
        assert_eq!(name("download_bytes", "ever"), "bytes downloaded in all");
        assert_eq!(name("ratio_free_bytes", "ever"), "free start (bytes)");
    }

    #[test]
    fn amounts_with_and_without_units() {
        let ok = |r, t| parse(r, t).expect(t);
        assert_eq!(ok("download_bytes", "5 MB"), Some(5 * 1024 * 1024));
        assert_eq!(ok("download_bytes", "1.5gb"), Some(1536 * 1024 * 1024));
        assert_eq!(ok("stream_bytes", "1000"), Some(1000));
        assert_eq!(ok("minutes", "30 min"), Some(30));
        assert_eq!(ok("minutes", "2 h"), Some(120));
        assert_eq!(ok("minutes", "1.5 hours"), Some(90));
        assert_eq!(ok("download_files", "10 files"), Some(10));
        assert_eq!(ok("ratio_bytes", "3:1"), Some(3));
        assert_eq!(ok("ratio_free_bytes", "10 MB"), Some(10 * 1024 * 1024));
        assert_eq!(ok("view_files", "Unlimited"), None);
        for (r, t) in [
            ("minutes", "5 MB"),
            ("download_bytes", "lots"),
            ("download_files", "2.5"),
            ("download_bytes", "-3 MB"),
            ("ratio_bytes", "3:2"),
            ("minutes", ""),
        ] {
            assert!(parse(r, t).is_err(), "{r} {t:?}");
        }
        assert!(parse("minutes", "5 MB").is_err_and(|e| e.contains("30 min")));
    }

    #[test]
    fn amounts_in_words() {
        assert_eq!(words("download_bytes", Some(5 * 1024 * 1024)), "5.0 MB");
        assert_eq!(words("minutes", Some(1)), "1 minute");
        assert_eq!(words("ratio_files", Some(2)), "2:1");
        assert_eq!(words("view_files", None), "unlimited");
    }
}
