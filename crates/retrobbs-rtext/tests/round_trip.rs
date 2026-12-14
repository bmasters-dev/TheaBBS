//! Every block and style survives RON and CBOR (plan-m4 4.2 "done when").
#![allow(clippy::unwrap_used)]

use retrobbs_rtext::{Align, Block, Doc, List, Run, Size, Source, Style};

fn every_style() -> Vec<Run> {
    let mut runs = vec![Run::plain("plain {bbs.users} ")];
    let styles = [
        Style {
            bold: true,
            ..Style::default()
        },
        Style {
            italic: true,
            underline: true,
            strike: true,
            ..Style::default()
        },
        Style {
            color: Some("#ff8000".into()),
            highlight: Some("navy".into()),
            ..Style::default()
        },
        Style {
            font: Some("mono".into()),
            size: Size::Huge,
            ..Style::default()
        },
        Style {
            size: Size::Small,
            link: Some("https://example.org/a?b=c".into()),
            ..Style::default()
        },
    ];
    for (i, s) in styles.into_iter().enumerate() {
        runs.push(Run::styled(format!("run {i}\n"), s));
    }
    runs
}

fn everything() -> Doc {
    let r = every_style;
    let mut blocks = vec![
        Block::Heading {
            level: 1,
            align: Align::Center,
            runs: r(),
        },
        Block::Heading {
            level: 3,
            align: Align::Right,
            runs: r(),
        },
        Block::Para {
            align: Align::Justify,
            runs: r(),
        },
    ];
    for (list, depth) in [(List::Bullet, 0), (List::Number, 1), (List::Number, 2)] {
        blocks.push(Block::Item {
            list,
            depth,
            align: Align::Left,
            runs: r(),
        });
    }
    blocks.push(Block::Quote(vec![
        Block::Para {
            align: Align::Left,
            runs: r(),
        },
        Block::Quote(vec![Block::Rule]),
    ]));
    blocks.push(Block::Code("fn main() {\n\tprintln!(\"{}\");\n}".into()));
    blocks.push(Block::Rule);
    blocks.push(Block::Image {
        source: Source::Asset("gate.png".into()),
        alt: "The gate".into(),
        align: Align::Center,
    });
    blocks.push(Block::Image {
        source: Source::Attachment(2),
        alt: String::new(),
        align: Align::Left,
    });
    blocks.push(Block::Table {
        header: true,
        rows: vec![vec![r(), vec![Run::plain("b")]], vec![vec![], r()]],
    });
    Doc::new(blocks)
}

#[test]
fn every_block_and_style_round_trips_through_ron() {
    let doc = everything();
    retrobbs_rtext::check(&doc).unwrap();
    let ron = doc.to_ron();
    let back = Doc::from_ron(&ron).unwrap();
    assert_eq!(back, doc, "{ron}");
}

#[test]
fn every_block_and_style_round_trips_through_cbor() {
    let doc = everything();
    let back = Doc::from_cbor(&doc.to_cbor()).unwrap();
    assert_eq!(back, doc);
}

#[test]
fn hand_written_rtext_reads() {
    let src = r##"(
  version: 1,
  blocks: [
    Heading(level: 1, align: Center, runs: [(text: "House rules")]),
    Para(runs: [(text: "Be "), (text: "kind", style: (bold: true, color: "yellow"))]),
    Item(list: Number, runs: [(text: "No spam")]),
    Rule,
    Code("as is"),
  ],
)"##;
    let doc = Doc::from_ron(src).unwrap();
    assert_eq!(doc.blocks.len(), 5);
    assert_eq!(
        retrobbs_rtext::plain(&doc),
        "House rules\nBe kind\n1. No spam\n----\nas is"
    );
}

#[test]
fn bad_documents_are_refused_with_reasons() {
    let src = r#"(version: 1, blocks: [Para(runs: [(text: "x", style: (link: "file:///etc/passwd"))])])"#;
    let e = Doc::from_ron(src).unwrap_err().to_string();
    assert!(e.contains("only http:, https: and mailto:"), "{e}");
    let e = Doc::from_ron("(version: 1, blocks: [Para(runs: [(text: 1)])])").unwrap_err();
    assert!(e.to_string().starts_with("not a document"), "{e}");
    let mut bytes = Doc::new(vec![Block::Rule]).to_cbor();
    bytes.truncate(bytes.len() - 1);
    assert!(Doc::from_cbor(&bytes).is_err());
}

#[test]
fn british_keywords_from_older_files_still_read() {
    let old = r#"(version: 1, blocks: [Para(align: Centre, runs: [(text: "x", style: (colour: "red"))])])"#;
    let new = old.replace("colour", "color").replace("Centre", "Center");
    assert_eq!(Doc::from_ron(old).unwrap(), Doc::from_ron(&new).unwrap());
}
