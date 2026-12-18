//! What's new (M9 step 9.3): `thea-conf` carries the changelog of its own
//! version, remembers the last version it showed to this user, and when it
//! opens on a newer one shows what changed since, once.

use std::cmp::Ordering;
use std::path::PathBuf;

/// The changelog this program was built with.
pub const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// This program's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A version as TheaBBS writes them: `0.8.0`, or `0.8.0-dev` while it is
/// being made, which comes before `0.8.0`.
#[derive(Debug, Clone)]
pub struct Version {
    numbers: Vec<u64>,
    pre: Option<String>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        // Debian writes `0.8.0-dev` as `0.8.0~dev`; a tag adds a `v`.
        let text = text.trim().trim_start_matches('v');
        let text = text.replace('~', "-");
        let text = text.as_str();
        let (main, pre) = match text.split_once('-') {
            Some((m, p)) => (m, Some(p.to_string())),
            None => (text, None),
        };
        let numbers = main
            .split('.')
            .map(|n| n.parse().ok())
            .collect::<Option<Vec<u64>>>()?;
        (!numbers.is_empty()).then_some(Version { numbers, pre })
    }

    /// Whether this is a version still being made (`-dev`).
    pub fn is_pre(&self) -> bool {
        self.pre.is_some()
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let numbers: Vec<String> = self.numbers.iter().map(u64::to_string).collect();
        f.write_str(&numbers.join("."))?;
        match &self.pre {
            Some(p) => write!(f, "-{p}"),
            None => Ok(()),
        }
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let len = self.numbers.len().max(other.numbers.len());
        for i in 0..len {
            let a = self.numbers.get(i).copied().unwrap_or(0);
            let b = other.numbers.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => {}
                o => return o,
            }
        }
        match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some(a), Some(b)) => a.cmp(b),
        }
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// One `## ` section of the changelog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The heading without its `## `, as `[0.7.0] - 2026-12-14`.
    pub heading: String,
    /// Its version; `None` for **Unreleased** and for anything else.
    pub version: Option<Version>,
    pub unreleased: bool,
    /// The text under the heading, trimmed.
    pub body: String,
}

/// The changelog's sections, newest first as the file has them.
pub fn sections(changelog: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            let heading = heading.trim().to_string();
            let name = heading
                .strip_prefix('[')
                .and_then(|h| h.split_once(']'))
                .map(|(n, _)| n);
            out.push(Section {
                version: name.and_then(Version::parse),
                unreleased: name.is_some_and(|n| n.eq_ignore_ascii_case("unreleased")),
                heading,
                body: String::new(),
            });
        } else if let Some(last) = out.last_mut() {
            last.body.push_str(line);
            last.body.push('\n');
        }
    }
    for s in &mut out {
        s.body = s.body.trim().to_string();
    }
    out
}

/// What changed after `last` up to `current`: the sections newer than
/// `last` and not newer than `current`, newest first. **Unreleased** counts
/// as `current` when `current` is still being made. Empty when `current` is
/// not newer than `last`.
pub fn since(changelog: &str, last: &Version, current: &Version) -> Vec<Section> {
    if current <= last {
        return Vec::new();
    }
    sections(changelog)
        .into_iter()
        .filter(|s| match &s.version {
            Some(v) => v > last && v <= current,
            None => s.unreleased && current.is_pre() && !s.body.is_empty(),
        })
        .collect()
}

/// Where this user's `thea-conf` remembers the last version it showed.
fn shown_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("theabbs").join("thea-conf-last-version"))
}

/// The last version shown to this user, if any.
pub fn last_shown() -> Option<Version> {
    Version::parse(&std::fs::read_to_string(shown_file()?).ok()?)
}

/// Notes `VERSION` as shown.
pub fn mark_shown() {
    let Some(file) = shown_file() else { return };
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(file, VERSION);
}

/// What to show as `thea-conf` opens, once: the changes since the version
/// last shown. The first time `thea-conf` runs for this user there is no
/// earlier version and nothing to show. Either way, this version is noted
/// as shown.
pub fn on_open() -> Vec<Section> {
    let current = Version::parse(VERSION);
    let news = match (last_shown(), &current) {
        (Some(last), Some(current)) => since(CHANGELOG, &last, current),
        _ => Vec::new(),
    };
    mark_shown();
    news
}

/// The changes of this version alone, for **What's new** in the menu.
pub fn this_version() -> Vec<Section> {
    let Some(current) = Version::parse(VERSION) else {
        return Vec::new();
    };
    sections(CHANGELOG)
        .into_iter()
        .filter(|s| match &s.version {
            Some(v) => *v == current,
            None => s.unreleased && current.is_pre(),
        })
        .collect()
}

