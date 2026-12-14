//! The editor's model driven like a keyboard would (plan-m4 4.3 "done when").
#![allow(clippy::unwrap_used)]

use retrobbs_rtext::edit::{Cursor, Editor, Flag, Form, Kind, Slot};
use retrobbs_rtext::{Align, Block, Doc, List, Run, Size, Source, Style, check, from_markdown, plain};

fn typed(text: &str) -> Editor {
    let mut e = Editor::default();
    e.type_text(text);
    e
}

fn bold() -> Style {
    Style {
        bold: true,
        ..Style::default()
    }
}

/// Selects `len` bytes from `offset` in block `block`.
fn select(e: &mut Editor, block: usize, offset: usize, len: usize) {
    e.set_cursor(Cursor::at(block, offset), false);
    e.set_cursor(Cursor::at(block, offset + len), true);
}

#[test]
fn typing_paragraphs_and_line_breaks() {
    let mut e = typed("Hello\nworld");
    e.line_break();
    e.type_text("again");
    let doc = e.to_doc();
    assert_eq!(plain(&doc), "Hello\nworld\nagain");
    assert_eq!(doc.blocks.len(), 2);
    check(&doc).unwrap();
}

#[test]
fn bold_by_selection_and_by_typing_style() {
    let mut e = typed("Make this bold");
    select(&mut e, 0, 10, 4);
    e.toggle(Flag::Bold);
    let doc = e.to_doc();
    assert_eq!(
        doc.blocks[0],
        Block::Para {
            align: Align::Left,
            runs: vec![Run::plain("Make this "), Run::styled("bold", bold())]
        }
    );
    // Toggling again takes it off.
    e.toggle(Flag::Bold);
    assert_eq!(
        e.to_doc().blocks[0],
        Block::Para {
            align: Align::Left,
            runs: vec![Run::plain("Make this bold")]
        }
    );

    // With nothing selected, the toolbar sets what is typed next.
    let mut e = typed("a ");
    e.toggle(Flag::Bold);
    e.type_text("b");
    e.toggle(Flag::Bold);
    e.type_text(" c");
    let Block::Para { runs, .. } = &e.to_doc().blocks[0] else {
        panic!()
    };
    assert_eq!(
        runs,
        &[Run::plain("a "), Run::styled("b", bold()), Run::plain(" c")]
    );
}

#[test]
fn colors_fonts_sizes_links_and_alignment() {
    let mut e = typed("one two three four");
    select(&mut e, 0, 0, 3);
    e.set_color(Some("red".into()));
    select(&mut e, 0, 4, 3);
    e.set_font(Some("mono".into()));
    e.set_size(Size::Large);
    select(&mut e, 0, 8, 5);
    e.set_link(Some("https://example.org".into()));
    e.set_highlight(Some("yellow".into()));
    e.set_align(Align::Center);
    let doc = e.to_doc();
    check(&doc).unwrap();
    let Block::Para { align, runs } = &doc.blocks[0] else {
        panic!()
    };
    assert_eq!(*align, Align::Center);
    assert_eq!(runs[0].style.color.as_deref(), Some("red"));
    assert_eq!(
        (runs[2].style.font.as_deref(), runs[2].style.size),
        (Some("mono"), Size::Large)
    );
    assert_eq!(runs[4].style.link.as_deref(), Some("https://example.org"));
    assert_eq!(runs[4].style.highlight.as_deref(), Some("yellow"));
    // The caret in the link, no selection: the link comes off.
    e.set_cursor(Cursor::at(0, 10), false);
    assert_eq!(e.link_here().as_deref(), Some("https://example.org"));
    e.set_link(None);
    let Block::Para { runs, .. } = &e.to_doc().blocks[0] else {
        panic!()
    };
    assert!(runs.iter().all(|r| r.style.link.is_none()));
}

