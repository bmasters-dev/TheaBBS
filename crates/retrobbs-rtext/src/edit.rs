//! The editor's model (content.md §1.2, plan-m4 4.3): a document as a flat
//! list of blocks, each with a quote depth, a caret and a selection, and
//! the edits the toolbar, the keyboard and Markdown shortcuts make. No
//! drawing here: the terminal lays the text out and moves the caret up and
//! down lines; everything else is tested on its own.

use crate::runs;
use crate::{
    Align, Block, Doc, List, MAX_DEPTH, MAX_TABLE_COLUMNS, MAX_TABLE_ROWS, Run, Size, Source, Style,
};
use std::ops::Range;

/// One block of the editor's document.
#[derive(Debug, Clone, PartialEq)]
pub struct EBlock {
    /// How many quotes it sits in.
    pub quote: u8,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text {
        form: Form,
        align: Align,
        runs: Vec<Run>,
    },
    Code(String),
    Rule,
    Image {
        source: Source,
        alt: String,
        align: Align,
    },
    Table {
        header: bool,
        rows: Vec<Vec<Vec<Run>>>,
    },
}

/// What kind of text block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Para,
    Heading(u8),
    Item(List, u8),
}

/// A place text can go: a block, or a cell of a table block. Rules and
/// pictures are places too, of no length: the caret sits on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Slot {
    pub block: usize,
    pub cell: Option<(usize, usize)>,
}

impl Slot {
    pub fn block(block: usize) -> Slot {
        Slot { block, cell: None }
    }
}

/// A position: a slot and a byte offset into its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cursor {
    pub slot: Slot,
    pub offset: usize,
}

impl Cursor {
    pub fn at(block: usize, offset: usize) -> Cursor {
        Cursor {
            slot: Slot::block(block),
            offset,
        }
    }
}

/// The on/off styles the toolbar toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Bold,
    Italic,
    Underline,
    Strike,
}

impl Flag {
    fn get(self, s: &Style) -> bool {
        match self {
            Flag::Bold => s.bold,
            Flag::Italic => s.italic,
            Flag::Underline => s.underline,
            Flag::Strike => s.strike,
        }
    }

    fn set(self, s: &mut Style, on: bool) {
        match self {
            Flag::Bold => s.bold = on,
            Flag::Italic => s.italic = on,
            Flag::Underline => s.underline = on,
            Flag::Strike => s.strike = on,
        }
    }
}

/// What text in a slot is.
enum Content<'a> {
    Runs(&'a mut Vec<Run>),
    Code(&'a mut String),
    None,
}

#[derive(Debug, Clone)]
struct Snapshot {
    blocks: Vec<EBlock>,
    head: Cursor,
    anchor: Cursor,
}

/// How the last edit was made, so a run of typing undoes in one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    Other,
    Typing(Slot),
}

const UNDO_STEPS: usize = 300;

/// The editor's document, caret and history.
#[derive(Debug, Clone)]
pub struct Editor {
    blocks: Vec<EBlock>,
    /// The caret; the selection runs from `anchor` to `head`.
    pub head: Cursor,
    pub anchor: Cursor,
    /// Style for the next text typed, set by the toolbar with nothing
    /// selected; forgotten when the caret moves.
    typing: Option<Style>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last: Last,
}

impl Default for Editor {
    fn default() -> Self {
        Editor::new(&Doc::default())
    }
}

fn para(quote: u8, runs: Vec<Run>) -> EBlock {
    EBlock {
        quote,
        kind: Kind::Text {
            form: Form::Para,
            align: Align::Left,
            runs,
        },
    }
}

impl Editor {
    /// Starts editing `doc`, with the caret at the end.
    pub fn new(doc: &Doc) -> Editor {
        let mut blocks = Vec::new();
        flatten(&doc.blocks, 0, &mut blocks);
        if blocks.is_empty() {
            blocks.push(para(0, Vec::new()));
        }
        let mut e = Editor {
            blocks,
            head: Cursor::at(0, 0),
            anchor: Cursor::at(0, 0),
            typing: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last: Last::Other,
        };
        let end = e.doc_end();
        e.set_cursor(end, false);
        e
    }

    pub fn blocks(&self) -> &[EBlock] {
        &self.blocks
    }

    /// The document as saved: blank paragraphs at either end dropped.
    pub fn to_doc(&self) -> Doc {
        let mut blocks = self.blocks.clone();
        let blank = |b: &EBlock| matches!(&b.kind, Kind::Text { form: Form::Para, runs, .. } if runs::text(runs).trim().is_empty());
        while blocks.len() > 1 && blocks.last().is_some_and(blank) {
            blocks.pop();
        }
        while blocks.len() > 1 && blocks.first().is_some_and(blank) {
            blocks.remove(0);
        }
        if blocks.len() == 1 && blank(&blocks[0]) {
            blocks.clear();
        }
        Doc::new(group(&blocks, 0))
    }

    /// The document exactly as on screen, every block kept, for laying out:
    /// its blocks come in the editor's order.
    pub fn layout_doc(&self) -> Doc {
        Doc::new(group(&self.blocks, 0))
    }

    pub fn is_empty(&self) -> bool {
        self.to_doc().blocks.is_empty()
    }

    // ----- slots and positions -------------------------------------------

