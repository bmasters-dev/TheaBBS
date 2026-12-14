//! RetroBBS rich text (docs/content.md §1, D-29): the document model, its two
//! stored forms (RON for `.rtext` files, CBOR for the database and mail
//! envelopes), the checks every document passes before it is shown, the
//! plain-text copy, placeholders and Markdown import.
//!
//! No I/O here: callers read and write the bytes.

mod check;
pub mod edit;
mod markdown;
mod plain;
pub mod runs;

/// Whether a board picture name is acceptable (no folders, no leading dot).
pub use check::asset_name as picture_name;
pub use check::check;
pub use markdown::from_markdown;
pub use plain::plain;

use retrobbs_screen::placeholder::{self, Values};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The format version this build writes. Older versions are read; newer
/// ones are refused, so a document is never shown half-understood.
pub const VERSION: u32 = 1;

/// Largest encoded document, RON or CBOR: under the protocol's largest
/// message, with room for the envelope around it.
pub const MAX_BYTES: usize = 900 * 1024;
/// Most blocks in a document, counting those inside quotes.
pub const MAX_BLOCKS: usize = 20_000;
/// Deepest nesting: quotes inside quotes plus list depth.
pub const MAX_DEPTH: usize = 8;
/// Most text in a document, in bytes.
pub const MAX_TEXT: usize = 512 * 1024;
/// Largest table.
pub const MAX_TABLE_ROWS: usize = 1000;
pub const MAX_TABLE_COLUMNS: usize = 32;

/// A document: a list of blocks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Doc {
    pub version: u32,
    #[serde(default)]
    pub blocks: Vec<Block>,
}

impl Default for Doc {
    fn default() -> Self {
        Doc {
            version: VERSION,
            blocks: Vec::new(),
        }
    }
}

/// One block of a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Para {
        #[serde(default, skip_serializing_if = "Align::is_left")]
        align: Align,
        runs: Vec<Run>,
    },
    /// Levels 1 to 3.
    Heading {
        level: u8,
        #[serde(default, skip_serializing_if = "Align::is_left")]
        align: Align,
        runs: Vec<Run>,
    },
    /// A list item; `depth` 0 is the outermost list. Numbers are counted by
    /// the reader from consecutive numbered items at the same depth.
    Item {
        #[serde(default)]
        list: List,
        #[serde(default)]
        depth: u8,
        #[serde(default, skip_serializing_if = "Align::is_left")]
        align: Align,
        runs: Vec<Run>,
    },
    Quote(Vec<Block>),
    /// Preformatted text, shown as written in the monospaced face.
    Code(String),
    Rule,
    Image {
        source: Source,
        #[serde(default)]
        alt: String,
        #[serde(default, skip_serializing_if = "Align::is_left")]
        align: Align,
    },
    /// Rows of cells, each cell a list of runs.
    Table {
        #[serde(default)]
        header: bool,
        rows: Vec<Vec<Vec<Run>>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum List {
    #[default]
    Bullet,
    Number,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Left,
    #[serde(alias = "Centre")]
    Center,
    Right,
    Justify,
}

impl Align {
    fn is_left(&self) -> bool {
        *self == Align::Left
    }
}

/// Where an image comes from: never outside the board (content.md §1.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// A file in the board's assets.
    Asset(String),
    /// An attachment of the message holding the document, by index.
    Attachment(u32),
}

/// A run of text in one style.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    #[serde(default, skip_serializing_if = "Style::is_plain")]
    pub style: Style,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Run {
        Run {
            text: text.into(),
            style: Style::default(),
        }
    }

    pub fn styled(text: impl Into<String>, style: Style) -> Run {
        Run {
            text: text.into(),
            style,
        }
    }
}

/// How a run looks. Everything is optional so plain text stays short.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    /// A color as screens write them: `"#rrggbb"` or a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(alias = "colour")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
    /// A logical face (`serif`, `sans`, `mono`, …) or a board font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Size::is_normal")]
    pub size: Size,
    /// `http:`, `https:` or `mailto:`; the reader shows it before opening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl Style {
    pub fn is_plain(&self) -> bool {
        *self == Style::default()
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Text sizes: a few named steps, not free points (content.md §1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
    Larger,
    Huge,
}

impl Size {
    fn is_normal(&self) -> bool {
        *self == Size::Normal
    }

    /// The size as a multiple of the reader's normal size.
    pub fn scale(self) -> f32 {
        match self {
            Size::Small => 0.85,
            Size::Normal => 1.0,
            Size::Large => 1.25,
            Size::Larger => 1.6,
            Size::Huge => 2.2,
        }
    }
}

/// `.rtext` files write `color: "red"`, not `color: Some("red")`.
fn ron_options() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("document is {0} bytes; at most {MAX_BYTES}")]
    TooBig(usize),
    #[error("not a document: {0}")]
    Ron(String),
    #[error("not a document: {0}")]
    Cbor(String),
    #[error("document format version {0} is newer than this build reads ({VERSION})")]
    Version(u32),
    #[error("{}", .0.join("; "))]
    Invalid(Vec<String>),
}

impl Doc {
    pub fn new(blocks: Vec<Block>) -> Doc {
        Doc {
            version: VERSION,
            blocks,
        }
    }