#[test]
fn undo_and_redo() {
    let mut e = typed("one");
    e.type_text(" two");
    select(&mut e, 0, 0, 3);
    e.toggle(Flag::Italic);
    assert!(e.undo(), "the italic");
    assert_eq!(plain(&e.to_doc()), "one two");
    let Block::Para { runs, .. } = &e.to_doc().blocks[0] else {
        panic!()
    };
    assert!(!runs[0].style.italic);
    assert!(e.undo(), "\" two\"");
    assert_eq!(plain(&e.to_doc()), "one");
    assert!(e.redo());
    assert_eq!(plain(&e.to_doc()), "one two");
    assert!(e.redo());
    assert!(!e.redo());
    // Typing on in one place is one step.
    let mut e = typed("word");
    assert!(e.undo());
    assert!(e.to_doc().blocks.is_empty());
}

#[test]
fn markdown_shortcuts_while_typing() {
    let e = typed(
        "# Title\nSome **bold** and *italic* and ~~gone~~ and `code` text\n- one\ntwo\n\n1. first\n\n> quoted\n",
    );
    let doc = e.to_doc();
    check(&doc).unwrap();
    let b = &doc.blocks;
    assert!(matches!(&b[0], Block::Heading { level: 1, runs, .. } if runs[0].text == "Title"));
    let Block::Para { runs, .. } = &b[1] else {
        panic!("{:?}", b[1])
    };
    let find = |t: &str| runs.iter().find(|r| r.text == t).unwrap().style.clone();
    assert!(find("bold").bold);
    assert!(find("italic").italic);
    assert!(find("gone").strike);
    assert_eq!(find("code").font.as_deref(), Some("mono"));
    assert_eq!(
        runs.last().unwrap().text,
        " text",
        "typing after a mark is plain again"
    );
    assert!(matches!(&b[2], Block::Item { list: List::Bullet, runs, .. } if runs[0].text == "one"));
    assert!(matches!(&b[3], Block::Item { list: List::Bullet, runs, .. } if runs[0].text == "two"));
    // The empty item after "two" ended the list; "1. " started another.
    assert!(matches!(&b[4], Block::Item { list: List::Number, runs, .. } if runs[0].text == "first"));
    let Block::Quote(q) = &b[5] else {
        panic!("{:?}", b[5])
    };
    assert!(matches!(&q[0], Block::Para { runs, .. } if runs[0].text == "quoted"));
    // Undo gives back what was typed before a shortcut.
    let mut e = typed("**x**");
    e.undo();
    assert_eq!(plain(&e.to_doc()), "**x**");
    // Not marks: spaces inside, snake_case, a lone star.
    let e = typed("a * b * c snake_case_name 2*3");
    let Block::Para { runs, .. } = &e.to_doc().blocks[0] else {
        panic!()
    };
    assert_eq!(runs, &[Run::plain("a * b * c snake_case_name 2*3")]);
}

#[test]
fn rules_and_code_from_typing() {
    let e = typed("above\n---\n``` let x = 1;\nbelow");
    let doc = e.to_doc();
    assert_eq!(doc.blocks[1], Block::Rule);
    assert!(
        matches!(&doc.blocks[2], Block::Code(t) if t.starts_with("let x = 1;")),
        "{:?}",
        doc.blocks
    );
}

#[test]
fn enter_and_backspace_in_lists_and_quotes() {
    let mut e = typed("- one\n");
    e.indent(true);
    e.type_text("nested");
    let doc = e.to_doc();
    assert!(matches!(&doc.blocks[1], Block::Item { depth: 1, .. }));
    // Enter on an empty nested item goes up a level, then out of the list.
    e.enter();
    e.enter();
    assert_eq!(e.form_here(), Some(Form::Item(List::Bullet, 0)));
    e.enter();
    assert_eq!(e.form_here(), Some(Form::Para));
    // Backspace at the start of an item takes the bullet first, then joins.
    let mut e = typed("first\n- second");
    e.set_cursor(Cursor::at(1, 0), false);
    e.delete(false, false);
    assert_eq!(e.form_here(), Some(Form::Para));
    e.delete(false, false);
    assert_eq!(plain(&e.to_doc()), "firstsecond");
    assert_eq!(e.head, Cursor::at(0, 5));
    // Enter at the start of a heading pushes it down.
    let mut e = typed("# Head");
    e.set_cursor(Cursor::at(0, 0), false);
    e.enter();
    assert!(
        matches!(e.to_doc().blocks[0], Block::Heading { .. }),
        "the blank line is dropped when saved"
    );
    assert_eq!(e.blocks().len(), 2);
    // Quotes: on, and off with Backspace at the start.
    let mut e = typed("said");
    e.quote(true);
    assert!(matches!(&e.to_doc().blocks[0], Block::Quote(_)));
    e.set_cursor(Cursor::at(0, 0), false);
    e.delete(false, false);
    assert!(matches!(&e.to_doc().blocks[0], Block::Para { .. }));
}

