//! Markdown import (content.md §1.2) with `pulldown-cmark`. HTML in the
//! Markdown is dropped; links that the checks would refuse become plain
//! text; images are kept only if they name a board asset.

use crate::check::{asset_name, link};
use crate::{Align, Block, Doc, List, Run, Source, Style};
use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Converts Markdown to a document. The result still goes through
/// [`crate::check`] before it is stored.
pub fn from_markdown(md: &str) -> Doc {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut im = Importer::default();
    for ev in Parser::new_ext(md, opts) {
        im.event(ev);
    }
    im.flush();
    while im.quotes.len() > 1 {
        im.end_quote();
    }
    Doc::new(im.quotes.pop().unwrap_or_default())
}

#[derive(Clone, Copy)]
enum Kind {
    Para,
    Heading(u8),
    Item(List, u8),
}

struct Table {
    align: Vec<Alignment>,
    header: bool,
    rows: Vec<Vec<Vec<Run>>>,
}

struct Importer {
    /// Block lists: the document at the bottom, one more per open quote.
    quotes: Vec<Vec<Block>>,
    lists: Vec<List>,
    styles: Vec<Style>,
    cur: Option<(Kind, Vec<Run>)>,
    /// An item that has had its first paragraph: later ones are paragraphs.
    item_used: bool,
    code: Option<String>,
    image: Option<(String, String)>,
    table: Option<Table>,
}

impl Default for Importer {
    fn default() -> Self {
        Importer {
            quotes: vec![Vec::new()],
            lists: Vec::new(),
            styles: vec![Style::default()],
            cur: None,
            item_used: false,
            code: None,
            image: None,
            table: None,
        }
    }
}

impl Importer {
    fn style(&self) -> Style {
        self.styles.last().cloned().unwrap_or_default()
    }

    fn push_style(&mut self, f: impl FnOnce(&mut Style)) {
        let mut s = self.style();
        f(&mut s);
        self.styles.push(s);
    }

    fn pop_style(&mut self) {
        if self.styles.len() > 1 {
            self.styles.pop();
        }
    }

    fn out(&mut self) -> &mut Vec<Block> {
        if self.quotes.is_empty() {
            self.quotes.push(Vec::new());
        }
        let n = self.quotes.len() - 1;
        &mut self.quotes[n]
    }

    fn flush(&mut self) {
        if let Some((kind, runs)) = self.cur.take() {
            let align = Align::Left;
            let block = match kind {
                Kind::Para if runs.is_empty() => return,
                Kind::Para => Block::Para { align, runs },
                Kind::Heading(level) => Block::Heading { level, align, runs },
                Kind::Item(list, depth) => Block::Item {
                    list,
                    depth,
                    align,
                    runs,
                },
            };
            self.out().push(block);
        }
    }

    fn start(&mut self, kind: Kind) {
        self.flush();
        self.cur = Some((kind, Vec::new()));
    }

    fn end_quote(&mut self) {
        self.flush();
        if self.quotes.len() > 1 {
            let inner = self.quotes.pop().unwrap_or_default();
            self.out().push(Block::Quote(inner));
        }
    }

    fn text(&mut self, text: &str, style: Style) {
        if let Some(code) = &mut self.code {
            code.push_str(text);
            return;
        }
        if let Some((_, alt)) = &mut self.image {
            alt.push_str(text);
            return;
        }
        let runs = if let Some(t) = &mut self.table {
            match t.rows.last_mut().and_then(|r| r.last_mut()) {
                Some(cell) => cell,
                None => return,
            }
        } else {
            if self.cur.is_none() {
                self.start(Kind::Para);
            }
            match &mut self.cur {
                Some((_, runs)) => runs,
                None => return,
            }
        };
        match runs.last_mut() {
            Some(last) if last.style == style => last.text.push_str(text),
            _ => runs.push(Run::styled(text, style)),
        }
    }

    fn event(&mut self, ev: Event) {
        match ev {
            Event::Start(tag) => self.open(tag),
            Event::End(tag) => self.close(tag),
            Event::Text(t) => {
                let s = self.style();
                self.text(&t, s);
            }
            Event::Code(t) => {
                let mut s = self.style();
                s.font = Some("mono".into());
                self.text(&t, s);
            }
            Event::SoftBreak => {
                let s = self.style();
                self.text(" ", s);
            }
            Event::HardBreak => {
                let s = self.style();
                self.text("\n", s);
            }
            Event::Rule => {
                self.flush();
                self.out().push(Block::Rule);
            }
            // HTML, footnotes, math and the rest: dropped.
            _ => {}
        }
    }