    /// Every slot, in order.
    pub fn slots(&self) -> Vec<Slot> {
        let mut out = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            match &b.kind {
                Kind::Table { rows, .. } => {
                    for (r, row) in rows.iter().enumerate() {
                        for c in 0..row.len() {
                            out.push(Slot {
                                block: i,
                                cell: Some((r, c)),
                            });
                        }
                    }
                }
                _ => out.push(Slot::block(i)),
            }
        }
        out
    }

    /// The slots that hold text, in the order the layout draws them.
    pub fn text_slots(&self) -> Vec<Slot> {
        self.slots()
            .into_iter()
            .filter(|s| !matches!(self.blocks[s.block].kind, Kind::Rule | Kind::Image { .. }))
            .collect()
    }

    fn content(&mut self, slot: Slot) -> Content<'_> {
        let Some(b) = self.blocks.get_mut(slot.block) else {
            return Content::None;
        };
        match (&mut b.kind, slot.cell) {
            (Kind::Text { runs, .. }, None) => Content::Runs(runs),
            (Kind::Code(t), None) => Content::Code(t),
            (Kind::Table { rows, .. }, Some((r, c))) => {
                match rows.get_mut(r).and_then(|row| row.get_mut(c)) {
                    Some(cell) => Content::Runs(cell),
                    None => Content::None,
                }
            }
            _ => Content::None,
        }
    }

    /// The text in a slot ("" for rules and pictures).
    pub fn slot_text(&self, slot: Slot) -> String {
        let Some(b) = self.blocks.get(slot.block) else {
            return String::new();
        };
        match (&b.kind, slot.cell) {
            (Kind::Text { runs, .. }, None) => runs::text(runs),
            (Kind::Code(t), None) => t.clone(),
            (Kind::Table { rows, .. }, Some((r, c))) => rows
                .get(r)
                .and_then(|row| row.get(c))
                .map(|cell| runs::text(cell))
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    pub fn is_code(&self, slot: Slot) -> bool {
        matches!(self.blocks.get(slot.block).map(|b| &b.kind), Some(Kind::Code(_)))
    }

    fn slot_len(&self, slot: Slot) -> usize {
        self.slot_text(slot).len()
    }

    fn slot_start(slot: Slot) -> Cursor {
        Cursor { slot, offset: 0 }
    }

    fn slot_end(&self, slot: Slot) -> Cursor {
        Cursor {
            slot,
            offset: self.slot_len(slot),
        }
    }

    pub fn doc_start(&self) -> Cursor {
        Editor::slot_start(self.slots()[0])
    }

    pub fn doc_end(&self) -> Cursor {
        let slots = self.slots();
        self.slot_end(slots[slots.len() - 1])
    }

    /// A cursor made valid: an existing slot, on a character boundary.
    fn clamp(&self, c: Cursor) -> Cursor {
        let slots = self.slots();
        let slot = if slots.contains(&c.slot) {
            c.slot
        } else {
            *slots.iter().rev().find(|s| **s <= c.slot).unwrap_or(&slots[0])
        };
        let text = self.slot_text(slot);
        let mut offset = c.offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        Cursor { slot, offset }
    }

    /// Moves the caret; with `extend` the selection grows to it.
    pub fn set_cursor(&mut self, c: Cursor, extend: bool) {
        self.head = self.clamp(c);
        if !extend {
            self.anchor = self.head;
        }
        self.typing = None;
        self.last = Last::Other;
    }

    pub fn has_selection(&self) -> bool {
        self.head != self.anchor
    }

    /// The selection, start first.
    pub fn selection(&self) -> (Cursor, Cursor) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = self.doc_start();
        self.head = self.doc_end();
        self.typing = None;
    }

    // ----- moving --------------------------------------------------------

    /// One character left or right, across slots.
    pub fn step(&self, c: Cursor, forward: bool) -> Cursor {
        let text = self.slot_text(c.slot);
        let slots = self.slots();
        let i = slots.iter().position(|s| *s == c.slot).unwrap_or(0);
        if forward {
            if let Some(ch) = text[c.offset..].chars().next() {
                return Cursor {
                    slot: c.slot,
                    offset: c.offset + ch.len_utf8(),
                };
            }
            slots.get(i + 1).map_or(c, |s| Editor::slot_start(*s))
        } else {
            if let Some(ch) = text[..c.offset].chars().next_back() {
                return Cursor {
                    slot: c.slot,
                    offset: c.offset - ch.len_utf8(),
                };
            }
            if i == 0 { c } else { self.slot_end(slots[i - 1]) }
        }
    }

    /// To the start of the next word, or of this or the previous one.
    pub fn word_step(&self, c: Cursor, forward: bool) -> Cursor {
        let text = self.slot_text(c.slot);
        let is_word = |ch: char| ch.is_alphanumeric() || ch == '\'' || ch == '_';
        if forward {
            if c.offset >= text.len() {
                return self.step(c, true);
            }
            let rest = &text[c.offset..];
            let mut seen_space = false;
            for (i, ch) in rest.char_indices() {
                if !is_word(ch) {
                    seen_space = true;
                } else if seen_space {
                    return Cursor {
                        slot: c.slot,
                        offset: c.offset + i,
                    };
                }
            }
            self.slot_end(c.slot)
        } else {
            if c.offset == 0 {
                return self.step(c, false);
            }
            let before = &text[..c.offset];
            let chars: Vec<(usize, char)> = before.char_indices().collect();
            let mut k = chars.len();
            while k > 0 && !is_word(chars[k - 1].1) {
                k -= 1;
            }
            while k > 0 && is_word(chars[k - 1].1) {
                k -= 1;
            }
            Cursor {
                slot: c.slot,
                offset: chars.get(k).map_or(0, |x| x.0),
            }
        }
    }

    pub fn move_by(&mut self, forward: bool, word: bool, extend: bool) {
        if !extend && self.has_selection() {
            let (s, e) = self.selection();
            self.set_cursor(if forward { e } else { s }, false);
            return;
        }
        let c = if word {
            self.word_step(self.head, forward)
        } else {
            self.step(self.head, forward)
        };
        self.set_cursor(c, extend);
    }

    /// The word around a position (for double clicks and the spelling menu).
    pub fn word_at(&self, c: Cursor) -> Range<usize> {
        let text = self.slot_text(c.slot);
        let is_word = |ch: char| ch.is_alphanumeric() || ch == '\'' || ch == '\u{2019}';
        let mut start = c.offset;
        while let Some(ch) = text[..start].chars().next_back() {
            if !is_word(ch) {
                break;
            }
            start -= ch.len_utf8();
        }
        let mut end = c.offset;
        while let Some(ch) = text[end..].chars().next() {
            if !is_word(ch) {
                break;
            }
            end += ch.len_utf8();
        }
        start..end
    }

    // ----- history -------------------------------------------------------

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            blocks: self.blocks.clone(),
            head: self.head,
            anchor: self.anchor,
        }
    }

    /// Call before every change: one undo step, except while typing on in
    /// the same place.
    fn begin(&mut self, kind: Last) {
        if kind == Last::Other || self.last != kind {
            self.undo.push(self.snapshot());
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = kind;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(self.snapshot());
        self.restore(s);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(self.snapshot());
        self.restore(s);
        true
    }

    fn restore(&mut self, s: Snapshot) {
        self.blocks = s.blocks;
        self.head = self.clamp(s.head);
        self.anchor = self.clamp(s.anchor);
        self.typing = None;
        self.last = Last::Other;
    }

    // ----- typing --------------------------------------------------------

    /// The style text typed now would have.
    pub fn current_style(&self) -> Style {
        if let Some(s) = &self.typing {
            return s.clone();
        }
        let (s, _) = self.selection();
        let c = if self.has_selection() {
            Cursor {
                slot: s.slot,
                offset: s.offset
                    + self.slot_text(s.slot)[s.offset..]
                        .chars()
                        .next()
                        .map_or(0, char::len_utf8),
            }
        } else {
            self.head
        };
        match self.blocks.get(c.slot.block).map(|b| &b.kind) {
            Some(Kind::Text { runs, .. }) if c.slot.cell.is_none() => runs::style_at(runs, c.offset),
            Some(Kind::Table { rows, .. }) => c
                .slot
                .cell
                .and_then(|(r, col)| rows.get(r).and_then(|row| row.get(col)))
                .map(|cell| runs::style_at(cell, c.offset))
                .unwrap_or_default(),
            _ => Style::default(),
        }
    }

    /// Types `text` over the selection. Line breaks (`\n`) end the block,
    /// as Enter does. Markdown shortcuts apply as you type.
    pub fn type_text(&mut self, text: &str) {
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.enter();
            }
            // A character at a time, as from the keyboard, so shortcuts
            // see each one.
            let mut buf = [0u8; 4];
            for ch in line.chars() {
                self.type_line(ch.encode_utf8(&mut buf));
            }
        }
    }

    fn type_line(&mut self, text: &str) {
        let slot_before = self.head.slot;
        if self.has_selection() || text.chars().any(char::is_whitespace) {
            // A space starts a new undo step, which the next word joins.
            self.begin(Last::Other);
            self.last = Last::Typing(slot_before);
        } else {
            self.begin(Last::Typing(slot_before));
        }
        let style = self.current_style();
        self.delete_selection_inner();
        // On a rule or picture: a new paragraph after it.
        if matches!(
            self.blocks[self.head.slot.block].kind,
            Kind::Rule | Kind::Image { .. }
        ) {
            let q = self.blocks[self.head.slot.block].quote;
            self.blocks.insert(self.head.slot.block + 1, para(q, Vec::new()));
            self.head = Cursor::at(self.head.slot.block + 1, 0);
        }
        let at = self.head;
        match self.content(at.slot) {
            Content::Runs(r) => runs::insert(r, at.offset, text, &style),
            Content::Code(t) => t.insert_str(at.offset, text),
            Content::None => return,
        }
        self.head.offset += text.len();
        self.anchor = self.head;
        self.typing = Some(style);
        if text.chars().count() == 1 {
            self.shortcuts(text);
        }
    }

    /// A line break inside the block (Shift+Enter).
    pub fn line_break(&mut self) {
        self.begin(Last::Other);
        self.delete_selection_inner();
        let at = self.head;
        let style = self.current_style();
        match self.content(at.slot) {
            Content::Runs(r) => runs::insert(r, at.offset, "\n", &style),
            Content::Code(t) => t.insert(at.offset, '\n'),
            Content::None => return,
        }
        self.head.offset += 1;
        self.anchor = self.head;
    }

    /// Enter: a new block, or out of a list or quote from an empty one.
    pub fn enter(&mut self) {
        self.begin(Last::Other);
        self.delete_selection_inner();
        let at = self.head;
        let b = at.slot.block;
        let quote = self.blocks[b].quote;
        if at.slot.cell.is_some() || self.is_code(at.slot) {
            // Inside a cell or code, a line break.
            match self.content(at.slot) {
                Content::Runs(r) => runs::insert(r, at.offset, "\n", &Style::default()),
                Content::Code(t) => {
                    // Enter on an empty last line leaves the code block.
                    if at.offset == t.len() && t.ends_with('\n') {
                        t.pop();
                        self.blocks.insert(b + 1, para(quote, Vec::new()));
                        self.set_head(Cursor::at(b + 1, 0));
                        return;
                    }
                    t.insert(at.offset, '\n');
                }
                Content::None => {}
            }
            self.set_head(Cursor {
                slot: at.slot,
                offset: at.offset + 1,
            });
            return;
        }
        let kind = self.blocks[b].kind.clone();
        match kind {
            Kind::Rule | Kind::Image { .. } | Kind::Table { .. } => {
                self.blocks.insert(b + 1, para(quote, Vec::new()));
                self.set_head(Cursor::at(b + 1, 0));
            }
            Kind::Code(_) => {}
            Kind::Text { form, align, runs: r } => {
                let empty = r.is_empty();
                // "---" then Enter: a rule.
                if form == Form::Para && matches!(runs::text(&r).as_str(), "---" | "***" | "___") {
                    self.blocks[b].kind = Kind::Rule;
                    self.blocks.insert(b + 1, para(quote, Vec::new()));
                    self.set_head(Cursor::at(b + 1, 0));
                    return;
                }
                if empty {
                    match form {
                        Form::Item(list, d) if d > 0 => {
                            self.blocks[b].kind = Kind::Text {
                                form: Form::Item(list, d - 1),
                                align,
                                runs: r,
                            };
                            return;
                        }
                        Form::Item(..) => {
                            self.set_form(b, Form::Para);
                            return;
                        }
                        Form::Para if quote > 0 => {
                            self.blocks[b].quote -= 1;
                            return;
                        }
                        _ => {}
                    }
                }
                // Enter at the very start: a blank paragraph goes before.
                if at.offset == 0 {
                    self.blocks.insert(b, para(quote, Vec::new()));
                    self.set_head(Cursor::at(b + 1, 0));
                    return;
                }
                let (left, right) = runs::split(&r, at.offset);
                let next_form = match form {
                    Form::Heading(_) => Form::Para,
                    f => f,
                };
                self.blocks[b].kind = Kind::Text {
                    form,
                    align,
                    runs: left,
                };
                self.blocks.insert(
                    b + 1,
                    EBlock {
                        quote,
                        kind: Kind::Text {
                            form: next_form,
                            align,
                            runs: right,
                        },
                    },
                );
                self.set_head(Cursor::at(b + 1, 0));
            }
        }
    }

    fn set_head(&mut self, c: Cursor) {
        self.head = self.clamp(c);
        self.anchor = self.head;
    }

    fn set_form(&mut self, block: usize, form: Form) {
        if let Kind::Text { form: f, .. } = &mut self.blocks[block].kind {
            *f = form;
        }
    }

    // ----- deleting ------------------------------------------------------

    /// Backspace (`forward` false) or Delete.
    pub fn delete(&mut self, forward: bool, word: bool) {
        if self.has_selection() {
            self.begin(Last::Other);
            self.delete_selection_inner();
            return;
        }
        let at = self.head;
        let b = at.slot.block;
        let atomic = matches!(self.blocks[b].kind, Kind::Rule | Kind::Image { .. });
        if atomic {
            self.begin(Last::Other);
            self.remove_block(b, forward);
            return;
        }
        let len = self.slot_len(at.slot);
        let at_edge = if forward { at.offset == len } else { at.offset == 0 };
        if !at_edge {
            let other = if word {
                self.word_step(at, forward)
            } else {
                self.step(at, forward)
            };
            let other = if other.slot == at.slot {
                other
            } else if forward {
                self.slot_end(at.slot)
            } else {
                Editor::slot_start(at.slot)
            };
            self.begin(Last::Typing(at.slot));
            let range = at.offset.min(other.offset)..at.offset.max(other.offset);
            self.delete_range(at.slot, range.clone());
            self.set_head(Cursor {
                slot: at.slot,
                offset: range.start,
            });
            return;
        }
        if at.slot.cell.is_some() {
            return;
        }
        self.begin(Last::Other);
        if forward {
            self.join_next(b);
        } else {
            // A list item, heading or quote loses that first.
            match &self.blocks[b].kind {
                Kind::Text {
                    form: Form::Item(..) | Form::Heading(_),
                    ..
                } => {
                    self.set_form(b, Form::Para);
                    return;
                }
                _ if self.blocks[b].quote > 0 => {
                    self.blocks[b].quote -= 1;
                    return;
                }
                _ => {}
            }
            if b > 0 {
                self.join_next(b - 1);
            }
        }
    }

    fn delete_range(&mut self, slot: Slot, range: Range<usize>) {
        match self.content(slot) {
            Content::Runs(r) => runs::delete(r, range),
            Content::Code(t) => t.replace_range(range, ""),
            Content::None => {}
        }
    }

    /// Removes a rule or picture; the caret goes to a neighbor.
    fn remove_block(&mut self, b: usize, forward: bool) {
        self.blocks.remove(b);
        if self.blocks.is_empty() {
            self.blocks.push(para(0, Vec::new()));
        }
        let c = if forward || b == 0 {
            Cursor::at(b.min(self.blocks.len() - 1), 0)
        } else {
            let prev = self.slots().into_iter().rfind(|s| s.block == b - 1);
            prev.map_or(Cursor::at(0, 0), |s| self.slot_end(s))
        };
        self.set_head(c);
    }

    /// Joins block `b + 1` onto block `b`, with the caret at the join.
    fn join_next(&mut self, b: usize) {
        if b + 1 >= self.blocks.len() {
            return;
        }
        let next = self.blocks[b + 1].kind.clone();
        match (&mut self.blocks[b].kind, next) {
            (Kind::Text { runs: r, .. }, Kind::Text { runs: n, .. }) => {
                let at = runs::len(r);
                r.extend(n);
                runs::tidy(r);
                self.blocks.remove(b + 1);
                self.set_head(Cursor::at(b, at));
            }
            (Kind::Text { runs: r, .. }, Kind::Code(t)) => {
                let at = runs::len(r);
                r.push(Run::plain(t));
                runs::tidy(r);
                self.blocks.remove(b + 1);
                self.set_head(Cursor::at(b, at));
            }
            (Kind::Code(t), Kind::Text { runs: n, .. }) => {
                let at = t.len();
                t.push_str(&runs::text(&n));
                self.blocks.remove(b + 1);
                self.set_head(Cursor::at(b, at));
            }
            (Kind::Code(t), Kind::Code(n)) => {
                let at = t.len();
                t.push('\n');
                t.push_str(&n);
                self.blocks.remove(b + 1);
                self.set_head(Cursor::at(b, at));
            }
            // A rule or picture next door goes; a table stays.
            (Kind::Text { .. } | Kind::Code(_), Kind::Rule | Kind::Image { .. }) => {
                self.blocks.remove(b + 1);
                let c = self.slot_end(Slot::block(b));
                self.set_head(c);
            }
            (Kind::Rule | Kind::Image { .. }, _) => {
                self.blocks.remove(b);
                self.set_head(Cursor::at(b, 0));
            }
            (Kind::Table { .. }, _) => {
                // Into the table's last cell.
                if let Some(s) = self.slots().into_iter().rfind(|s| s.block == b) {
                    let c = self.slot_end(s);
                    self.set_head(c);
                }
            }
            (Kind::Text { .. } | Kind::Code(_), Kind::Table { .. }) => {}
        }
    }

    /// The selection with ends in tables widened to the whole table when
    /// it leaves the cell.
    fn widened(&self) -> (Cursor, Cursor) {
        let (mut s, mut e) = self.selection();
        if s.slot != e.slot {
            if s.slot.cell.is_some() {
                s = Cursor::at(s.slot.block, 0);
            }
            if e.slot.cell.is_some() {
                e = Cursor::at(e.slot.block, usize::MAX);
            }
        }
        (s, e)
    }

    fn delete_selection_inner(&mut self) {
        if !self.has_selection() {
            return;
        }
        let (s, e) = self.widened();
        if s.slot == e.slot {
            self.delete_range(s.slot, s.offset..e.offset);
            self.set_head(s);
            return;
        }
        let (sb, eb) = (s.slot.block, e.slot.block);
        let whole = |k: &Kind| matches!(k, Kind::Rule | Kind::Image { .. } | Kind::Table { .. });
        let start_whole = whole(&self.blocks[sb].kind);
        let end_whole = whole(&self.blocks[eb].kind);
        // The kept parts of the end block, then the blocks between go.
        let tail: Option<Kind> = if end_whole {
            None
        } else {
            Some(match &self.blocks[eb].kind {
                Kind::Text { form, align, runs: r } => Kind::Text {
                    form: *form,
                    align: *align,
                    runs: runs::split(r, e.offset).1,
                },
                Kind::Code(t) => Kind::Code(t[e.offset.min(t.len())..].to_string()),
                k => k.clone(),
            })
        };
        match &mut self.blocks[sb].kind {
            Kind::Text { runs: r, .. } => *r = runs::split(r, s.offset).0,
            Kind::Code(t) => t.truncate(s.offset),
            _ => {}
        }
        let first_removed = if start_whole { sb } else { sb + 1 };
        self.blocks.drain(first_removed..=eb);
        if let Some(tail) = tail {
            let q = self.blocks.get(sb).map_or(0, |b| b.quote);
            self.blocks.insert(first_removed, EBlock { quote: q, kind: tail });
            if !start_whole {
                self.join_next(sb);
                let c = Cursor::at(sb, s.offset);
                self.set_head(c);
                return;
            }
        }
        if self.blocks.is_empty() {
            self.blocks.push(para(0, Vec::new()));
        }
        let c = if start_whole {
            Cursor::at(sb.min(self.blocks.len() - 1), 0)
        } else {
            Cursor::at(sb, s.offset)
        };
        self.set_head(c);
    }

    /// Deletes the selection (Cut, or typing over it).
    pub fn delete_selection(&mut self) {
        if self.has_selection() {
            self.begin(Last::Other);
            self.delete_selection_inner();
        }
    }

    // ----- copy and paste ------------------------------------------------

    /// The selection as a document (for Copy).
    pub fn selected_doc(&self) -> Doc {
        if !self.has_selection() {
            return Doc::default();
        }
        let (s, e) = self.widened();
        if s.slot == e.slot {
            let range = s.offset..e.offset;
            let b = match &self.blocks[s.slot.block].kind {
                Kind::Code(t) => Kind::Code(t[range].to_string()),
                _ => {
                    let text_runs = match self.blocks[s.slot.block].kind.clone() {
                        Kind::Text { runs: r, .. } => runs::slice(&r, range),
                        Kind::Table { rows, .. } => s
                            .slot
                            .cell
                            .and_then(|(r, c)| rows.get(r).and_then(|row| row.get(c)).cloned())
                            .map(|cell| runs::slice(&cell, range))
                            .unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    Kind::Text {
                        form: Form::Para,
                        align: Align::Left,
                        runs: text_runs,
                    }
                }
            };
            return Doc::new(group(&[EBlock { quote: 0, kind: b }], 0));
        }
        let mut out: Vec<EBlock> = Vec::new();
        for b in s.slot.block..=e.slot.block {
            let mut blk = self.blocks[b].clone();
            let range = match (b == s.slot.block, b == e.slot.block) {
                (true, _) => Some(s.offset..usize::MAX),
                (_, true) => Some(0..e.offset),
                _ => None,
            };
            if let Some(r) = range {
                match &mut blk.kind {
                    Kind::Text { runs: rr, .. } => {
                        let end = r.end.min(runs::len(rr));
                        *rr = runs::slice(rr, r.start.min(end)..end);
                    }
                    Kind::Code(t) => {
                        let end = r.end.min(t.len());
                        *t = t[r.start.min(end)..end].to_string();
                    }
                    _ => {}
                }
            }
            out.push(blk);
        }
        let base = out.iter().map(|b| b.quote).min().unwrap_or(0);
        for b in &mut out {
            b.quote -= base;
        }
        Doc::new(group(&out, 0))
    }

    /// Pastes a document at the caret. In a cell or code, only its text.
    pub fn paste(&mut self, doc: &Doc) {
        self.begin(Last::Other);
        self.delete_selection_inner();
        let at = self.head;
        let mut new = Vec::new();
        flatten(&doc.blocks, self.blocks[at.slot.block].quote, &mut new);
        if new.is_empty() {
            return;
        }
        let plain_only = at.slot.cell.is_some() || self.is_code(at.slot);
        let single_text = new.len() == 1
            && matches!(&new[0].kind, Kind::Text { form: Form::Para, .. })
            && new[0].quote == self.blocks[at.slot.block].quote;
        if plain_only || single_text {
            let pasted: Vec<Run> = match (&new[0].kind, plain_only) {
                (Kind::Text { runs: r, .. }, false) => r.clone(),
                _ => vec![Run::plain(crate::plain(doc))],
            };
            let n = runs::len(&pasted);
            match self.content(at.slot) {
                Content::Runs(r) => runs::insert_runs(r, at.offset, &pasted),
                Content::Code(t) => t.insert_str(at.offset, &runs::text(&pasted)),
                Content::None => return,
            }
            self.set_head(Cursor {
                slot: at.slot,
                offset: at.offset + n,
            });
            return;
        }
        // Several blocks: split here, put them between.
        let b = at.slot.block;
        let (left_kind, right_kind) = match &self.blocks[b].kind {
            Kind::Text { form, align, runs: r } => {
                let (l, rr) = runs::split(r, at.offset);
                (
                    Some(Kind::Text {
                        form: *form,
                        align: *align,
                        runs: l,
                    }),
                    Some(Kind::Text {
                        form: Form::Para,
                        align: *align,
                        runs: rr,
                    }),
                )
            }
            _ => (None, None),
        };
        let quote = self.blocks[b].quote;
        let mut insert_at = b + 1;
        if let Some(l) = left_kind {
            self.blocks[b].kind = l;
            if self.blocks[b].kind
                == (Kind::Text {
                    form: Form::Para,
                    align: Align::Left,
                    runs: Vec::new(),
                })
            {
                self.blocks.remove(b);
                insert_at = b;
            }
        }
        let is_para = |b: &EBlock| b.quote == quote && matches!(b.kind, Kind::Text { form: Form::Para, .. });
        // The first pasted paragraph joins the text before the caret.
        let mut caret_in_left = None;
        if insert_at == b + 1
            && new.first().is_some_and(is_para)
            && let (Kind::Text { runs: l, .. }, Kind::Text { runs: n, .. }) =
                (&mut self.blocks[b].kind, new[0].kind.clone())
        {
            l.extend(n);
            runs::tidy(l);
            caret_in_left = Some(runs::len(l));
            new.remove(0);
        }
        // The last one joins the text after it.
        let mut right_kind = right_kind;
        let mut caret = None;
        if !new.is_empty()
            && new.last().is_some_and(is_para)
            && let Some(Kind::Text { runs: rr, .. }) = &mut right_kind
            && let Some(EBlock {
                kind: Kind::Text { form, align, runs: n },
                ..
            }) = new.pop()
        {
            caret = Some(runs::len(&n));
            let mut joined = n;
            joined.append(rr);
            runs::tidy(&mut joined);
            right_kind = Some(Kind::Text {
                form,
                align,
                runs: joined,
            });
        }
        let count = new.len();
        for (k, blk) in new.into_iter().enumerate() {
            self.blocks.insert(insert_at + k, blk);
        }
        let after = insert_at + count;
        match right_kind {
            Some(r) => self.blocks.insert(after, EBlock { quote, kind: r }),
            None => self.blocks.insert(after, para(quote, Vec::new())),
        }
        match (caret, caret_in_left, count) {
            (Some(off), _, _) => self.set_head(Cursor::at(after, off)),
            // Everything went into the text before the caret.
            (None, Some(off), 0) => {
                self.join_next(b);
                self.set_head(Cursor::at(b, off));
            }
            _ => self.set_head(Cursor::at(after, 0)),
        }
    }

    /// Quotes a passage (a reply): a quote block at the caret.
    pub fn insert_quote(&mut self, doc: &Doc) {
        let quoted = Doc::new(vec![Block::Quote(doc.blocks.clone())]);
        self.paste(&quoted);
    }

    // ----- styles --------------------------------------------------------

    /// Runs `f` on every stretch of text in the selection.
    fn each_selected(&mut self, mut f: impl FnMut(&mut Vec<Run>, Range<usize>)) {
        let (s, e) = self.selection();
        for slot in self.slots() {
            if slot < s.slot || slot > e.slot {
                continue;
            }
            let len = self.slot_len(slot);
            let start = if slot == s.slot { s.offset } else { 0 };
            let end = if slot == e.slot { e.offset } else { len };
            if let Content::Runs(r) = self.content(slot) {
                f(r, start..end);
            }
        }
    }

    fn selected_all(&self, pred: impl Fn(&Style) -> bool) -> bool {
        let (s, e) = self.selection();
        let mut any = false;
        for slot in self.slots() {
            if slot < s.slot || slot > e.slot {
                continue;
            }
            let len = self.slot_len(slot);
            let start = if slot == s.slot { s.offset } else { 0 };
            let end = if slot == e.slot { e.offset } else { len };
            if start == end {
                continue;
            }
            let r = match (&self.blocks[slot.block].kind, slot.cell) {
                (Kind::Text { runs, .. }, None) => runs.clone(),
                (Kind::Table { rows, .. }, Some((ri, c))) => rows[ri][c].clone(),
                _ => continue,
            };
            any = true;
            if !runs::all(&r, start..end, &pred) {
                return false;
            }
        }
        any
    }

    /// Changes the selection's style, or the style of what is typed next.
    pub fn restyle(&mut self, f: impl Fn(&mut Style)) {
        if !self.has_selection() {
            let mut s = self.current_style();
            f(&mut s);
            self.typing = Some(s);
            return;
        }
        self.begin(Last::Other);
        self.each_selected(|r, range| runs::restyle(r, range, &f));
    }

    /// Bold, italic and the rest: on for all of the selection, or off if
    /// all of it has it already.
    pub fn toggle(&mut self, flag: Flag) {
        let on = if self.has_selection() {
            !self.selected_all(|s| flag.get(s))
        } else {
            !flag.get(&self.current_style())
        };
        self.restyle(|s| flag.set(s, on));
    }

    pub fn set_color(&mut self, color: Option<String>) {
        self.restyle(|s| s.color = color.clone());
    }

    pub fn set_highlight(&mut self, color: Option<String>) {
        self.restyle(|s| s.highlight = color.clone());
    }

    pub fn set_font(&mut self, font: Option<String>) {
        self.restyle(|s| s.font = font.clone());
    }

    pub fn set_size(&mut self, size: Size) {
        self.restyle(|s| s.size = size);
    }

    /// Makes the selection a link; with nothing selected, the address is
    /// typed as a link. `None` takes links away.
    pub fn set_link(&mut self, url: Option<String>) {
        if !self.has_selection() {
            if let Some(u) = url {
                let mut st = self.current_style();
                st.link = Some(u.clone());
                self.begin(Last::Other);
                let at = self.head;
                if let Content::Runs(r) = self.content(at.slot) {
                    runs::insert(r, at.offset, &u, &st);
                    self.set_head(Cursor {
                        slot: at.slot,
                        offset: at.offset + u.len(),
                    });
                }
            } else {
                // Off: the whole link the caret is in.
                let at = self.head;
                if let Content::Runs(r) = self.content(at.slot) {
                    let mut pos = 0;
                    let mut found = None;
                    for run in r.iter() {
                        let end = pos + run.text.len();
                        if run.style.link.is_some() && at.offset >= pos && at.offset <= end {
                            found = Some(pos..end);
                        }
                        pos = end;
                    }
                    if let Some(range) = found {
                        self.begin(Last::Other);
                        if let Content::Runs(r) = self.content(at.slot) {
                            runs::restyle(r, range, |s| s.link = None);
                        }
                    }
                }
            }
            return;
        }
        self.restyle(|s| s.link = url.clone());
    }

    /// The link under the caret, if any.
    pub fn link_here(&self) -> Option<String> {
        self.current_style().link
    }

    // ----- blocks --------------------------------------------------------

    /// The blocks the selection touches.
    fn selected_blocks(&self) -> Range<usize> {
        let (s, e) = self.selection();
        s.slot.block..e.slot.block + 1
    }

    /// The form of the block with the caret.
    pub fn form_here(&self) -> Option<Form> {
        match &self.blocks.get(self.head.slot.block)?.kind {
            Kind::Text { form, .. } => Some(*form),
            _ => None,
        }
    }

    pub fn align_here(&self) -> Align {
        match self.blocks.get(self.head.slot.block).map(|b| &b.kind) {
            Some(Kind::Text { align, .. } | Kind::Image { align, .. }) => *align,
            _ => Align::Left,
        }
    }

    pub fn quote_here(&self) -> u8 {
        self.blocks.get(self.head.slot.block).map_or(0, |b| b.quote)
    }

    pub fn in_table(&self) -> bool {
        self.head.slot.cell.is_some()
    }

    pub fn in_code(&self) -> bool {
        self.is_code(self.head.slot)
    }

    /// Paragraph, heading or list item for the selected blocks. Choosing
    /// the list they already are takes the list away.
    pub fn set_form_selected(&mut self, form: Form) {
        let range = self.selected_blocks();
        let all_same = self.blocks[range.clone()]
            .iter()
            .all(|b| matches!(&b.kind, Kind::Text { form: f, .. } if same_list(*f, form)));
        self.begin(Last::Other);
        for b in range {
            let old = self.blocks[b].kind.clone();
            let new_form = match (form, all_same) {
                (Form::Item(..), true) => Form::Para,
                (Form::Item(list, _), false) => match old {
                    Kind::Text {
                        form: Form::Item(_, d),
                        ..
                    } => Form::Item(list, d),
                    _ => Form::Item(list, 0),
                },
                (f, _) => f,
            };
            self.blocks[b].kind = match old {
                Kind::Text { align, runs: r, .. } => Kind::Text {
                    form: new_form,
                    align,
                    runs: r,
                },
                Kind::Code(t) => Kind::Text {
                    form: new_form,
                    align: Align::Left,
                    runs: vec![Run::plain(t)],
                },
                k => k,
            };
            if let Kind::Text { runs: r, .. } = &mut self.blocks[b].kind {
                runs::tidy(r);
            }
        }
        let c = self.head;
        self.set_head_keep_anchor(c);
    }

    fn set_head_keep_anchor(&mut self, c: Cursor) {
        self.head = self.clamp(c);
        self.anchor = self.clamp(self.anchor);
    }

    /// Code block on or off for the selected blocks.
    pub fn toggle_code(&mut self) {
        let range = self.selected_blocks();
        let all_code = self.blocks[range.clone()]
            .iter()
            .all(|b| matches!(b.kind, Kind::Code(_)));
        self.begin(Last::Other);
        if all_code {
            for b in range {
                if let Kind::Code(t) = &self.blocks[b].kind {
                    let r = if t.is_empty() {
                        Vec::new()
                    } else {
                        vec![Run::plain(t.clone())]
                    };
                    self.blocks[b].kind = Kind::Text {
                        form: Form::Para,
                        align: Align::Left,
                        runs: r,
                    };
                }
            }
        } else {
            // Several paragraphs become one code block, a line each.
            let lines: Vec<String> = range
                .clone()
                .filter_map(|b| match &self.blocks[b].kind {
                    Kind::Text { runs: r, .. } => Some(runs::text(r)),
                    Kind::Code(t) => Some(t.clone()),
                    _ => None,
                })
                .collect();
            let first = range.start;
            let quote = self.blocks[first].quote;
            let keep: Vec<usize> = range
                .clone()
                .filter(|b| matches!(self.blocks[*b].kind, Kind::Text { .. } | Kind::Code(_)))
                .collect();
            for &b in keep.iter().rev() {
                self.blocks.remove(b);
            }
            let at = keep.first().copied().unwrap_or(first).min(self.blocks.len());
            self.blocks.insert(
                at,
                EBlock {
                    quote,
                    kind: Kind::Code(lines.join("\n")),
                },
            );
            let c = self.slot_end(Slot::block(at));
            self.set_head(c);
        }
    }

    pub fn set_align(&mut self, a: Align) {
        self.begin(Last::Other);
        for b in self.selected_blocks() {
            match &mut self.blocks[b].kind {
                Kind::Text { align, .. } | Kind::Image { align, .. } => *align = a,
                _ => {}
            }
        }
    }

    /// Tab and Shift+Tab: list items in and out; in a table, the next or
    /// previous cell (a new row after the last).
    pub fn indent(&mut self, deeper: bool) {
        if let Some((r, c)) = self.head.slot.cell {
            let b = self.head.slot.block;
            let slots: Vec<Slot> = self.slots().into_iter().filter(|s| s.block == b).collect();
            let i = slots.iter().position(|s| s.cell == Some((r, c))).unwrap_or(0);
            if deeper {
                if i + 1 == slots.len() {
                    self.add_row();
                    let next = Slot {
                        block: b,
                        cell: Some((r + 1, 0)),
                    };
                    let e = self.slot_end(next);
                    self.set_cursor(e, false);
                } else {
                    let e = self.slot_end(slots[i + 1]);
                    self.set_cursor(e, false);
                }
            } else if i > 0 {
                let e = self.slot_end(slots[i - 1]);
                self.set_cursor(e, false);
            }
            return;
        }
        self.begin(Last::Other);
        for b in self.selected_blocks() {
            if let Kind::Text {
                form: Form::Item(_, d),
                ..
            } = &mut self.blocks[b].kind
            {
                *d = if deeper {
                    (*d + 1).min(MAX_DEPTH as u8 - 1)
                } else {
                    d.saturating_sub(1)
                };
            }
        }
    }

    /// Quote on (deeper) or off for the selected blocks.
    pub fn quote(&mut self, deeper: bool) {
        self.begin(Last::Other);
        for b in self.selected_blocks() {
            let q = &mut self.blocks[b].quote;
            *q = if deeper {
                (*q + 1).min(MAX_DEPTH as u8 - 1)
            } else {
                q.saturating_sub(1)
            };
        }
    }

    /// Puts a whole block after the caret's block (splitting it at the
    /// caret), with a paragraph after it to go on typing.
    pub fn insert_block(&mut self, kind: Kind) {
        self.begin(Last::Other);
        self.delete_selection_inner();
        let at = self.head;
        let b = at.slot.block;
        let quote = self.blocks[b].quote;
        let table = matches!(kind, Kind::Table { .. });
        let mut insert_at = b + 1;
        let mut right: Option<EBlock> = None;
        if at.slot.cell.is_none()
            && let Kind::Text { form, align, runs: r } = self.blocks[b].kind.clone()
        {
            let (l, rr) = runs::split(&r, at.offset);
            if l.is_empty() && form == Form::Para {
                // An empty paragraph (or the start of one) gives way.
                self.blocks[b].kind = Kind::Text { form, align, runs: l };
                if rr.is_empty() {
                    self.blocks.remove(b);
                    insert_at = b;
                } else {
                    insert_at = b;
                    right = None;
                }
            } else {
                self.blocks[b].kind = Kind::Text { form, align, runs: l };
                right = Some(EBlock {
                    quote,
                    kind: Kind::Text {
                        form: Form::Para,
                        align,
                        runs: rr,
                    },
                });
            }
        }
        self.blocks.insert(insert_at, EBlock { quote, kind });
        let after = insert_at + 1;
        match right {
            Some(r) => self.blocks.insert(after, r),
            None => {
                let next_is_text = matches!(
                    self.blocks.get(after).map(|x| &x.kind),
                    Some(Kind::Text { .. } | Kind::Code(_))
                );
                if !next_is_text {
                    self.blocks.insert(after, para(quote, Vec::new()));
                }
            }
        }
        let c = if table {
            Cursor {
                slot: Slot {
                    block: insert_at,
                    cell: Some((0, 0)),
                },
                offset: 0,
            }
        } else {
            Cursor::at(after, 0)
        };
        self.set_head(c);
    }

    pub fn insert_rule(&mut self) {
        self.insert_block(Kind::Rule);
    }

    pub fn insert_image(&mut self, source: Source, alt: String) {
        self.insert_block(Kind::Image {
            source,
            alt,
            align: Align::Center,
        });
    }

    pub fn insert_table(&mut self, rows: usize, cols: usize, header: bool) {
        let rows = rows.clamp(1, MAX_TABLE_ROWS);
        let cols = cols.clamp(1, MAX_TABLE_COLUMNS);
        self.insert_block(Kind::Table {
            header,
            rows: vec![vec![Vec::new(); cols]; rows],
        });
    }

    fn table_here(&mut self) -> Option<TableHere<'_>> {
        let (r, c) = self.head.slot.cell?;
        match &mut self.blocks.get_mut(self.head.slot.block)?.kind {
            Kind::Table { header, rows } => Some((r, c, header, rows)),
            _ => None,
        }
    }

    /// A row after the caret's row.
    pub fn add_row(&mut self) {
        self.begin(Last::Other);
        if let Some((r, _, _, rows)) = self.table_here()
            && rows.len() < MAX_TABLE_ROWS
        {
            let cols = rows.iter().map(Vec::len).max().unwrap_or(1);
            rows.insert(r + 1, vec![Vec::new(); cols]);
        }
    }

    /// A column after the caret's column.
    pub fn add_column(&mut self) {
        self.begin(Last::Other);
        if let Some((_, c, _, rows)) = self.table_here()
            && rows.iter().all(|row| row.len() < MAX_TABLE_COLUMNS)
        {
            for row in rows.iter_mut() {
                let at = (c + 1).min(row.len());
                row.insert(at, Vec::new());
            }
        }
    }

    /// Removes the caret's row; the last row takes the table with it.
    pub fn delete_row(&mut self) {
        self.begin(Last::Other);
        let b = self.head.slot.block;
        let Some((r, c, _, rows)) = self.table_here() else {
            return;
        };
        rows.remove(r);
        if rows.is_empty() {
            self.blocks.remove(b);
            if self.blocks.is_empty() {
                self.blocks.push(para(0, Vec::new()));
            }
            self.set_head(Cursor::at(b.min(self.blocks.len() - 1), 0));
            return;
        }
        let r = r.min(rows.len() - 1);
        self.set_head(Cursor {
            slot: Slot {
                block: b,
                cell: Some((r, c)),
            },
            offset: 0,
        });
    }

    pub fn delete_column(&mut self) {
        self.begin(Last::Other);
        let b = self.head.slot.block;
        let Some((r, c, _, rows)) = self.table_here() else {
            return;
        };
        for row in rows.iter_mut() {
            if c < row.len() {
                row.remove(c);
            }
        }
        if rows.iter().all(Vec::is_empty) {
            self.blocks.remove(b);
            if self.blocks.is_empty() {
                self.blocks.push(para(0, Vec::new()));
            }
            self.set_head(Cursor::at(b.min(self.blocks.len() - 1), 0));
            return;
        }
        self.set_head(Cursor {
            slot: Slot {
                block: b,
                cell: Some((r, c.saturating_sub(1))),
            },
            offset: 0,
        });
    }

    pub fn toggle_header(&mut self) {
        self.begin(Last::Other);
        if let Some((_, _, header, _)) = self.table_here() {
            *header = !*header;
        }
    }

    /// Replaces a range of a slot's text, keeping its style (a spelling fix).
    pub fn replace(&mut self, slot: Slot, range: Range<usize>, with: &str) {
        self.begin(Last::Other);
        let style = match (&self.blocks[slot.block].kind, slot.cell) {
            (Kind::Text { runs: r, .. }, None) => runs::style_at(r, range.start + 1),
            (Kind::Table { rows, .. }, Some((ri, c))) => runs::style_at(&rows[ri][c], range.start + 1),
            _ => Style::default(),
        };
        match self.content(slot) {
            Content::Runs(r) => {
                runs::delete(r, range.clone());
                runs::insert(r, range.start, with, &style);
            }
            Content::Code(t) => t.replace_range(range.clone(), with),
            Content::None => return,
        }
        self.set_head(Cursor {
            slot,
            offset: range.start + with.len(),
        });
    }

    // ----- Markdown shortcuts --------------------------------------------

    /// After a character is typed: `# ` and the like at the start of a
    /// paragraph change the block; `**bold**` and the like change the text.
    fn shortcuts(&mut self, typed: &str) {
        let at = self.head;
        if at.slot.cell.is_none()
            && typed == " "
            && let Kind::Text {
                form: Form::Para,
                runs: r,
                ..
            } = &self.blocks[at.slot.block].kind
        {
            let text = runs::text(r);
            let prefix = &text[..at.offset];
            let form = match prefix {
                "# " => Some(Form::Heading(1)),
                "## " => Some(Form::Heading(2)),
                "### " => Some(Form::Heading(3)),
                "- " | "* " | "+ " => Some(Form::Item(List::Bullet, 0)),
                p if p.len() >= 3
                    && p.ends_with(". ")
                    && p[..p.len() - 2].bytes().all(|b| b.is_ascii_digit()) =>
                {
                    Some(Form::Item(List::Number, 0))
                }
                _ => None,
            };
            let b = at.slot.block;
            if let Some(f) = form {
                self.undo_point();
                self.delete_range(at.slot, 0..at.offset);
                self.set_form(b, f);
                self.set_head(Cursor::at(b, 0));
                return;
            }
            if prefix == "> " {
                self.undo_point();
                self.delete_range(at.slot, 0..at.offset);
                self.blocks[b].quote = (self.blocks[b].quote + 1).min(MAX_DEPTH as u8 - 1);
                self.set_head(Cursor::at(b, 0));
                return;
            }
            if prefix == "``` " {
                self.undo_point();
                self.delete_range(at.slot, 0..at.offset);
                let rest = self.slot_text(at.slot);
                self.blocks[b].kind = Kind::Code(rest);
                self.set_head(Cursor::at(b, 0));
                return;
            }
        }
        // Inline marks, closed by the character just typed.
        if self.is_code(at.slot) {
            return;
        }
        let text = self.slot_text(at.slot);
        let before = &text[..at.offset];
        for (mark, apply) in [
            ("**", Mark::Bold),
            ("__", Mark::Bold),
            ("~~", Mark::Strike),
            ("*", Mark::Italic),
            ("_", Mark::Italic),
            ("`", Mark::Code),
        ] {
            if !before.ends_with(mark) {
                continue;
            }
            let body_end = before.len() - mark.len();
            // "**" closing must not be read as "*" closing.
            if mark.len() == 1 && before[..body_end].ends_with(mark) {
                continue;
            }
            let Some(open) = before[..body_end].rfind(mark) else {
                continue;
            };
            let body = &before[open + mark.len()..body_end];
            let ok_open = open == 0 || !before[..open].ends_with(mark.chars().next().unwrap_or(' '));
            if body.is_empty() || body.starts_with(' ') || body.ends_with(' ') || !ok_open {
                continue;
            }
            // `_` inside words (snake_case) is not a mark.
            if mark.starts_with('_')
                && open > 0
                && before[..open]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
            {
                continue;
            }
            self.undo_point();
            let close = body_end..before.len();
            let opening = open..open + mark.len();
            self.delete_range(at.slot, close);
            self.delete_range(at.slot, opening);
            let inner = open..open + body.len();
            if let Content::Runs(r) = self.content(at.slot) {
                runs::restyle(r, inner.clone(), |s| match apply {
                    Mark::Bold => s.bold = true,
                    Mark::Italic => s.italic = true,
                    Mark::Strike => s.strike = true,
                    Mark::Code => s.font = Some("mono".into()),
                });
            }
            let mut st = self.current_style_at(Cursor {
                slot: at.slot,
                offset: inner.start,
            });
            match apply {
                Mark::Bold => st.bold = false,
                Mark::Italic => st.italic = false,
                Mark::Strike => st.strike = false,
                Mark::Code => st.font = None,
            }
            self.set_head(Cursor {
                slot: at.slot,
                offset: inner.end,
            });
            self.typing = Some(st);
            return;
        }
    }

    fn current_style_at(&self, c: Cursor) -> Style {
        match (&self.blocks[c.slot.block].kind, c.slot.cell) {
            (Kind::Text { runs: r, .. }, None) => runs::style_at(r, c.offset),
            (Kind::Table { rows, .. }, Some((ri, col))) => runs::style_at(&rows[ri][col], c.offset),
            _ => Style::default(),
        }
    }

    /// A shortcut is its own undo step: undo gives back what was typed.
    fn undo_point(&mut self) {
        self.undo.push(self.snapshot());
        self.redo.clear();
        self.last = Last::Other;
    }
}