#[test]
fn deleting_a_selection_across_blocks() {
    let mut e = typed("Alpha one\nBeta\nGamma two");
    e.set_cursor(Cursor::at(0, 5), false);
    e.set_cursor(Cursor::at(2, 5), true);
    e.delete(false, false);
    assert_eq!(plain(&e.to_doc()), "Alpha two");
    assert_eq!(e.head, Cursor::at(0, 5));
    // Copy keeps the shape: the end of one block and the start of another.
    let mut e = typed("Alpha one\n# Beta\nGamma");
    e.set_cursor(Cursor::at(0, 6), false);
    e.set_cursor(Cursor::at(2, 3), true);
    let copied = e.selected_doc();
    assert_eq!(plain(&copied), "one\nBeta\nGam");
    assert!(matches!(copied.blocks[1], Block::Heading { .. }));
}

#[test]
fn pasting_text_and_blocks() {
    let mut e = typed("Hello world");
    e.set_cursor(Cursor::at(0, 6), false);
    e.paste(&Doc::new(vec![Block::Para {
        align: Align::Left,
        runs: vec![Run::styled("big ", bold())],
    }]));
    assert_eq!(plain(&e.to_doc()), "Hello big world");
    assert_eq!(e.head, Cursor::at(0, 10));
    // Several paragraphs: the first and last join the text around.
    let mut e = typed("Hello world");
    e.set_cursor(Cursor::at(0, 6), false);
    e.paste(&from_markdown("one\n\n- two\n\nthree"));
    assert_eq!(plain(&e.to_doc()), "Hello one\n• two\nthreeworld");
    assert_eq!(e.head, Cursor::at(2, 5));
    // A quoted passage for a reply.
    let mut e = Editor::default();
    e.insert_quote(&from_markdown("They said **this**."));
    e.type_text("My answer.");
    let doc = e.to_doc();
    assert!(matches!(&doc.blocks[0], Block::Quote(q) if matches!(&q[0], Block::Para { .. })));
    assert_eq!(plain(&doc), "> They said this.\nMy answer.");
}

#[test]
fn rules_pictures_and_their_deletion() {
    let mut e = typed("before");
    e.insert_rule();
    e.type_text("after");
    e.insert_image(Source::Asset("gate.png".into()), "The gate".into());
    let doc = e.to_doc();
    check(&doc).unwrap();
    assert_eq!(doc.blocks[1], Block::Rule);
    assert!(matches!(&doc.blocks[3], Block::Image { source: Source::Asset(n), .. } if n == "gate.png"));
    // Backspace at the start of "after" removes the rule.
    e.set_cursor(Cursor::at(2, 0), false);
    e.delete(false, false);
    assert_eq!(e.to_doc().blocks.len(), 3);
    assert!(e.to_doc().blocks.iter().all(|b| *b != Block::Rule));
    // On the picture, Delete removes it.
    let pic = e
        .blocks()
        .iter()
        .position(|b| matches!(b.kind, Kind::Image { .. }))
        .unwrap();
    e.set_cursor(Cursor::at(pic, 0), false);
    e.delete(true, false);
    assert!(!e.to_doc().blocks.iter().any(|b| matches!(b, Block::Image { .. })));
    // Typing on a rule starts a paragraph after it.
    let mut e = typed("x");
    e.insert_rule();
    e.set_cursor(Cursor::at(1, 0), false);
    e.type_text("y");
    assert_eq!(plain(&e.to_doc()), "x\n----\ny");
}