/// The sections as Pango markup for a label: headings bold and larger,
/// `**bold**` and `` `code` `` kept, everything else escaped.
pub fn markup(sections: &[Section]) -> String {
    let mut out = String::new();
    for (i, s) in sections.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let heading = if s.unreleased {
            format!("{} (being made)", VERSION)
        } else {
            s.heading.replace(['[', ']'], "")
        };
        out.push_str(&format!(
            "<span size=\"x-large\" weight=\"bold\">{}</span>\n",
            escape(&heading)
        ));
        for block in blocks(&s.body) {
            if let Some(h) = block.strip_prefix("### ") {
                out.push_str(&format!(
                    "\n<span size=\"large\" weight=\"bold\">{}</span>\n",
                    escape(h.trim())
                ));
            } else if let Some(item) = block.strip_prefix("- ") {
                out.push_str(&format!("•  {}\n", inline(item)));
            } else {
                out.push_str(&inline(&block));
                out.push('\n');
            }
        }
    }
    out.trim_end().to_string()
}

/// The body's headings, list items and paragraphs, each on one line: the
/// file wraps them by hand, which a window that wraps by itself must undo.
fn blocks(body: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            open = false;
        } else if trimmed.starts_with("### ") {
            out.push(trimmed.to_string());
            open = false;
        } else if trimmed.starts_with("- ") || !open {
            out.push(trimmed.to_string());
            open = true;
        } else if let Some(last) = out.last_mut() {
            last.push(' ');
            last.push_str(trimmed);
        }
    }
    out
}

/// One line: `**bold**` and `` `code` `` as markup, the rest escaped.
fn inline(line: &str) -> String {
    let mut out = String::new();
    let mut bold = false;
    let mut code = false;
    let mut rest = line;
    while !rest.is_empty() {
        if !code && rest.starts_with("**") {
            out.push_str(if bold { "</b>" } else { "<b>" });
            bold = !bold;
            rest = &rest[2..];
        } else if rest.starts_with('`') {
            out.push_str(if code { "</tt>" } else { "<tt>" });
            code = !code;
            rest = &rest[1..];
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            out.push_str(&escape(&c.to_string()));
            rest = &rest[c.len_utf8()..];
        }
    }
    // A mark left open would make the whole markup invalid.
    if code {
        out.push_str("</tt>");
    }
    if bold {
        out.push_str("</b>");
    }
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n### Added\n\n- **New** `thing`.\n\n## [0.8.0] - 2026-12-20\n\n- Eight.\n\n## [0.7.1] - 2026-12-16\n\n- Seven one.\n\n## [0.7.0] - 2026-12-14\n\n- Seven.\n\n## Before 0.6.0\n\nOld.\n";

    fn v(s: &str) -> Version {
        Version::parse(s).expect("a version")
    }

    fn headings(s: &[Section]) -> Vec<&str> {
        s.iter().map(|s| s.heading.as_str()).collect()
    }

    #[test]
    fn versions_order() {
        assert!(v("0.8.0-dev") < v("0.8.0"));
        assert!(v("0.7.9") < v("0.8.0-dev"));
        assert!(v("0.10.0") > v("0.9.0"));
        assert_eq!(v("0.8"), v("0.8.0"));
        assert!(Version::parse("soon").is_none());
        assert_eq!(v("v0.11.2"), v("0.11.2"));
        assert_eq!(v("0.8.0~dev"), v("0.8.0-dev"));
    }

    #[test]
    fn shows_what_changed_since() {
        let s = since(LOG, &v("0.7.0"), &v("0.8.0"));
        assert_eq!(headings(&s), ["[0.8.0] - 2026-12-20", "[0.7.1] - 2026-12-16"]);
        // Nothing when the version is the same or older.
        assert!(since(LOG, &v("0.8.0"), &v("0.8.0")).is_empty());
        assert!(since(LOG, &v("0.8.0"), &v("0.7.0")).is_empty());
    }

    #[test]
    fn unreleased_counts_only_for_a_version_being_made() {
        let s = since(LOG, &v("0.8.0"), &v("0.9.0-dev"));
        assert_eq!(headings(&s), ["[Unreleased]"]);
        let s = since(LOG, &v("0.7.1"), &v("0.8.0"));
        assert_eq!(headings(&s), ["[0.8.0] - 2026-12-20"]);
    }

    #[test]
    fn markup_is_escaped_and_balanced() {
        let s = since(LOG, &v("0.8.0"), &v("0.9.0-dev"));
        let m = markup(&s);
        assert!(m.contains("<b>New</b> <tt>thing</tt>."), "{m}");
        assert_eq!(inline("a < b & `c"), "a &lt; b &amp; <tt>c</tt>");
        // Hand-wrapped items become one line each, marks across the wrap kept.
        assert_eq!(
            blocks("- One `a\n  b` c.\n- Two.\n\nPara\ngraph."),
            ["- One `a b` c.", "- Two.", "Para graph."]
        );
    }

    #[test]
    fn the_real_changelog_has_this_version() {
        assert!(
            !this_version().is_empty(),
            "CHANGELOG.md has no section for {VERSION}"
        );
    }
}
