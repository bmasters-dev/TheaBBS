//! The plain-text copy of a document, for search, notifications and
//! previews (content.md §1.3).

use crate::{Block, Doc, List, Run};

/// The document as plain text: one paragraph per block, lists with bullets
/// or numbers, quotes with `> `, tables with ` | ` between cells.
pub fn plain(doc: &Doc) -> String {
    let mut out = Vec::new();
    blocks(&doc.blocks, &mut out);
    out.join("\n")
}

fn runs(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

fn blocks(list: &[Block], out: &mut Vec<String>) {
    // Item numbers by depth, reset by anything that is not a numbered item.
    let mut numbers: Vec<u32> = Vec::new();
    for b in list {
        match b {
            Block::Item {
                list: List::Number,
                depth,
                ..
            } => {
                let d = *depth as usize;
                numbers.resize(d + 1, 0);
                numbers[d] += 1;
            }
            Block::Item { depth, .. } => numbers.truncate(*depth as usize),
            _ => numbers.clear(),
        }
        match b {
            Block::Para { runs: r, .. } | Block::Heading { runs: r, .. } => out.push(runs(r)),
            Block::Item {
                list, depth, runs: r, ..
            } => {
                let indent = "  ".repeat(*depth as usize);
                let mark = match list {
                    List::Bullet => "•".to_string(),
                    List::Number => format!("{}.", numbers.last().copied().unwrap_or(1)),
                };
                out.push(format!("{indent}{mark} {}", runs(r)));
            }
            Block::Quote(inner) => {
                let mut q = Vec::new();
                blocks(inner, &mut q);
                for line in q.join("\n").lines() {
                    out.push(format!("> {line}"));
                }
            }
            Block::Code(text) => out.push(text.clone()),
            Block::Rule => out.push("----".into()),
            Block::Image { alt, .. } => {
                if !alt.is_empty() {
                    out.push(format!("[{alt}]"));
                }
            }
            Block::Table { rows, .. } => {
                for row in rows {
                    out.push(row.iter().map(|c| runs(c)).collect::<Vec<_>>().join(" | "));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Align, Source};

    #[test]
    fn plain_copy() {
        let item = |list, depth, t: &str| Block::Item {
            list,
            depth,
            align: Align::Left,
            runs: vec![Run::plain(t)],
        };
        let doc = Doc::new(vec![
            Block::Heading {
                level: 1,
                align: Align::Center,
                runs: vec![Run::plain("House "), Run::plain("rules")],
            },
            item(List::Number, 0, "Be kind"),
            item(List::Bullet, 1, "even to sysops"),
            item(List::Number, 0, "No spam"),
            Block::Quote(vec![Block::Para {
                align: Align::Left,
                runs: vec![Run::plain("said\nso")],
            }]),
            Block::Rule,
            Block::Image {
                source: Source::Asset("gate.png".into()),
                alt: "The gate".into(),
                align: Align::Left,
            },
            Block::Table {
                header: true,
                rows: vec![vec![vec![Run::plain("a")], vec![Run::plain("b")]]],
            },
        ]);
        assert_eq!(
            plain(&doc),
            "House rules\n1. Be kind\n  • even to sysops\n2. No spam\n> said\n> so\n----\n[The gate]\na | b"
        );
    }
}