#[test]
fn tables() {
    let mut e = typed("Scores");
    e.insert_table(2, 2, true);
    assert!(e.in_table());
    e.type_text("Name");
    e.indent(true);
    e.type_text("Points");
    e.indent(true);
    e.type_text("Ann");
    e.indent(true);
    e.type_text("12");
    // Tab in the last cell adds a row.
    e.indent(true);
    e.type_text("Sam");
    e.add_column();
    e.indent(true);
    e.type_text("x");
    let doc = e.to_doc();
    check(&doc).unwrap();
    let Block::Table { header, rows } = &doc.blocks[1] else {
        panic!("{:?}", doc.blocks)
    };
    assert!(*header);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].len(), 3, "a column was added after the first");
    let cell = |r: usize, c: usize| rows[r][c].iter().map(|x| x.text.as_str()).collect::<String>();
    assert_eq!(
        (
            cell(0, 0),
            cell(0, 2),
            cell(1, 0),
            cell(1, 2),
            cell(2, 0),
            cell(2, 1)
        ),
        (
            "Name".into(),
            "Points".into(),
            "Ann".into(),
            "12".into(),
            "Sam".into(),
            "x".into()
        )
    );
    // Enter in a cell is a line break in the cell.
    e.enter();
    assert!(e.in_table());
    e.delete_row();
    let Block::Table { rows, .. } = &e.to_doc().blocks[1] else {
        panic!()
    };
    assert_eq!(rows.len(), 2);
    e.delete_column();
    e.toggle_header();
    let Block::Table { header, rows } = &e.to_doc().blocks[1] else {
        panic!()
    };
    assert!(!*header && rows[0].len() == 2);
    // A selection from outside into the table takes the whole table.
    e.set_cursor(Cursor::at(0, 3), false);
    e.set_cursor(
        Cursor {
            slot: Slot {
                block: 1,
                cell: Some((0, 1)),
            },
            offset: 1,
        },
        true,
    );
    e.delete(false, false);
    assert!(!e.to_doc().blocks.iter().any(|b| matches!(b, Block::Table { .. })));
    assert_eq!(plain(&e.to_doc()), "Sco");
}

#[test]
fn round_trip_through_the_editor() {
    let md = "# Rules\n\nBe **kind**.\n\n- one\n  - nested\n\n> quoted\n> > deeper\n\n```\ncode\n```\n\n---\n\n![Gate](gate.png)\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
    let doc = from_markdown(md);
    let e = Editor::new(&doc);
    assert_eq!(e.to_doc(), doc, "nothing lost on the way in and out");
}

#[test]
fn moving_by_words_and_across_blocks() {
    let mut e = typed("one two\nthree");
    e.set_cursor(Cursor::at(0, 0), false);
    e.move_by(true, true, false);
    assert_eq!(e.head, Cursor::at(0, 4));
    e.move_by(true, true, false);
    assert_eq!(e.head, Cursor::at(0, 7));
    e.move_by(true, false, false);
    assert_eq!(
        e.head,
        Cursor::at(1, 0),
        "right from the end goes to the next block"
    );
    e.move_by(false, true, true);
    assert_eq!(e.selection(), (Cursor::at(0, 7), Cursor::at(1, 0)));
    assert_eq!(e.word_at(Cursor::at(0, 5)), 4..7);
    // Word delete.
    let mut e = typed("one two three");
    e.delete(false, true);
    assert_eq!(plain(&e.to_doc()), "one two ");
}

#[test]
fn spelling_fix_keeps_the_style() {
    let mut e = typed("a ");
    e.toggle(Flag::Bold);
    e.type_text("wierd");
    let slot = e.head.slot;
    e.replace(slot, 2..7, "weird");
    let Block::Para { runs, .. } = &e.to_doc().blocks[0] else {
        panic!()
    };
    assert_eq!(runs[1], Run::styled("weird", bold()));
}