/// The caret's row and column, and the table's header flag and rows.
type TableHere<'a> = (usize, usize, &'a mut bool, &'a mut Vec<Vec<Vec<Run>>>);

#[derive(Clone, Copy)]
enum Mark {
    Bold,
    Italic,
    Strike,
    Code,
}

fn same_list(have: Form, want: Form) -> bool {
    match (have, want) {
        (Form::Item(a, _), Form::Item(b, _)) => a == b,
        (a, b) => a == b,
    }
}

/// A document's blocks as the editor's flat list.
fn flatten(blocks: &[Block], quote: u8, out: &mut Vec<EBlock>) {
    for b in blocks {
        let kind = match b {
            Block::Para { align, runs } => Kind::Text {
                form: Form::Para,
                align: *align,
                runs: runs.clone(),
            },
            Block::Heading { level, align, runs } => Kind::Text {
                form: Form::Heading((*level).clamp(1, 3)),
                align: *align,
                runs: runs.clone(),
            },
            Block::Item {
                list,
                depth,
                align,
                runs,
            } => Kind::Text {
                form: Form::Item(*list, *depth),
                align: *align,
                runs: runs.clone(),
            },
            Block::Quote(inner) => {
                flatten(inner, quote.saturating_add(1), out);
                continue;
            }
            Block::Code(t) => Kind::Code(t.clone()),
            Block::Rule => Kind::Rule,
            Block::Image { source, alt, align } => Kind::Image {
                source: source.clone(),
                alt: alt.clone(),
                align: *align,
            },
            Block::Table { header, rows } => Kind::Table {
                header: *header,
                rows: rows.clone(),
            },
        };
        out.push(EBlock { quote, kind });
    }
}

/// The flat list as a document, quotes nested again.
fn group(blocks: &[EBlock], depth: u8) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        if blocks[i].quote > depth {
            let start = i;
            while i < blocks.len() && blocks[i].quote > depth {
                i += 1;
            }
            out.push(Block::Quote(group(&blocks[start..i], depth + 1)));
            continue;
        }
        let b = &blocks[i];
        out.push(match &b.kind {
            Kind::Text { form, align, runs } => match form {
                Form::Para => Block::Para {
                    align: *align,
                    runs: runs.clone(),
                },
                Form::Heading(level) => Block::Heading {
                    level: *level,
                    align: *align,
                    runs: runs.clone(),
                },
                Form::Item(list, depth) => Block::Item {
                    list: *list,
                    depth: *depth,
                    align: *align,
                    runs: runs.clone(),
                },
            },
            Kind::Code(t) => Block::Code(t.clone()),
            Kind::Rule => Block::Rule,
            Kind::Image { source, alt, align } => Block::Image {
                source: source.clone(),
                alt: alt.clone(),
                align: *align,
            },
            Kind::Table { header, rows } => Block::Table {
                header: *header,
                rows: rows.clone(),
            },
        });
        i += 1;
    }
    out
}
