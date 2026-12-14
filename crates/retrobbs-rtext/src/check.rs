//! The checks every document passes before it is stored or shown
//! (content.md §1.3): size and nesting caps, colors and fonts that exist,
//! images only from the board, and links only to the web or mail.

use crate::{
    Block, Doc, MAX_BLOCKS, MAX_DEPTH, MAX_TABLE_COLUMNS, MAX_TABLE_ROWS, MAX_TEXT, Run, Source, Style,
};
use retrobbs_screen::color::parse_color;

/// Every problem found, or `Ok`.
pub fn check(doc: &Doc) -> Result<(), Vec<String>> {
    let mut c = Checker::default();
    c.blocks(&doc.blocks, 0);
    if c.count > MAX_BLOCKS {
        c.problems
            .push(format!("{} blocks; at most {MAX_BLOCKS}", c.count));
    }
    if c.text > MAX_TEXT {
        c.problems
            .push(format!("{} bytes of text; at most {MAX_TEXT}", c.text));
    }
    if c.problems.is_empty() {
        Ok(())
    } else {
        Err(c.problems)
    }
}

#[derive(Default)]
struct Checker {
    problems: Vec<String>,
    count: usize,
    text: usize,
}

impl Checker {
    fn problem(&mut self, p: String) {
        // One bad document can be very bad; a few reasons are enough.
        if self.problems.len() < 20 {
            self.problems.push(p);
        }
    }

    fn blocks(&mut self, blocks: &[Block], depth: usize) {
        if depth > MAX_DEPTH {
            self.problem(format!("quotes nested more than {MAX_DEPTH} deep"));
            return;
        }
        for b in blocks {
            self.count += 1;
            match b {
                Block::Para { runs, .. } => self.runs(runs),
                Block::Heading { level, runs, .. } => {
                    if !(1..=3).contains(level) {
                        self.problem(format!("heading level {level}; levels are 1 to 3"));
                    }
                    self.runs(runs);
                }
                Block::Item { depth: d, runs, .. } => {
                    if depth + *d as usize > MAX_DEPTH {
                        self.problem(format!("list nested more than {MAX_DEPTH} deep"));
                    }
                    self.runs(runs);
                }
                Block::Quote(inner) => self.blocks(inner, depth + 1),
                Block::Code(text) => self.text(text, true),
                Block::Rule => {}
                Block::Image { source, alt, .. } => {
                    if let Source::Asset(name) = source
                        && !asset_name(name)
                    {
                        self.problem(format!("image {name:?} is not a board asset name"));
                    }
                    self.text(alt, false);
                }
                Block::Table { rows, .. } => {
                    if rows.len() > MAX_TABLE_ROWS {
                        self.problem(format!("table of {} rows; at most {MAX_TABLE_ROWS}", rows.len()));
                    }
                    for row in rows {
                        if row.len() > MAX_TABLE_COLUMNS {
                            self.problem(format!(
                                "table row of {} cells; at most {MAX_TABLE_COLUMNS}",
                                row.len()
                            ));
                        }
                        for cell in row {
                            self.runs(cell);
                        }
                    }
                }
            }
        }
    }

    fn runs(&mut self, runs: &[Run]) {
        for r in runs {
            self.text(&r.text, false);
            self.style(&r.style);
        }
    }

    fn text(&mut self, text: &str, code: bool) {
        self.text += text.len();
        // Line breaks are allowed in runs and code, tabs in code; other
        // control characters could hide text or upset the layout.
        if let Some(c) = text
            .chars()
            .find(|&c| c.is_control() && c != '\n' && !(code && c == '\t'))
        {
            self.problem(format!("control character U+{:04X} in text", c as u32));
        }
    }

    fn style(&mut self, s: &Style) {
        for (what, c) in [("color", &s.color), ("highlight", &s.highlight)] {
            if let Some(c) = c
                && parse_color(c).is_none()
            {
                self.problem(format!("{what} {c:?} is not a color"));
            }
        }
        if let Some(f) = &s.font
            && !font_name(f)
        {
            self.problem(format!("font {f:?} is not a font name"));
        }
        if let Some(l) = &s.link
            && !link(l)
        {
            self.problem(format!("link {l:?}: only http:, https: and mailto: links"));
        }
    }
}

/// A file name in the board's assets: no folders, no tricks.
pub fn asset_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._- ".contains(&b))
}

fn font_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_- ".contains(&b))
}

/// Links the reader may offer to open: the web and mail, nothing local.
pub(crate) fn link(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let scheme_ok = ["http://", "https://", "mailto:"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len());
    scheme_ok && s.len() <= 2048 && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{Align, Doc};

    fn para(style: Style) -> Doc {
        Doc::new(vec![Block::Para {
            align: Align::Left,
            runs: vec![Run::styled("x", style)],
        }])
    }

    #[test]
    fn links_only_to_the_web_and_mail() {
        for good in [
            "https://example.org/a?b=c",
            "http://x.y",
            "mailto:sam@example.org",
        ] {
            assert!(link(good), "{good}");
        }
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "https://a b",
            "ftp://x",
            "retrobbs://x",
            "data:text/html,x",
        ] {
            assert!(!link(bad), "{bad}");
            let doc = para(Style {
                link: Some(bad.into()),
                ..Style::default()
            });
            assert!(check(&doc).is_err(), "{bad}");
        }
    }

    #[test]
    fn images_only_from_the_board() {
        for bad in ["../secret.key", "/etc/passwd", "https://x/y.png", ".hidden", ""] {
            let doc = Doc::new(vec![Block::Image {
                source: Source::Asset(bad.into()),
                alt: String::new(),
                align: Align::Left,
            }]);
            assert!(check(&doc).is_err(), "{bad:?}");
        }
        assert!(asset_name("castle gate.png"));
    }

    #[test]
    fn colors_fonts_levels_and_text() {
        let bad_color = para(Style {
            color: Some("blurple".into()),
            ..Style::default()
        });
        assert!(check(&bad_color).is_err());
        let bad_font = para(Style {
            font: Some("../x".into()),
            ..Style::default()
        });
        assert!(check(&bad_font).is_err());
        let level = Doc::new(vec![Block::Heading {
            level: 4,
            align: Align::Left,
            runs: vec![],
        }]);
        assert!(check(&level).is_err());
        let control = Doc::new(vec![Block::Para {
            align: Align::Left,
            runs: vec![Run::plain("a\u{1b}[2Jb")],
        }]);
        assert!(check(&control).is_err());
        let code_tab = Doc::new(vec![Block::Code("a\tb\nc".into())]);
        assert!(check(&code_tab).is_ok());
    }

    #[test]
    fn nesting_is_capped() {
        let mut b = Block::Rule;
        for _ in 0..=MAX_DEPTH + 1 {
            b = Block::Quote(vec![b]);
        }
        assert!(check(&Doc::new(vec![b])).is_err());
        let deep = Doc::new(vec![Block::Item {
            list: crate::List::Bullet,
            depth: MAX_DEPTH as u8 + 1,
            align: Align::Left,
            runs: vec![],
        }]);
        assert!(check(&deep).is_err());
    }

    #[test]
    fn block_and_text_totals_are_capped() {
        let many = Doc::new(vec![Block::Rule; MAX_BLOCKS + 1]);
        assert!(check(&many).is_err());
        let long = Doc::new(vec![Block::Code("x".repeat(MAX_TEXT + 1))]);
        assert!(check(&long).is_err());
    }
}
