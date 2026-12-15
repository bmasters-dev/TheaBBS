//! Writing a screen back out as RON (M10 step 10.1), for the screen
//! builder: fields still at their default are left out, so a written screen
//! reads like one written by hand. Comments in a hand-written `screen.ron`
//! are not kept (they aren't part of the screen); `note:` on items is.

use crate::types::Screen;

/// `screen` as the text of a `screen.ron`.
pub fn to_ron(screen: &Screen) -> Result<String, String> {
    let config = ron::ser::PrettyConfig::new()
        .indentor("    ")
        .struct_names(false)
        .separate_tuple_members(false)
        .compact_arrays(false);
    let mut text = ron::Options::default()
        .to_string_pretty(screen, config)
        .map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

/// Whether `source` has comments that writing it again would lose.
pub fn has_comments(source: &str) -> bool {
    // Outside strings: `//` or `/*`.
    let mut in_string = false;
    let mut escaped = false;
    let mut prev = '\0';
    for c in source.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if prev == '/' && (c == '/' || c == '*') {
            return true;
        }
        prev = if in_string { '\0' } else { c };
    }
    false
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::package::parse;
    use std::path::{Path, PathBuf};

    fn screens(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == "screen.ron") {
                out.push(p);
            } else if p.is_dir() {
                screens(&p, out);
            }
        }
    }

    #[test]
    fn every_starter_screen_reads_back_the_same() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/screens");
        let mut found = Vec::new();
        screens(&root, &mut found);
        assert!(
            found.len() >= 10,
            "starter screens not found in {}",
            root.display()
        );
        for path in found {
            let screen = parse(&path, &std::fs::read_to_string(&path).unwrap()).unwrap();
            let text = to_ron(&screen).unwrap();
            let again = parse(&path, &text).unwrap_or_else(|e| panic!("{}: {e}\n{text}", path.display()));
            assert_eq!(screen, again, "{}", path.display());
            // Defaults are left out.
            assert!(!text.contains("note: None"), "{}:\n{text}", path.display());
            // Written twice, the same text.
            assert_eq!(text, to_ron(&again).unwrap());
        }
    }

    #[test]
    fn comments_are_found_outside_strings_only() {
        assert!(has_comments("(format: 1) // the main menu"));
        assert!(has_comments("/* old */ (format: 1)"));
        assert!(!has_comments(r#"(title: "a // b", src: "http://x")"#));
        assert!(!has_comments(r#"(title: "say \"//\" here")"#));
    }
}