    fn open(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                if matches!(self.cur, Some((Kind::Item(..), _))) && !self.item_used {
                    self.item_used = true;
                } else if self.table.is_none() {
                    self.start(Kind::Para);
                }
            }
            Tag::Heading { level, .. } => {
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                };
                self.start(Kind::Heading(level));
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.quotes.push(Vec::new());
            }
            Tag::CodeBlock(_) => {
                self.flush();
                self.code = Some(String::new());
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(if first.is_some() {
                    List::Number
                } else {
                    List::Bullet
                });
            }
            Tag::Item => {
                let list = self.lists.last().copied().unwrap_or_default();
                let depth = self.lists.len().saturating_sub(1).min(u8::MAX as usize) as u8;
                self.start(Kind::Item(list, depth));
                self.item_used = false;
            }
            Tag::Emphasis => self.push_style(|s| s.italic = true),
            Tag::Strong => self.push_style(|s| s.bold = true),
            Tag::Strikethrough => self.push_style(|s| s.strike = true),
            Tag::Link { dest_url, .. } => {
                let url = dest_url.to_string();
                self.push_style(|s| {
                    if link(&url) {
                        s.link = Some(url);
                    }
                });
            }
            Tag::Image { dest_url, .. } => {
                self.flush();
                self.image = Some((dest_url.to_string(), String::new()));
            }
            Tag::Table(align) => {
                self.flush();
                self.table = Some(Table {
                    align,
                    header: false,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(t) = &mut self.table {
                    t.header |= t.rows.is_empty() && matches!(tag, Tag::TableHead);
                    t.rows.push(Vec::new());
                }
            }
            Tag::TableCell => {
                if let Some(row) = self.table.as_mut().and_then(|t| t.rows.last_mut()) {
                    row.push(Vec::new());
                }
            }
            _ => {}
        }
    }

    fn close(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                if !matches!(self.cur, Some((Kind::Item(..), _))) {
                    self.flush();
                }
            }
            TagEnd::Heading(_) | TagEnd::Item => self.flush(),
            TagEnd::BlockQuote(_) => self.end_quote(),
            TagEnd::CodeBlock => {
                if let Some(mut code) = self.code.take() {
                    if code.ends_with('\n') {
                        code.pop();
                    }
                    self.out().push(Block::Code(code));
                }
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => self.pop_style(),
            TagEnd::Image => {
                if let Some((dest, alt)) = self.image.take() {
                    if asset_name(&dest) {
                        self.out().push(Block::Image {
                            source: Source::Asset(dest),
                            alt,
                            align: Align::Left,
                        });
                    } else if !alt.is_empty() {
                        // Not a board image: keep its description as text.
                        let s = self.style();
                        self.text(&format!("[{alt}]"), s);
                    }
                }
            }
            TagEnd::Table => {
                if let Some(t) = self.table.take() {
                    // Markdown column alignment is not kept: cells are runs.
                    let _ = t.align;
                    self.out().push(Block::Table {
                        header: t.header,
                        rows: t.rows,
                    });
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::check;

    #[test]
    fn imports_every_kind_of_block() {
        let md = "# Rules\n\nBe **kind** and *calm*, ~~rude~~ `never`.\n\n\
                  - one\n- two\n  1. nested\n\n> quoted\n> > deeper\n\n\
                  ```\ncode {x}\n```\n\n---\n\n![The gate](gate.png)\n\n\
                  | a | b |\n|---|---|\n| 1 | 2 |\n\n\
                  [site](https://example.org) [bad](javascript:alert(1)) <b>html</b>\n\n\
                  ![far](https://x.y/z.png)\n";
        let doc = from_markdown(md);
        check(&doc).unwrap();
        let b = &doc.blocks;
        assert!(matches!(&b[0], Block::Heading { level: 1, runs, .. } if runs[0].text == "Rules"));
        let Block::Para { runs, .. } = &b[1] else {
            panic!("{:?}", b[1])
        };
        let text: Vec<_> = runs.iter().map(|r| (r.text.as_str(), r.style.clone())).collect();
        assert_eq!(text[0].0, "Be ");
        assert!(text[1].1.bold && text[1].0 == "kind");
        assert!(text[3].1.italic && text[3].0 == "calm");
        assert!(text[5].1.strike);
        assert_eq!(text[7].1.font.as_deref(), Some("mono"));
        assert!(
            matches!(&b[2], Block::Item { list: List::Bullet, depth: 0, runs, .. } if runs[0].text == "one")
        );
        assert!(matches!(
            &b[3],
            Block::Item {
                list: List::Bullet,
                depth: 0,
                ..
            }
        ));
        assert!(
            matches!(&b[4], Block::Item { list: List::Number, depth: 1, runs, .. } if runs[0].text == "nested")
        );
        let Block::Quote(q) = &b[5] else {
            panic!("{:?}", b[5])
        };
        assert!(matches!(&q[0], Block::Para { .. }));
        assert!(matches!(&q[1], Block::Quote(_)));
        assert_eq!(b[6], Block::Code("code {x}".into()));
        assert_eq!(b[7], Block::Rule);
        assert!(
            matches!(&b[8], Block::Image { source: Source::Asset(n), alt, .. } if n == "gate.png" && alt == "The gate")
        );
        assert!(
            matches!(&b[9], Block::Table { header: true, rows, .. } if rows.len() == 2 && rows[1][1][0].text == "2")
        );
        let Block::Para { runs, .. } = &b[10] else {
            panic!("{:?}", b[10])
        };
        assert_eq!(runs[0].style.link.as_deref(), Some("https://example.org"));
        assert!(
            runs.iter()
                .filter(|r| r.text.contains("bad"))
                .all(|r| r.style.link.is_none())
        );
        assert!(!runs.iter().any(|r| r.text.contains("<b>")));
        let Block::Para { runs, .. } = &b[11] else {
            panic!("{:?}", b[11])
        };
        assert_eq!(runs[0].text, "[far]");
    }
}