    /// Reads a `.rtext` file's text and checks it.
    pub fn from_ron(s: &str) -> Result<Doc, Error> {
        if s.len() > MAX_BYTES {
            return Err(Error::TooBig(s.len()));
        }
        let doc: Doc = ron_options().from_str(s).map_err(|e| Error::Ron(e.to_string()))?;
        doc.checked()
    }

    /// The `.rtext` form.
    pub fn to_ron(&self) -> String {
        let cfg = ron::ser::PrettyConfig::new()
            .struct_names(false)
            .indentor("  ")
            .depth_limit(2);
        // A document is plain data; writing it cannot fail.
        ron_options().to_string_pretty(self, cfg).unwrap_or_default()
    }

    /// Reads the CBOR form and checks it.
    pub fn from_cbor(bytes: &[u8]) -> Result<Doc, Error> {
        if bytes.len() > MAX_BYTES {
            return Err(Error::TooBig(bytes.len()));
        }
        let doc: Doc = ciborium::from_reader(bytes).map_err(|e| Error::Cbor(e.to_string()))?;
        doc.checked()
    }

    /// The CBOR form.
    pub fn to_cbor(&self) -> Vec<u8> {
        let mut out = Vec::new();
        // Writing to a Vec cannot fail.
        let _ = ciborium::into_writer(self, &mut out);
        out
    }

    fn checked(self) -> Result<Doc, Error> {
        if self.version > VERSION {
            return Err(Error::Version(self.version));
        }
        check(&self).map_err(Error::Invalid)?;
        Ok(self)
    }

    /// Fills placeholders (`{bbs.users}`) inside text runs only, so a value
    /// never becomes formatting or a link (expressions.md §4). Code blocks,
    /// links and image names are left as written. Unknown placeholders stay
    /// and are added to `unknown`.
    pub fn fill(&mut self, values: &dyn Values, unknown: &mut Vec<String>) {
        fn runs(runs: &mut [Run], values: &dyn Values, unknown: &mut Vec<String>) {
            for r in runs {
                if r.text.contains('{') || r.text.contains('}') {
                    r.text = placeholder::fill(&r.text, values, unknown);
                }
            }
        }
        fn blocks(list: &mut [Block], values: &dyn Values, unknown: &mut Vec<String>) {
            for b in list {
                match b {
                    Block::Para { runs: r, .. }
                    | Block::Heading { runs: r, .. }
                    | Block::Item { runs: r, .. } => runs(r, values, unknown),
                    Block::Quote(inner) => blocks(inner, values, unknown),
                    Block::Table { rows, .. } => {
                        for cell in rows.iter_mut().flatten() {
                            runs(cell, values, unknown);
                        }
                    }
                    Block::Code(_) | Block::Rule | Block::Image { .. } => {}
                }
            }
        }
        blocks(&mut self.blocks, values, unknown);
    }

    /// The board pictures the document shows, each name once, in order.
    pub fn pictures(&self) -> Vec<&str> {
        fn walk<'d>(list: &'d [Block], out: &mut Vec<&'d str>) {
            for b in list {
                match b {
                    Block::Image {
                        source: Source::Asset(n),
                        ..
                    } if !out.contains(&n.as_str()) => out.push(n),
                    Block::Quote(inner) => walk(inner, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.blocks, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    struct V;
    impl Values for V {
        fn value(&self, name: &str, _: Option<&str>) -> Option<String> {
            match name {
                "user.handle" => Some("{bbs.users} **x** [a](http://e)".into()),
                "bbs.users" => Some("12".into()),
                _ => None,
            }
        }
    }

    #[test]
    fn placeholders_fill_inside_runs_only() {
        let mut doc = Doc::new(vec![
            Block::Para {
                align: Align::Left,
                runs: vec![
                    Run::plain("Hi {user.handle}, {{literal}} {nope}"),
                    Run::styled(
                        "{bbs.users} callers",
                        Style {
                            link: Some("https://example.org/{bbs.users}".into()),
                            ..Style::default()
                        },
                    ),
                ],
            },
            Block::Code("{bbs.users}".into()),
        ]);
        let mut unknown = Vec::new();
        doc.fill(&V, &mut unknown);
        let Block::Para { runs, .. } = &doc.blocks[0] else {
            panic!()
        };
        // The value goes in as text: not filled again, not formatting.
        assert_eq!(
            runs[0].text,
            "Hi {bbs.users} **x** [a](http://e), {literal} {nope}"
        );
        assert!(runs[0].style.is_plain());
        assert_eq!(runs[1].text, "12 callers");
        assert_eq!(
            runs[1].style.link.as_deref(),
            Some("https://example.org/{bbs.users}")
        );
        assert_eq!(doc.blocks[1], Block::Code("{bbs.users}".into()));
        assert_eq!(unknown, vec!["nope".to_string()]);
    }

    #[test]
    fn newer_versions_are_refused() {
        let e = Doc::from_ron("(version: 2, blocks: [])").unwrap_err();
        assert!(matches!(e, Error::Version(2)), "{e}");
        let doc = Doc::from_ron("(version: 1)").unwrap();
        assert!(doc.blocks.is_empty());
    }

    #[test]
    fn oversized_input_is_refused_before_parsing() {
        let big = " ".repeat(MAX_BYTES + 1);
        assert!(matches!(Doc::from_ron(&big), Err(Error::TooBig(_))));
        assert!(matches!(Doc::from_cbor(big.as_bytes()), Err(Error::TooBig(_))));
    }
}
