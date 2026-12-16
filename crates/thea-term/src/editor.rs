//! The rich-text editor (content.md §1.2, plan-m4 4.3): the editor's model
//! from `thea-rtext`, laid out and drawn with the same engine as the
//! reader, so a message looks the same while written and when read. The
//! caret, selection and spelling underlines are drawn over the page.
//!
//! [`RichEditor`] is the model and lives in the app; [`EditorView`] is its
//! GTK face, which hands keys and clicks back through a [`Here`].

use crate::gtk_ui::{self, Here, buttons, column, label, modal, pad, row};
use crate::reader::{Assets, Drawn};
use crate::spell::Spell;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use thea_render::Renderer;
use thea_render::rich::{Area, Hit, Page, Theme};
use thea_rtext::edit::{Cursor, Editor, Flag, Form, Slot};
use thea_rtext::{Align, Block, Doc, List, Run, Size, Source};
use thea_screen::AssetHash;
use thea_spell::Spelling;

/// Colors offered for text, and for highlighting (named so any board can
/// read them).
const COLORS: [&str; 10] = [
    "darkred",
    "red",
    "orange",
    "goldenrod",
    "green",
    "teal",
    "blue",
    "navy",
    "purple",
    "gray",
];
const HIGHLIGHTS: [&str; 6] = [
    "yellow",
    "palegreen",
    "lightblue",
    "pink",
    "lavender",
    "lightgray",
];

/// Faces offered (bundled fonts, D-26).
const FONTS: [(&str, &str); 5] = [
    ("serif", "Serif"),
    ("mono", "Typewriter"),
    ("script", "Handwriting"),
    ("logotype", "Engraved"),
    ("sans", "Plain"),
];

const SIZES: [(Size, &str); 5] = [
    (Size::Small, "Small"),
    (Size::Normal, "Normal"),
    (Size::Large, "Large"),
    (Size::Larger, "Larger"),
    (Size::Huge, "Huge"),
];

/// Paragraph kinds, by the name the menu's action carries.
const FORMS: [(&str, &str); 5] = [
    ("para", "Paragraph"),
    ("title", "Title"),
    ("heading", "Heading"),
    ("subheading", "Subheading"),
    ("code", "Code"),
];

const SPELLINGS: [(Spelling, &str, &str); 3] = [
    (Spelling::American, "american", "American (color)"),
    (Spelling::British, "british", "British (colour)"),
    (Spelling::Both, "either", "Either"),
];

thread_local! {
    /// The last thing copied from an editor: its plain text and the rich
    /// form, used when that same text is pasted.
    static CLIP: RefCell<Option<(String, Doc)>> = const { RefCell::new(None) };
}

/// What the editor needs from the rest of the terminal each update.
pub struct Env<'a> {
    pub renderer: &'a mut Renderer,
    pub assets: &'a Assets,
    pub spell: &'a mut Spell,
    /// The board's pictures, once listed.
    pub pictures: Option<&'a [(String, AssetHash)]>,
    /// On a call (pictures come from the board).
    pub online: bool,
    /// Set when the picture picker needs the board's list.
    pub want_pictures: &'a mut bool,
}

/// The spelling menu's word.
struct Misspelled {
    slot: Slot,
    range: Range<usize>,
}

/// One line of text, or one rule or picture, for moving up and down.
struct Row {
    top: f32,
    bottom: f32,
    left: f32,
    right: f32,
    target: Target,
}

#[derive(Clone, Copy)]
enum Target {
    /// Text box, line.
    Line(usize, usize),
    Block(usize),
}

/// What is drawn over the page: selection, spelling, caret.
#[derive(Default)]
struct Overlays {
    selection: Vec<Area>,
    /// Misspelled words; `true` for the word being typed (not underlined
    /// while the page has the keyboard).
    waves: Vec<(Area, bool)>,
    caret: Option<(f32, f32, f32)>,
    /// A frame round the rule or picture the caret sits on.
    frame: Option<Area>,
    ink: (f64, f64, f64),
}

pub struct RichEditor {
    pub ed: Editor,
    /// Show it as readers will see it: no caret, no underlines, no editing.
    pub preview: bool,
    theme: Theme,
    page: Option<Rc<Page>>,
    /// The text slots in the order the page lists its text boxes.
    text_slots: Vec<Slot>,
    /// Goes up with every change to the document.
    version: u64,
    /// What the page was made for: width, version, pictures that had arrived.
    made: Option<(f32, u64, usize)>,
    /// Spelling errors by text box, for (version, spell version).
    errors: Vec<Vec<Range<usize>>>,
    errors_for: Option<(u64, u64)>,
    words: usize,
    /// Where up and down aim, kept across a run of them.
    want_x: Option<f32>,
    scroll_to_caret: bool,
    /// Give the page the keyboard again (a toolbar click or dialog).
    refocus: bool,
    menu: Option<Misspelled>,
    /// The picture picker: the picture chosen and the words for it.
    picker: Option<(Option<String>, String)>,
    want_pictures: bool,
}

impl std::fmt::Debug for RichEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RichEditor")
            .field("blocks", &self.ed.blocks().len())
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl RichEditor {
    pub fn new(doc: &Doc) -> RichEditor {
        RichEditor {
            ed: Editor::new(doc),
            preview: false,
            theme: Theme::default(),
            page: None,
            text_slots: Vec::new(),
            version: 0,
            made: None,
            errors: Vec::new(),
            errors_for: None,
            words: 0,
            want_x: None,
            scroll_to_caret: false,
            refocus: true,
            menu: None,
            picker: None,
            want_pictures: false,
        }
    }

    /// Whether anything was typed or changed since the editor opened.
    pub fn changed(&self) -> bool {
        self.version > 0
    }

    /// Makes a change to the document.
    fn edit(&mut self, f: impl FnOnce(&mut Editor)) {
        f(&mut self.ed);
        self.version += 1;
        self.want_x = None;
        self.scroll_to_caret = true;
        self.refocus = true;
    }

    /// Moves the caret (no change to the document).
    fn go(&mut self, c: Cursor, extend: bool) {
        self.ed.set_cursor(c, extend);
        self.scroll_to_caret = true;
    }

    // ----- layout ----------------------------------------------------------

    fn lay_out(&mut self, width: f32, env: &mut Env) {
        let names: BTreeMap<&str, AssetHash> = env
            .pictures
            .unwrap_or_default()
            .iter()
            .map(|(n, h)| (n.as_str(), *h))
            .collect();
        let doc = if self.preview {
            self.ed.to_doc()
        } else {
            self.ed.layout_doc()
        };
        let have = doc
            .pictures()
            .iter()
            .filter(|n| names.get(*n).is_some_and(|h| env.assets.contains_key(h)))
            .count();
        let want = (width, self.version + u64::from(self.preview) * (1 << 62), have);
        if self.made == Some(want) && self.page.is_some() {
            return;
        }
        let assets = env.assets;
        let mut find = |s: &Source| match s {
            Source::Asset(name) => {
                let hash = *names.get(name.as_str())?;
                Some((hash, assets.get(&hash)?.clone()))
            }
            Source::Attachment(_) => None,
        };
        let mut warnings = Vec::new();
        let page = env
            .renderer
            .lay_out_document(&doc, width, &self.theme, &mut find, &mut warnings);
        for w in warnings {
            eprintln!("thea-term: {w}");
        }
        self.text_slots = self.ed.text_slots();
        // Counted here too: a message opened to change has its words at
        // once, not after the first key (T16).
        self.count_words();
        if !self.preview && self.text_slots.len() != page.texts.len() {
            eprintln!(
                "thea-term: the editor's layout lost its place ({} text slots, {} boxes)",
                self.text_slots.len(),
                page.texts.len()
            );
        }
        self.page = Some(Rc::new(page));
        self.made = Some(want);
    }

    fn check_spelling(&mut self, env: &Env) {
        let want = (self.version, env.spell.version + u64::from(env.spell.on));
        if self.errors_for == Some(want) {
            return;
        }
        self.errors = self
            .text_slots
            .iter()
            .map(|s| {
                if self.ed.is_code(*s) {
                    Vec::new()
                } else {
                    env.spell.check(&self.ed.slot_text(*s))
                }
            })
            .collect();
        self.count_words();
        self.errors_for = Some(want);
    }

    fn count_words(&mut self) {
        self.words = self
            .text_slots
            .iter()
            .filter(|s| !self.ed.is_code(**s))
            .map(|s| word_count(&self.ed.slot_text(*s)))
            .sum();
    }

    fn text_index(&self, slot: Slot) -> Option<usize> {
        self.text_slots.iter().position(|s| *s == slot)
    }

    fn cursor_of(&self, hit: Hit) -> Option<Cursor> {
        match hit {
            Hit::Text(i, offset) => Some(Cursor {
                slot: *self.text_slots.get(i)?,
                offset,
            }),
            Hit::Block(b) => Some(Cursor::at(b, 0)),
        }
    }

    /// The caret's x, top and height on the page.
    fn caret(&self, c: Cursor) -> Option<(f32, f32, f32)> {
        let page = self.page.as_ref()?;
        match self.text_index(c.slot) {
            Some(i) => page.caret(i, c.offset),
            None => {
                let b = page.blocks.get(c.slot.block)?;
                Some((b.rect.left() - 3.0, b.rect.top(), b.rect.height()))
            }
        }
    }

    fn rows(&self) -> Vec<Row> {
        let Some(page) = &self.page else { return Vec::new() };
        let mut rows = Vec::new();
        for (i, t) in page.texts.iter().enumerate() {
            for (l, line) in t.lines.iter().enumerate() {
                rows.push(Row {
                    top: line.top,
                    bottom: line.top + line.height,
                    left: t.rect.left(),
                    right: t.rect.right(),
                    target: Target::Line(i, l),
                });
            }
        }
        for (b, bx) in page.blocks.iter().enumerate().filter(|(_, b)| b.whole) {
            rows.push(Row {
                top: bx.rect.top(),
                bottom: bx.rect.bottom(),
                left: bx.rect.left(),
                right: bx.rect.right(),
                target: Target::Block(b),
            });
        }
        rows
    }

    /// The position a line up or down (`down`), aiming at `want_x`; `skip`
    /// page units more for Page Up and Page Down.
    fn vertical(&self, down: bool, skip: f32) -> Option<(Cursor, f32)> {
        let page = self.page.as_ref()?;
        let (x, top, h) = self.caret(self.ed.head)?;
        let x = self.want_x.unwrap_or(x);
        let (from_top, from_bottom) = if down {
            (top + skip, top + h + skip)
        } else {
            (top - skip, top - skip)
        };
        let rows = self.rows();
        let candidates: Vec<&Row> = rows
            .iter()
            .filter(|r| {
                if down {
                    r.top > from_top + 0.5 && r.top >= from_bottom - h * 0.5
                } else {
                    r.bottom < from_bottom - 0.5 + h * 0.5 && r.top < from_top - 0.5
                }
            })
            .collect();
        let over: Vec<&&Row> = candidates
            .iter()
            .filter(|r| x >= r.left && x <= r.right)
            .collect();
        let pool: Vec<&Row> = if over.is_empty() {
            candidates
        } else {
            over.into_iter().copied().collect()
        };
        let best = if down {
            pool.iter().min_by(|a, b| a.top.total_cmp(&b.top))
        } else {
            pool.iter().max_by(|a, b| a.top.total_cmp(&b.top))
        };
        let Some(best) = best else {
            let end = if down {
                self.ed.doc_end()
            } else {
                self.ed.doc_start()
            };
            return Some((end, x));
        };
        let c = match best.target {
            Target::Line(i, l) => {
                let line = page.texts.get(i)?.lines.get(l)?;
                let offset = line
                    .stops
                    .iter()
                    .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
                    .map_or(0, |s| s.0);
                Cursor {
                    slot: *self.text_slots.get(i)?,
                    offset,
                }
            }
            Target::Block(b) => Cursor::at(b, 0),
        };
        Some((c, x))
    }

    /// The start or end of the caret's line.
    fn line_end(&self, end: bool) -> Option<Cursor> {
        let page = self.page.as_ref()?;
        let head = self.ed.head;
        let i = self.text_index(head.slot)?;
        let (_, top, _) = page.caret(i, head.offset)?;
        let t = page.texts.get(i)?;
        let (n, line) = t
            .lines
            .iter()
            .enumerate()
            .find(|(_, l)| (l.top - top).abs() < 0.5)?;
        let mut offset = if end {
            line.stops.last()?.0
        } else {
            line.stops.first()?.0
        };
        // A wrapped line ends before the space it wrapped at.
        if end && n + 1 < t.lines.len() {
            let text = self.ed.slot_text(head.slot);
            if let Some(ch) = text[..offset.min(text.len())].chars().next_back()
                && ch.is_whitespace()
            {
                offset -= ch.len_utf8();
            }
        }
        Some(Cursor {
            slot: head.slot,
            offset,
        })
    }

    // ----- keyboard ----------------------------------------------------------

    /// A key the input method did not take; `false` when it means nothing
    /// here. `view_h` is how much of the page shows, for Page Up and Down.
    fn key(&mut self, key: gdk::Key, cmd: bool, shift: bool, alt: bool, view_h: f32) -> bool {
        use gdk::Key as K;
        let letter = key.to_lower();
        match key {
            K::Left | K::Right | K::KP_Left | K::KP_Right => {
                let right = matches!(key, K::Right | K::KP_Right);
                self.ed.move_by(right, cmd || alt, shift);
                self.want_x = None;
                self.scroll_to_caret = true;
            }
            K::Up | K::Down | K::Page_Up | K::Page_Down | K::KP_Up | K::KP_Down => {
                let down = matches!(key, K::Down | K::Page_Down | K::KP_Down);
                let skip = if matches!(key, K::Page_Up | K::Page_Down) {
                    view_h * 0.9
                } else {
                    0.0
                };
                if let Some((c, x)) = self.vertical(down, skip) {
                    self.go(c, shift);
                    self.want_x = Some(x);
                }
            }
            K::Home | K::End | K::KP_Home | K::KP_End => {
                let end = matches!(key, K::End | K::KP_End);
                let c = if cmd {
                    Some(if end {
                        self.ed.doc_end()
                    } else {
                        self.ed.doc_start()
                    })
                } else {
                    self.line_end(end)
                };
                if let Some(c) = c {
                    self.go(c, shift);
                }
                self.want_x = None;
            }
            K::BackSpace | K::Delete | K::KP_Delete => {
                let forward = key != K::BackSpace;
                self.edit(|ed| ed.delete(forward, cmd));
            }
            K::Return | K::KP_Enter if shift => self.edit(Editor::line_break),
            K::Return | K::KP_Enter => self.edit(Editor::enter),
            K::Tab if self.ed.in_code() && !shift => self.edit(|ed| ed.type_text("\t")),
            K::Tab | K::ISO_Left_Tab => {
                let more = key == K::Tab && !shift;
                self.edit(|ed| ed.indent(more));
            }
            _ if !cmd => return false,
            _ if letter == K::a => self.ed.select_all(),
            _ if letter == K::b => self.edit(|ed| ed.toggle(Flag::Bold)),
            _ if letter == K::i => self.edit(|ed| ed.toggle(Flag::Italic)),
            _ if letter == K::u => self.edit(|ed| ed.toggle(Flag::Underline)),
            _ if letter == K::z && shift => self.edit(|ed| {
                ed.redo();
            }),
            _ if letter == K::z => self.edit(|ed| {
                ed.undo();
            }),
            _ if letter == K::y => self.edit(|ed| {
                ed.redo();
            }),
            _ => return false,
        }
        true
    }

    fn type_text(&mut self, text: &str) {
        if !self.preview {
            self.edit(|ed| ed.type_text(text));
        }
    }

    /// Copies the selection (plain text for other programs, the rich form
    /// for editors here); the plain text, if anything was selected.
    fn copy(&self) -> Option<String> {
        if !self.ed.has_selection() {
            return None;
        }
        let doc = self.ed.selected_doc();
        let plain = thea_rtext::plain(&doc);
        CLIP.with(|c| *c.borrow_mut() = Some((plain.clone(), doc)));
        Some(plain)
    }

    fn cut(&mut self) -> Option<String> {
        let plain = self.copy()?;
        self.edit(Editor::delete_selection);
        Some(plain)
    }

    fn paste(&mut self, text: &str) {
        if self.preview {
            return;
        }
        let text = text.replace("\r\n", "\n");
        if self.ed.in_code() {
            return self.edit(|ed| ed.paste(&Doc::new(vec![Block::Code(text)])));
        }
        let doc = CLIP.with(|c| match &*c.borrow() {
            Some((plain, doc)) if *plain == text => doc.clone(),
            _ if looks_like_markdown(&text) => thea_rtext::from_markdown(&text),
            _ => plain_doc(&text),
        });
        self.edit(|ed| ed.paste(&doc));
    }

    // ----- the pointer -------------------------------------------------------

    fn hit(&self, x: f64, y: f64) -> Option<Cursor> {
        let page = self.page.as_ref()?;
        if y as f32 > page.height {
            return Some(self.ed.doc_end());
        }
        page.hit(x as f32, y as f32).and_then(|h| self.cursor_of(h))
    }

    /// The button went down: the caret goes there (or the selection
    /// stretches to it, with Shift).
    fn press(&mut self, x: f64, y: f64, shift: bool) {
        if let Some(c) = self.hit(x, y) {
            self.ed.set_cursor(c, shift);
            self.want_x = None;
        }
    }

    fn drag_to(&mut self, x: f64, y: f64) {
        if let Some(c) = self.hit(x, y) {
            self.go(c, true);
        }
    }

    fn select_word(&mut self, x: f64, y: f64) {
        let Some(c) = self.hit(x, y) else { return };
        let r = self.ed.word_at(c);
        let at = |offset| Cursor { slot: c.slot, offset };
        self.ed.set_cursor(at(r.start), false);
        self.ed.set_cursor(at(r.end), true);
    }

    /// A right click: the caret goes there unless it is inside the
    /// selection; the misspelled word there, if any.
    fn right_click(&mut self, x: f64, y: f64) -> Option<String> {
        let c = self.hit(x, y)?;
        let (s, e) = self.ed.selection();
        let inside = self.ed.has_selection() && c >= s && c <= e;
        if !inside {
            self.ed.set_cursor(c, false);
        }
        let i = self.text_index(c.slot)?;
        let range = self
            .errors
            .get(i)?
            .iter()
            .find(|r| c.offset >= r.start && c.offset <= r.end)?
            .clone();
        let word = self.ed.slot_text(c.slot).get(range.clone())?.to_string();
        self.menu = Some(Misspelled { slot: c.slot, range });
        Some(word)
    }

    /// The spelling menu's fix.
    fn fix(&mut self, with: &str) {
        if let Some(m) = self.menu.take() {
            self.edit(|ed| ed.replace(m.slot, m.range, with));
        }
    }

    // ----- what is drawn over the page ----------------------------------------

    fn overlays(&self) -> Overlays {
        let ink = self.theme.ink;
        let mut o = Overlays {
            ink: (
                f64::from(ink.0) / 255.0,
                f64::from(ink.1) / 255.0,
                f64::from(ink.2) / 255.0,
            ),
            ..Overlays::default()
        };
        let Some(page) = &self.page else { return o };
        if self.preview {
            return o;
        }
        if self.ed.has_selection() {
            let (s, e) = self.ed.selection();
            for (i, slot) in self.text_slots.iter().enumerate() {
                if *slot < s.slot || *slot > e.slot {
                    continue;
                }
                let a = if *slot == s.slot { s.offset } else { 0 };
                let b = if *slot == e.slot {
                    e.offset
                } else {
                    self.ed.slot_text(*slot).len()
                };
                o.selection.extend(page.ranges(i, a, b));
            }
            for (b, bx) in page.blocks.iter().enumerate().filter(|(_, b)| b.whole) {
                let slot = Slot::block(b);
                if slot >= s.slot && slot <= e.slot {
                    o.selection.push(bx.rect);
                }
            }
        }
        for (i, errs) in self.errors.iter().enumerate() {
            for r in errs {
                let typing =
                    self.text_slots.get(i) == Some(&self.ed.head.slot) && self.ed.head.offset == r.end;
                for a in page.ranges(i, r.start, r.end) {
                    o.waves.push((a, typing));
                }
            }
        }
        o.caret = self.caret(self.ed.head);
        if self.text_index(self.ed.head.slot).is_none() {
            o.frame = page.blocks.get(self.ed.head.slot.block).map(|b| b.rect);
        }
        o
    }

    // ----- the toolbar's own state -------------------------------------------

    fn block_name(&self) -> &'static str {
        match (self.ed.in_code(), self.ed.form_here()) {
            (true, _) => "code",
            (_, Some(Form::Heading(1))) => "title",
            (_, Some(Form::Heading(2))) => "heading",
            (_, Some(Form::Heading(_))) => "subheading",
            (_, Some(Form::Item(..))) => "list",
            _ => "para",
        }
    }

    fn set_block(&mut self, name: &str) {
        let code = self.ed.in_code();
        if name == "code" {
            return self.edit(Editor::toggle_code);
        }
        let f = match name {
            "title" => Form::Heading(1),
            "heading" => Form::Heading(2),
            "subheading" => Form::Heading(3),
            _ => Form::Para,
        };
        if code {
            self.edit(Editor::toggle_code);
        }
        self.edit(|ed| ed.set_form_selected(f));
    }

    fn toggle_list(&mut self, list: List) {
        let on = matches!(self.ed.form_here(), Some(Form::Item(l, _)) if l == list);
        let f = if on { Form::Para } else { Form::Item(list, 0) };
        self.edit(|ed| ed.set_form_selected(f));
    }

    fn insert_picture(&mut self) {
        if let Some((Some(name), alt)) = self.picker.take() {
            let a = alt.trim().to_string();
            self.edit(|ed| ed.insert_image(Source::Asset(name), a));
        }
    }
}

// ----- the editor in GTK4 ------------------------------------------------------

/// What the page's drawing needs, shared with its draw function.
#[derive(Default)]
struct Shared {
    drawn: Drawn,
    over: Overlays,
    preview: bool,
    paper: (f64, f64, f64),
    /// A stretch of the page (top, bottom) to scroll into view once the
    /// page is as tall as it now is.
    want_seen: Option<(f64, f64)>,
}

/// The editor's widgets: toolbar, page, word count.
pub struct EditorView {
    pub widget: gtk::Box,
    area: gtk::DrawingArea,
    scroll: gtk::ScrolledWindow,
    im: gtk::IMMulticontext,
    shared: Rc<RefCell<Shared>>,
    actions: gio::SimpleActionGroup,
    editing: gtk::Box,
    /// The toolbar's groups of buttons, and the width they were packed
    /// into lines for.
    groups: Vec<gtk::Box>,
    packed_for: i32,
    undo: gtk::Button,
    redo: gtk::Button,
    flags: Vec<(Flag, gtk::ToggleButton)>,
    lists: Vec<(List, gtk::ToggleButton)>,
    quote: gtk::ToggleButton,
    block: gtk::MenuButton,
    /// What the Paragraph button's tooltip says the form is.
    block_now: String,
    aligns: Vec<(Align, gtk::ToggleButton)>,
    link: gtk::ToggleButton,
    spell_on: gtk::CheckButton,
    preview: gtk::CheckButton,
    words: gtk::Label,
    picker: Option<Picker>,
    here: Here<RichEditor>,
}

impl std::fmt::Debug for EditorView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditorView").finish_non_exhaustive()
    }
}

/// The board's pictures as the picker lists them: name, and whether it
/// has arrived.
type Listed = Vec<(String, bool)>;

/// The picture picker's window.
struct Picker {
    window: gtk::Window,
    list: gtk::ListBox,
    names: Rc<RefCell<Vec<String>>>,
    /// What the list shows: on a call, and the pictures (once listed)
    /// with whether each has arrived.
    shown: Option<(bool, Option<Listed>)>,
    insert: gtk::Button,
}

impl Drop for Picker {
    fn drop(&mut self) {
        self.window.destroy();
    }
}

impl Drop for EditorView {
    fn drop(&mut self) {
        if let Some(p) = self.area.first_child() {
            p.unparent();
        }
    }
}

/// A square toggle button on the toolbar (D-106); `on` hears it clicked.
fn toggle(icon: &str, name: &str, tip: &str, on: impl Fn() + 'static) -> gtk::ToggleButton {
    let b = thea_icons::toggle(icon, name, tip);
    b.connect_clicked(move |_| on());
    b
}

/// A square drop-down menu button on the toolbar.
fn menu_button(icon: &str, name: &str, tip: &str, menu: &gio::Menu) -> gtk::MenuButton {
    thea_icons::menu(icon, name, tip, menu.upcast_ref())
}

/// A labeled menu item that runs `action` with `target`.
fn item(menu: &gio::Menu, text: &str, action: &str, target: &str) {
    let i = gio::MenuItem::new(Some(&text.replace('_', "__")), None);
    i.set_action_and_target_value(Some(action), Some(&target.to_variant()));
    menu.append_item(&i);
}

/// Colored buttons for the Color and Highlight menus: a menu model cannot
/// show colors. Each swatch is a square of its color, its name in its
/// tooltip.
fn swatches(
    (icon, text, tip): (&str, &str, &str),
    none: &str,
    names: &[&str],
    pick: impl Fn(Option<String>) + Clone + 'static,
) -> gtk::MenuButton {
    swatch_style();
    let grid = gtk::Grid::builder().row_spacing(4).column_spacing(4).build();
    pad(&grid, 6);
    let pop = gtk::Popover::new();
    let none_button = {
        let (pick, pop) = (pick.clone(), pop.downgrade());
        gtk_ui::tool("edit-clear-symbolic", none, "", move || {
            pick(None);
            if let Some(p) = pop.upgrade() {
                p.popdown();
            }
        })
    };
    // Two rows of squares under the "none" button.
    let across = names.len().div_ceil(2).max(1);
    none_button.set_halign(gtk::Align::Start);
    grid.attach(&none_button, 0, 0, across as i32, 1);
    for (n, name) in names.iter().enumerate() {
        let b = {
            let (pick, pop, name) = (pick.clone(), pop.downgrade(), name.to_string());
            let b = gtk::Button::new();
            b.connect_clicked(move |_| {
                pick(Some(name.clone()));
                if let Some(p) = pop.upgrade() {
                    p.popdown();
                }
            });
            b
        };
        thea_icons::name_it(&b, name, "");
        b.add_css_class("swatch");
        b.add_css_class(&format!("swatch-{name}"));
        grid.attach(&b, (n % across) as i32, (n / across + 1) as i32, 1, 1);
    }
    pop.set_child(Some(&grid));
    let b = gtk::MenuButton::new();
    b.set_icon_name(icon);
    b.set_popover(Some(&pop));
    thea_icons::name_it(&b, text, tip);
    b
}

/// The swatches' colors, once for the whole display.
fn swatch_style() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    // Square swatches; a thin edge in the text color keeps white and
    // black ones apart from the popover in light and dark.
    let mut css = String::from(
        "button.swatch { min-width: 24px; min-height: 24px; padding: 0; \
         border: 1px solid alpha(currentColor, 0.35); }\n",
    );
    for name in COLORS.iter().chain(HIGHLIGHTS.iter()) {
        let (r, g, b) = swatch(name);
        css.push_str(&format!(
            "button.swatch-{name} {{ background: rgb({r},{g},{b}); }}\n"
        ));
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Adds an action to `group` that runs `f` with its string target.
fn on_string(group: &gio::SimpleActionGroup, name: &str, f: impl Fn(&str) + 'static) {
    let a = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
    a.connect_activate(move |_, v| {
        if let Some(s) = v.and_then(|v| v.get::<String>()) {
            f(&s);
        }
    });
    group.add_action(&a);
}

/// A radio choice: the menu shows which is on from the action's state.
fn on_choice(group: &gio::SimpleActionGroup, name: &str, now: &str, f: impl Fn(&str) + 'static) {
    let a = gio::SimpleAction::new_stateful(name, Some(glib::VariantTy::STRING), &now.to_variant());
    a.connect_activate(move |_, v| {
        if let Some(s) = v.and_then(|v| v.get::<String>()) {
            f(&s);
        }
    });
    group.add_action(&a);
}

fn on_plain(group: &gio::SimpleActionGroup, name: &str, f: impl Fn() + 'static) {
    let a = gio::SimpleAction::new(name, None);
    a.connect_activate(move |_, _| f());
    group.add_action(&a);
}

/// The window a widget is in, for dialogs.
fn window_of(w: &impl IsA<gtk::Widget>) -> Option<gtk::Window> {
    w.root().and_downcast::<gtk::Window>()
}

impl EditorView {
    pub fn new(here: Here<RichEditor>) -> EditorView {
        let area = gtk::DrawingArea::builder()
            .hexpand(true)
            .vexpand(true)
            .focusable(true)
            .can_focus(true)
            .focus_on_click(true)
            .build();
        area.set_cursor_from_name(Some("text"));
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&area)
            .vexpand(true)
            .hexpand(true)
            .build();
        let shared = Rc::new(RefCell::new(Shared::default()));
        {
            let shared = shared.clone();
            area.set_draw_func(move |a, cr, w, h| draw(a, cr, w, h, &mut shared.borrow_mut()));
        }
        area.connect_resize(|_, _, _| gtk_ui::later());
        {
            let weak = area.downgrade();
            scroll.vadjustment().connect_value_changed(move |_| {
                if let Some(a) = weak.upgrade() {
                    a.queue_draw();
                }
            });
            // The page grew: now the caret can be scrolled to.
            let shared = shared.clone();
            scroll.vadjustment().connect_changed(move |adj| {
                let want = shared.borrow().want_seen;
                if let Some(want) = want
                    && show_stretch(adj, want)
                {
                    shared.borrow_mut().want_seen = None;
                }
            });
        }
        let im = gtk::IMMulticontext::new();
        im.set_client_widget(Some(&area));
        {
            let here = here.clone();
            im.connect_commit(move |_, text| {
                let text = text.to_string();
                here.run(|e| e.type_text(&text));
            });
        }
        let actions = gio::SimpleActionGroup::new();
        Self::keys(&area, &scroll, &im, &here, &actions);
        Self::pointer(&area, &here, &actions);
        Self::actions(&actions, &area, &here);
        // Groups of buttons, packed into as few lines as the width allows
        // (see `pack`).
        let editing = column(4);
        let mut groups: Vec<gtk::Box> = Vec::new();
        let group = |groups: &mut Vec<gtk::Box>, b: &gtk::Box| groups.push(b.clone());
        let (undo, redo) = (
            gtk_ui::tool("edit-undo-symbolic", "Undo", "Ctrl+Z", {
                let here = here.clone();
                move || {
                    here.run(|e| {
                        e.edit(|ed| {
                            ed.undo();
                        })
                    })
                }
            }),
            gtk_ui::tool("edit-redo-symbolic", "Redo", "Ctrl+Y", {
                let here = here.clone();
                move || {
                    here.run(|e| {
                        e.edit(|ed| {
                            ed.redo();
                        })
                    })
                }
            }),
        );
        let first = row(4);
        first.append(&undo);
        first.append(&redo);
        group(&mut groups, &first);
        let first = row(4);
        let mut flags = Vec::new();
        for (flag, icon, name, tip) in [
            (Flag::Bold, "format-text-bold-symbolic", "Bold", "Ctrl+B"),
            (Flag::Italic, "format-text-italic-symbolic", "Italic", "Ctrl+I"),
            (
                Flag::Underline,
                "format-text-underline-symbolic",
                "Underline",
                "Ctrl+U",
            ),
            (
                Flag::Strike,
                "format-text-strikethrough-symbolic",
                "Strike through",
                "",
            ),
        ] {
            let here = here.clone();
            let b = toggle(icon, name, tip, move || {
                here.run(|e| e.edit(|ed| ed.toggle(flag)))
            });
            first.append(&b);
            flags.push((flag, b));
        }
        group(&mut groups, &first);
        let first = row(4);
        first.append(&swatches(
            ("thea-text-color-symbolic", "Color", "The color of the words"),
            "Usual color",
            &COLORS,
            {
                let here = here.clone();
                move |c| here.run(|e| e.edit(|ed| ed.set_color(c)))
            },
        ));
        first.append(&swatches(
            ("thea-highlight-symbolic", "Highlight", "A color behind the words"),
            "No highlight",
            &HIGHLIGHTS,
            {
                let here = here.clone();
                move |c| here.run(|e| e.edit(|ed| ed.set_highlight(c)))
            },
        ));
        let fonts = gio::Menu::new();
        for (face, name) in FONTS {
            item(&fonts, name, "ed.font", face);
        }
        first.append(&menu_button("font-select-symbolic", "Font", "", &fonts));
        let sizes = gio::Menu::new();
        for (_, name) in SIZES {
            item(&sizes, name, "ed.size", name);
        }
        first.append(&menu_button("thea-text-size-symbolic", "Size", "", &sizes));
        group(&mut groups, &first);

        let second = row(4);
        let mut lists = Vec::new();
        for (list, icon, name) in [
            (List::Bullet, "thea-list-bullet-symbolic", "Bulleted list"),
            (List::Number, "thea-list-number-symbolic", "Numbered list"),
        ] {
            let here = here.clone();
            let b = toggle(icon, name, "", move || here.run(|e| e.toggle_list(list)));
            second.append(&b);
            lists.push((list, b));
        }
        for (icon, name, tip, more) in [
            (
                "format-indent-less-symbolic",
                "Outdent",
                "Less indent (Shift+Tab)",
                false,
            ),
            ("format-indent-more-symbolic", "Indent", "More indent (Tab)", true),
        ] {
            let here = here.clone();
            second.append(&gtk_ui::tool(icon, name, tip, move || {
                here.run(|e| e.edit(|ed| ed.indent(more)))
            }));
        }
        let quote = {
            let here = here.clone();
            toggle(
                "thea-quote-symbolic",
                "Quote",
                "Set it apart, with a bar",
                move || {
                    here.run(|e| {
                        let quoted = e.ed.quote_here() > 0;
                        e.edit(|ed| ed.quote(!quoted));
                    })
                },
            )
        };
        second.append(&quote);
        group(&mut groups, &second);
        let second = row(4);
        let forms = gio::Menu::new();
        for (name, text) in FORMS {
            item(&forms, text, "ed.block", name);
        }
        let block = menu_button("thea-paragraph-symbolic", "Paragraph", "Now: Paragraph", &forms);
        second.append(&block);
        group(&mut groups, &second);

        let third = row(4);
        let mut aligns = Vec::new();
        for (a, icon, name, tip) in [
            (
                Align::Left,
                "format-justify-left-symbolic",
                "Left",
                "Line up on the left",
            ),
            (
                Align::Center,
                "format-justify-center-symbolic",
                "Center",
                "Center each line",
            ),
            (
                Align::Right,
                "format-justify-right-symbolic",
                "Right",
                "Line up on the right",
            ),
            (
                Align::Justify,
                "format-justify-fill-symbolic",
                "Justify",
                "Line up on both sides",
            ),
        ] {
            let here = here.clone();
            let b = toggle(icon, name, tip, move || {
                here.run(|e| e.edit(|ed| ed.set_align(a)))
            });
            third.append(&b);
            aligns.push((a, b));
        }
        group(&mut groups, &third);
        let third = row(4);
        let link = {
            let area = area.downgrade();
            toggle("insert-link-symbolic", "Link", "Ctrl+K", move || {
                if let Some(a) = area.upgrade() {
                    let _ = a.activate_action("ed.link", None);
                }
            })
        };
        third.append(&link);
        third.append(&gtk_ui::tool(
            "insert-image-symbolic",
            "Picture",
            "Put in one of the board's pictures",
            {
                let here = here.clone();
                move || {
                    here.run(|e| {
                        e.picker = Some((None, String::new()));
                        // Asked each time: the admin may have added pictures
                        // since the list was last fetched.
                        e.want_pictures = true;
                    })
                }
            },
        ));
        let table = gio::Menu::new();
        let new_table = gio::Menu::new();
        new_table.append(Some("New table\u{2026}"), Some("ed.table-new"));
        table.append_section(None, &new_table);
        let changes = gio::Menu::new();
        for (text, name) in TABLE_CHANGES.iter().map(|(t, n, _)| (t, n)) {
            changes.append(Some(text), Some(&format!("ed.{name}")));
        }
        table.append_section(None, &changes);
        third.append(&menu_button("thea-table-symbolic", "Table", "", &table));
        third.append(&gtk_ui::tool(
            "thea-rule-symbolic",
            "Line",
            "A line across the page",
            {
                let here = here.clone();
                move || here.run(|e| e.edit(Editor::insert_rule))
            },
        ));
        group(&mut groups, &third);

        let status = row(8);
        let words = gtk_ui::line("0 words", &["dim-label"]);
        words.set_hexpand(true);
        status.append(&words);
        let spell_on = gtk::CheckButton::with_label("Spelling");
        spell_on.connect_toggled(|c| {
            let on = c.is_active();
            gtk_ui::act(|a| a.spell.set_on(on));
        });
        status.append(&spell_on);
        let which = gio::Menu::new();
        for (_, name, text) in SPELLINGS {
            item(&which, text, "ed.spelling", name);
        }
        status.append(&menu_button(
            "tools-check-spelling-symbolic",
            "Which spelling",
            "American, British or either",
            &which,
        ));
        let preview = gtk::CheckButton::with_label("As readers see it");
        {
            let here = here.clone();
            preview.connect_toggled(move |c| {
                let on = c.is_active();
                here.run(|e| {
                    e.preview = on;
                    e.made = None;
                    e.refocus = !on;
                });
            });
        }
        status.append(&preview);

        let widget = column(6);
        widget.append(&editing);
        widget.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        widget.append(&scroll);
        widget.append(&status);
        widget.insert_action_group("ed", Some(&actions));
        EditorView {
            widget,
            area,
            scroll,
            im,
            shared,
            actions,
            editing,
            groups,
            packed_for: -1,
            undo,
            redo,
            flags,
            lists,
            quote,
            block,
            block_now: "Now: Paragraph".to_string(),
            aligns,
            link,
            spell_on,
            preview,
            words,
            picker: None,
            here,
        }
    }

    fn keys(
        area: &gtk::DrawingArea,
        scroll: &gtk::ScrolledWindow,
        im: &gtk::IMMulticontext,
        here: &Here<RichEditor>,
        actions: &gio::SimpleActionGroup,
    ) {
        let keys = gtk::EventControllerKey::new();
        keys.set_im_context(Some(im));
        let (here, scroll, actions) = (here.clone(), scroll.downgrade(), actions.downgrade());
        keys.connect_key_pressed(move |_, key, _, state| {
            let cmd = state.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            let alt = state.contains(gdk::ModifierType::ALT_MASK);
            if cmd && !alt {
                let named = match key.to_lower() {
                    gdk::Key::c | gdk::Key::Insert => Some("copy"),
                    gdk::Key::x => Some("cut"),
                    gdk::Key::v => Some("paste"),
                    gdk::Key::k => Some("link"),
                    _ => None,
                };
                if let (Some(name), Some(group)) = (named, actions.upgrade()) {
                    group.activate_action(name, None);
                    return glib::Propagation::Stop;
                }
            }
            let view_h = scroll.upgrade().map_or(400.0, |s| s.height() as f32);
            let mut used = false;
            here.run(|e| used = !e.preview && e.key(key, cmd, shift, alt, view_h));
            if used {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        area.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        {
            let im = im.clone();
            focus.connect_enter(move |c| {
                im.focus_in();
                if let Some(w) = c.widget() {
                    w.queue_draw();
                }
            });
        }
        {
            let im = im.clone();
            focus.connect_leave(move |c| {
                im.focus_out();
                if let Some(w) = c.widget() {
                    w.queue_draw();
                }
            });
        }
        area.add_controller(focus);
    }

    fn pointer(area: &gtk::DrawingArea, here: &Here<RichEditor>, actions: &gio::SimpleActionGroup) {
        let click = gtk::GestureClick::builder().button(1).build();
        {
            let here = here.clone();
            click.connect_pressed(move |g, n, x, y| {
                if let Some(w) = g.widget() {
                    w.grab_focus();
                }
                let shift = g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
                here.run(|e| match n {
                    1 => e.press(x, y, shift),
                    _ => e.select_word(x, y),
                });
            });
        }
        area.add_controller(click);
        let drag = gtk::GestureDrag::builder().button(1).build();
        {
            let here = here.clone();
            drag.connect_drag_update(move |g, dx, dy| {
                if let Some((x, y)) = g.start_point() {
                    here.run(|e| e.drag_to(x + dx, y + dy));
                }
            });
        }
        area.add_controller(drag);
        let right = gtk::GestureClick::builder().button(3).build();
        {
            let (here, actions) = (here.clone(), actions.downgrade());
            right.connect_pressed(move |g, _, x, y| {
                let Some(area) = g.widget() else { return };
                area.grab_focus();
                let mut word = None;
                let mut selected = false;
                here.run(|e| {
                    if !e.preview {
                        word = e.right_click(x, y);
                    }
                    selected = e.ed.has_selection();
                });
                let mut suggestions = Vec::new();
                if let Some(w) = &word {
                    gtk_ui::act(|a| suggestions = a.spell.checker.suggest(w, 6));
                }
                if let Some(group) = actions.upgrade() {
                    for name in ["cut", "copy"] {
                        if let Some(a) = group.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                            a.set_enabled(selected);
                        }
                    }
                }
                let menu = context_menu(word.as_deref(), &suggestions);
                let pop = gtk::PopoverMenu::from_model(Some(&menu));
                pop.set_parent(&area);
                pop.set_has_arrow(false);
                pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                pop.connect_closed(|p| {
                    let p = p.clone();
                    glib::idle_add_local_once(move || p.unparent());
                });
                pop.popup();
            });
        }
        area.add_controller(right);
    }

    fn actions(group: &gio::SimpleActionGroup, area: &gtk::DrawingArea, here: &Here<RichEditor>) {
        {
            let (here, area) = (here.clone(), area.downgrade());
            on_plain(group, "copy", move || {
                let mut plain = None;
                here.run(|e| plain = e.copy());
                if let (Some(p), Some(a)) = (plain, area.upgrade()) {
                    a.clipboard().set_text(&p);
                }
            });
        }
        {
            let (here, area) = (here.clone(), area.downgrade());
            on_plain(group, "cut", move || {
                let mut plain = None;
                here.run(|e| {
                    if !e.preview {
                        plain = e.cut();
                    }
                });
                if let (Some(p), Some(a)) = (plain, area.upgrade()) {
                    a.clipboard().set_text(&p);
                }
            });
        }
        {
            let (here, area) = (here.clone(), area.downgrade());
            on_plain(group, "paste", move || {
                let Some(a) = area.upgrade() else { return };
                let here = here.clone();
                a.clipboard()
                    .read_text_async(None::<&gio::Cancellable>, move |r| {
                        if let Ok(Some(text)) = r {
                            let text = text.to_string();
                            here.run(|e| e.paste(&text));
                        }
                    });
            });
        }
        {
            let here = here.clone();
            on_plain(group, "select-all", move || here.run(|e| e.ed.select_all()));
        }
        {
            let here = here.clone();
            on_string(group, "fix", move |s| here.run(|e| e.fix(s)));
        }
        on_string(group, "spell-add", |w| gtk_ui::act(|a| a.spell.add(w)));
        on_string(group, "spell-ignore", |w| gtk_ui::act(|a| a.spell.ignore(w)));
        {
            let here = here.clone();
            on_choice(group, "font", "sans", move |face| {
                let f = (face != "sans").then(|| face.to_string());
                here.run(|e| e.edit(|ed| ed.set_font(f)));
            });
        }
        {
            let here = here.clone();
            on_choice(group, "size", "Normal", move |name| {
                if let Some((size, _)) = SIZES.iter().find(|(_, n)| *n == name) {
                    let size = *size;
                    here.run(|e| e.edit(|ed| ed.set_size(size)));
                }
            });
        }
        {
            let here = here.clone();
            on_choice(group, "block", "para", move |name| {
                here.run(|e| e.set_block(name))
            });
        }
        on_choice(group, "spelling", "american", |name| {
            if let Some((s, _, _)) = SPELLINGS.iter().find(|(_, n, _)| *n == name) {
                let s = *s;
                gtk_ui::act(|a| a.spell.set_spelling(s));
            }
        });
        {
            let (here, area) = (here.clone(), area.downgrade());
            on_plain(group, "link", move || {
                let mut now = None;
                here.run(|e| {
                    if !e.preview {
                        now = Some(e.ed.link_here().unwrap_or_default());
                    }
                });
                if let (Some(now), Some(a)) = (now, area.upgrade()) {
                    link_dialog(window_of(&a).as_ref(), &now, here.clone());
                }
            });
        }
        {
            let (here, area) = (here.clone(), area.downgrade());
            on_plain(group, "table-new", move || {
                if let Some(a) = area.upgrade() {
                    table_dialog(window_of(&a).as_ref(), here.clone());
                }
            });
        }
        for (_, name, f) in TABLE_CHANGES {
            let here = here.clone();
            on_plain(group, name, move || here.run(|e| e.edit(f)));
        }
    }

    /// Brings the widgets up to date with the editor (laying the page out
    /// again when it changed).
    pub fn refresh(&mut self, e: &mut RichEditor, env: &mut Env) {
        if std::mem::take(&mut e.want_pictures) {
            *env.want_pictures = true;
        }
        let width = self.area.width();
        if width >= 50 {
            e.lay_out((width as f32).max(200.0), env);
        }
        e.check_spelling(env);
        {
            let mut s = self.shared.borrow_mut();
            let new_page = match (&e.page, &s.drawn.page) {
                (Some(a), Some(b)) => !Rc::ptr_eq(a, b),
                (a, b) => a.is_some() != b.is_some(),
            };
            if new_page {
                s.drawn.page = e.page.clone();
                s.drawn.cache = None;
                if let Some(p) = &e.page {
                    self.area.set_content_height(p.height.ceil() as i32);
                }
            }
            s.over = e.overlays();
            s.preview = e.preview;
            let p = e.theme.paper;
            s.paper = (
                f64::from(p.0) / 255.0,
                f64::from(p.1) / 255.0,
                f64::from(p.2) / 255.0,
            );
            if std::mem::take(&mut e.scroll_to_caret)
                && let Some((x, y, h)) = s.over.caret
            {
                let want = (f64::from(y) - 8.0, f64::from(y + h) + 8.0);
                s.want_seen = (!show_stretch(&self.scroll.vadjustment(), want)).then_some(want);
                self.im
                    .set_cursor_location(&gdk::Rectangle::new(x as i32, y as i32, 1, h as i32));
            }
        }
        self.area.queue_draw();
        if std::mem::take(&mut e.refocus) && !e.preview && e.picker.is_none() {
            self.area.grab_focus();
        }
        self.area
            .set_cursor_from_name(Some(if e.preview { "default" } else { "text" }));
        self.toolbar(e, env);
        self.picture(e, env);
    }

    /// Packs the toolbar's groups into lines that fit the editor's width:
    /// as many to a line as fit, in order.
    fn pack(&mut self) {
        let width = self.widget.width();
        if width == self.packed_for {
            return;
        }
        self.packed_for = width;
        for g in &self.groups {
            if let Some(p) = g.parent().and_downcast::<gtk::Box>() {
                p.remove(g);
            }
        }
        gtk_ui::empty(&self.editing);
        const GAP: i32 = 12;
        let mut line = row(GAP);
        let mut used = 0;
        for g in &self.groups {
            let (_, natural, _, _) = g.measure(gtk::Orientation::Horizontal, -1);
            if used > 0 && used + GAP + natural > width {
                self.editing.append(&line);
                line = row(GAP);
                used = 0;
            }
            used += if used > 0 { GAP } else { 0 } + natural;
            line.append(g);
        }
        self.editing.append(&line);
    }

    fn toolbar(&mut self, e: &RichEditor, env: &Env) {
        self.pack();
        let st = e.ed.current_style();
        self.editing.set_sensitive(!e.preview);
        self.undo.set_sensitive(e.ed.can_undo());
        self.redo.set_sensitive(e.ed.can_redo());
        for (flag, b) in &self.flags {
            let on = match flag {
                Flag::Bold => st.bold,
                Flag::Italic => st.italic,
                Flag::Underline => st.underline,
                _ => st.strike,
            };
            set_on(b, on);
        }
        let form = e.ed.form_here();
        for (list, b) in &self.lists {
            set_on(b, matches!(form, Some(Form::Item(l, _)) if l == *list));
        }
        set_on(&self.quote, e.ed.quote_here() > 0);
        let block = e.block_name();
        let label = match block {
            "list" => "List",
            name => FORMS
                .iter()
                .find(|(n, _)| *n == name)
                .map_or("Paragraph", |f| f.1),
        };
        // The button shows only its icon: the paragraph's form is in its
        // tooltip and accessible description.
        let now = format!("Now: {label}");
        if self.block_now != now {
            thea_icons::name_it(&self.block, "Paragraph", &now);
            self.block_now = now;
        }
        let align = e.ed.align_here();
        for (a, b) in &self.aligns {
            set_on(b, *a == align);
        }
        set_on(&self.link, st.link.is_some());
        let state = |name: &str, now: &str| {
            if let Some(a) = self.actions.lookup_action(name)
                && a.state().and_then(|s| s.get::<String>()).as_deref() != Some(now)
            {
                a.change_state(&now.to_variant());
            }
        };
        state("font", st.font.as_deref().unwrap_or("sans"));
        state(
            "size",
            SIZES
                .iter()
                .find(|(s, _)| *s == st.size)
                .map_or("Normal", |s| s.1),
        );
        state("block", block);
        state(
            "spelling",
            SPELLINGS
                .iter()
                .find(|(s, _, _)| *s == env.spell.spelling)
                .map_or("american", |s| s.1),
        );
        let enable = |name: &str, on: bool| {
            if let Some(a) = self
                .actions
                .lookup_action(name)
                .and_downcast::<gio::SimpleAction>()
                && a.is_enabled() != on
            {
                a.set_enabled(on);
            }
        };
        let in_table = e.ed.in_table();
        for (_, name, _) in TABLE_CHANGES {
            enable(name, in_table);
        }
        // Ctrl+C and Ctrl+X go through these actions too.
        let selected = e.ed.has_selection();
        enable("copy", selected);
        enable("cut", selected && !e.preview);
        if self.spell_on.is_active() != env.spell.on {
            self.spell_on.set_active(env.spell.on);
        }
        if self.preview.is_active() != e.preview {
            self.preview.set_active(e.preview);
        }
        let words = match (e.words, e.preview) {
            (1, false) => "1 word".to_string(),
            (n, false) => format!("{n} words"),
            (1, true) => "1 word \u{b7} as readers will see it".to_string(),
            (n, true) => format!("{n} words \u{b7} as readers will see it"),
        };
        gtk_ui::set_label(&self.words, &words);
    }

    /// The picture picker, while the editor wants it.
    fn picture(&mut self, e: &mut RichEditor, env: &Env) {
        let Some((chosen, _)) = &e.picker else {
            self.picker = None;
            return;
        };
        if self.picker.is_none() {
            self.picker = Some(picker_window(window_of(&self.area).as_ref(), self.here.clone()));
        }
        let Some(p) = &mut self.picker else { return };
        let list: Option<Listed> = env.pictures.map(|l| {
            l.iter()
                .map(|(n, h)| (n.clone(), env.assets.contains_key(h)))
                .collect()
        });
        let now = Some((env.online, list));
        if p.shown != now {
            let list = now.as_ref().and_then(|n| n.1.clone());
            p.list.remove_all();
            p.names.borrow_mut().clear();
            match &list {
                _ if !env.online => p.list.append(&label(
                    "Pictures come from a board: connect to one to choose from its pictures.",
                    &["dim-label"],
                )),
                None => p.list.append(&label(
                    "Asking the board for its pictures\u{2026}",
                    &["dim-label"],
                )),
                Some(l) if l.is_empty() => p.list.append(&label(
                    "This board has no pictures to choose from yet.",
                    &["dim-label"],
                )),
                Some(l) => {
                    for (name, here) in l {
                        let text = if *here {
                            name.clone()
                        } else {
                            format!("{name}  (arriving)")
                        };
                        p.list.append(&gtk_ui::line(&text, &[]));
                        p.names.borrow_mut().push(name.clone());
                    }
                }
            }
            p.shown = now;
            let at = chosen
                .as_ref()
                .and_then(|c| p.names.borrow().iter().position(|n| n == c));
            if let Some(row) = at.and_then(|i| p.list.row_at_index(i as i32)) {
                p.list.select_row(Some(&row));
            }
        }
        p.insert.set_sensitive(chosen.is_some());
    }
}

/// A change the toolbar makes to the document.
type Change = fn(&mut Editor);

/// The table menu's changes: words, action name, what it does.
const TABLE_CHANGES: [(&str, &str, Change); 5] = [
    ("Add row", "table-add-row", Editor::add_row),
    ("Add column", "table-add-column", Editor::add_column),
    ("Delete row", "table-delete-row", Editor::delete_row),
    ("Delete column", "table-delete-column", Editor::delete_column),
    ("Header row on or off", "table-header", Editor::toggle_header),
];

/// Sets a toggle button without it counting as a click.
fn set_on(b: &gtk::ToggleButton, on: bool) {
    if b.is_active() != on {
        b.set_active(on);
    }
}

/// Scrolls so `(top, bottom)` shows; `false` if the page is not tall
/// enough for that yet.
fn show_stretch(adj: &gtk::Adjustment, (top, bottom): (f64, f64)) -> bool {
    if bottom > adj.upper() + 9.0 {
        return false;
    }
    let (value, page) = (adj.value(), adj.page_size());
    if top < value {
        adj.set_value(top.max(0.0));
    } else if bottom > value + page {
        adj.set_value((bottom - page).min(adj.upper() - page));
    }
    true
}

/// The page, then what goes over it.
fn draw(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: i32, h: i32, s: &mut Shared) {
    let (r, g, b) = s.paper;
    cr.set_source_rgb(r, g, b);
    let _ = cr.paint();
    crate::reader::draw_visible(area, cr, w, h, &mut s.drawn);
    if s.preview {
        return;
    }
    let focused = area.has_focus();
    let o = &s.over;
    let rect = |a: &Area| cr.rectangle(f64::from(a.x), f64::from(a.y), f64::from(a.w), f64::from(a.h));
    if focused {
        cr.set_source_rgba(
            0x30 as f64 / 255.0,
            0x60 as f64 / 255.0,
            0xe0 as f64 / 255.0,
            0.31,
        );
    } else {
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.25);
    }
    for a in &o.selection {
        rect(a);
    }
    let _ = cr.fill();
    // Spelling: a red wave under each word, except the one being typed.
    cr.set_source_rgb(0xd0 as f64 / 255.0, 0x20 as f64 / 255.0, 0x20 as f64 / 255.0);
    cr.set_line_width(1.0);
    for (a, typing) in &o.waves {
        if *typing && focused {
            continue;
        }
        let y = f64::from(a.bottom()) - 2.5;
        let mut x = f64::from(a.left());
        let mut up = true;
        cr.move_to(x, y - 1.5);
        while x <= f64::from(a.right()) {
            cr.line_to(x, if up { y - 1.5 } else { y + 1.0 });
            x += 2.5;
            up = !up;
        }
        let _ = cr.stroke();
    }
    if !focused {
        return;
    }
    if let Some(f) = &o.frame {
        cr.set_source_rgb(0x30 as f64 / 255.0, 0x60 as f64 / 255.0, 0xe0 as f64 / 255.0);
        cr.set_line_width(1.5);
        cr.rectangle(
            f64::from(f.x) - 2.0,
            f64::from(f.y) - 2.0,
            f64::from(f.w) + 4.0,
            f64::from(f.h) + 4.0,
        );
        let _ = cr.stroke();
    }
    if let Some((x, y, h)) = o.caret {
        let (r, g, b) = o.ink;
        cr.set_source_rgb(r, g, b);
        cr.set_line_width(1.5);
        cr.move_to(f64::from(x), f64::from(y));
        cr.line_to(f64::from(x), f64::from(y + h));
        let _ = cr.stroke();
    }
}

/// The right click's menu: fixes for a misspelled word, then the usual.
fn context_menu(word: Option<&str>, suggestions: &[String]) -> gio::Menu {
    let menu = gio::Menu::new();
    if let Some(word) = word {
        let fixes = gio::Menu::new();
        if suggestions.is_empty() {
            fixes.append(Some("No suggestions"), Some("ed.none"));
        }
        for s in suggestions {
            item(&fixes, s, "ed.fix", s);
        }
        menu.append_section(None, &fixes);
        let own = gio::Menu::new();
        item(
            &own,
            &format!("Add \u{201c}{word}\u{201d} to my dictionary"),
            "ed.spell-add",
            word,
        );
        item(&own, "Ignore in this message", "ed.spell-ignore", word);
        menu.append_section(None, &own);
    }
    let usual = gio::Menu::new();
    usual.append(Some("Cut"), Some("ed.cut"));
    usual.append(Some("Copy"), Some("ed.copy"));
    usual.append(Some("Paste"), Some("ed.paste"));
    usual.append(Some("Select all"), Some("ed.select-all"));
    menu.append_section(None, &usual);
    menu
}

/// The Link dialog: an address for the selected words.
fn link_dialog(parent: Option<&gtk::Window>, now: &str, here: Here<RichEditor>) {
    let body = column(8);
    pad(&body, 18);
    body.set_width_request(420);
    body.append(&label(
        "Address (https://\u{2026}, http://\u{2026} or mailto:\u{2026}):",
        &[],
    ));
    let entry = gtk::Entry::builder().text(now).hexpand(true).build();
    body.append(&entry);
    let problem = label("That is not an address a reader can open.", &["error"]);
    problem.set_opacity(0.0);
    body.append(&problem);
    let holder: Rc<RefCell<Option<gtk::Window>>> = Rc::default();
    let close = {
        let (holder, here) = (holder.clone(), here.clone());
        move || {
            if let Some(w) = holder.borrow_mut().take() {
                w.destroy();
            }
            here.run(|e| e.refocus = true);
        }
    };
    let set = {
        let (here, close) = (here.clone(), close.clone());
        move |url: Option<String>| {
            here.run(|e| e.edit(|ed| ed.set_link(url)));
            close();
        }
    };
    let ok = {
        let (entry, set) = (entry.clone(), set.clone());
        gtk_ui::worded("object-select-symbolic", "OK", "", move || {
            let url = entry.text().trim().to_string();
            if good_link(&url) {
                set(Some(url));
            }
        })
    };
    ok.add_css_class("suggested-action");
    let check = {
        let (ok, problem) = (ok.clone(), problem.clone());
        move |text: &str| {
            let good = good_link(text.trim());
            ok.set_sensitive(good);
            problem.set_opacity(if good || text.trim().is_empty() { 0.0 } else { 1.0 });
        }
    };
    check(now);
    entry.connect_changed(move |e| check(&e.text()));
    {
        let ok = ok.clone();
        entry.connect_activate(move |_| {
            if ok.is_sensitive() {
                ok.emit_clicked();
            }
        });
    }
    let remove = {
        let set = set.clone();
        gtk_ui::worded("edit-clear-symbolic", "Remove link", "", move || set(None))
    };
    let cancel = gtk_ui::worded("window-close-symbolic", "Cancel", "", close.clone());
    body.append(&buttons(vec![remove, cancel, ok]));
    let w = modal(parent, "Link", &body, close);
    entry.grab_focus();
    *holder.borrow_mut() = Some(w);
}

/// The New table dialog.
fn table_dialog(parent: Option<&gtk::Window>, here: Here<RichEditor>) {
    let body = column(8);
    pad(&body, 18);
    let grid = gtk::Grid::builder().row_spacing(6).column_spacing(12).build();
    let rows = gtk::SpinButton::with_range(1.0, 50.0, 1.0);
    rows.set_value(3.0);
    let cols = gtk::SpinButton::with_range(1.0, thea_rtext::MAX_TABLE_COLUMNS as f64, 1.0);
    cols.set_value(3.0);
    grid.attach(&label("Rows", &[]), 0, 0, 1, 1);
    grid.attach(&rows, 1, 0, 1, 1);
    grid.attach(&label("Columns", &[]), 0, 1, 1, 1);
    grid.attach(&cols, 1, 1, 1, 1);
    body.append(&grid);
    let header = gtk::CheckButton::with_label("First row is a header");
    header.set_active(true);
    body.append(&header);
    let holder: Rc<RefCell<Option<gtk::Window>>> = Rc::default();
    let close = {
        let (holder, here) = (holder.clone(), here.clone());
        move || {
            if let Some(w) = holder.borrow_mut().take() {
                w.destroy();
            }
            here.run(|e| e.refocus = true);
        }
    };
    let insert = {
        let close = close.clone();
        gtk_ui::worded("thea-table-symbolic", "Insert", "", move || {
            let (r, c, h) = (
                rows.value_as_int().max(1) as usize,
                cols.value_as_int().max(1) as usize,
                header.is_active(),
            );
            here.run(|e| e.edit(|ed| ed.insert_table(r, c, h)));
            close();
        })
    };
    insert.add_css_class("suggested-action");
    let cancel = gtk_ui::worded("window-close-symbolic", "Cancel", "", close.clone());
    body.append(&buttons(vec![cancel, insert.clone()]));
    let w = modal(parent, "New table", &body, close);
    insert.grab_focus();
    *holder.borrow_mut() = Some(w);
}

/// The picture picker's window; what is chosen goes to the editor.
fn picker_window(parent: Option<&gtk::Window>, here: Here<RichEditor>) -> Picker {
    let body = column(8);
    pad(&body, 18);
    body.set_width_request(380);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(200)
        .max_content_height(260)
        .child(&list)
        .build();
    scroll.add_css_class("frame");
    body.append(&scroll);
    let names: Rc<RefCell<Vec<String>>> = Rc::default();
    {
        let (here, names) = (here.clone(), names.clone());
        list.connect_row_selected(move |_, r| {
            let name = r.and_then(|r| names.borrow().get(r.index().max(0) as usize).cloned());
            if let Some(name) = name {
                here.run(|e| {
                    if let Some(p) = &mut e.picker {
                        p.0 = Some(name);
                    }
                });
            }
        });
    }
    body.append(&label("Words for readers who cannot see it:", &[]));
    let alt = gtk::Entry::new();
    {
        let here = here.clone();
        alt.connect_changed(move |a| {
            let text = a.text().to_string();
            here.run(|e| {
                if let Some(p) = &mut e.picker {
                    p.1 = text;
                }
            });
        });
    }
    body.append(&alt);
    let cancel_now = {
        let here = here.clone();
        move || {
            here.run(|e| {
                e.picker = None;
                e.refocus = true;
            })
        }
    };
    let insert = {
        let here = here.clone();
        gtk_ui::worded("insert-image-symbolic", "Insert", "", move || {
            here.run(RichEditor::insert_picture)
        })
    };
    insert.add_css_class("suggested-action");
    insert.set_sensitive(false);
    let cancel = gtk_ui::worded("window-close-symbolic", "Cancel", "", cancel_now.clone());
    body.append(&buttons(vec![cancel, insert.clone()]));
    let window = modal(parent, "Picture", &body, cancel_now);
    Picker {
        window,
        list,
        names,
        shown: None,
        insert,
    }
}

// ----- "Try the editor" --------------------------------------------------------

/// The "Try the editor" window: write a message without sending it.
pub struct TryWindow {
    pub ed: RichEditor,
    frame: Option<(gtk::Window, EditorView)>,
}

impl std::fmt::Debug for TryWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TryWindow").finish_non_exhaustive()
    }
}

impl Drop for TryWindow {
    fn drop(&mut self) {
        if let Some((w, _)) = self.frame.take() {
            w.destroy();
        }
    }
}

impl TryWindow {
    pub fn new() -> TryWindow {
        TryWindow {
            ed: RichEditor::new(&Doc::default()),
            frame: None,
        }
    }

    pub fn raise(&self) {
        if let Some((w, _)) = &self.frame {
            w.present();
        }
    }

    /// Shows the window (made the first time), up to date.
    pub fn show(&mut self, env: &mut Env) {
        let (_, view) = self.frame.get_or_insert_with(|| {
            let view = EditorView::new(Here::new(|a: &mut crate::App| {
                a.try_editor.as_mut().map(|t| &mut t.ed)
            }));
            pad(&view.widget, 8);
            let w = gtk::Window::builder()
                .title("Editor (nothing is sent) \u{b7} thea-term")
                .default_width(820)
                .default_height(640)
                .child(&view.widget)
                .build();
            w.connect_close_request(|_| {
                gtk_ui::act(|a| {
                    a.try_editor = None;
                    a.spell.checker.forget_ignored();
                });
                glib::Propagation::Stop
            });
            w.present();
            (w, view)
        });
        view.refresh(&mut self.ed, env);
    }
}

/// A named color for the toolbar's menus.
fn swatch(name: &str) -> (u8, u8, u8) {
    let c = thea_screen::color::parse_color(name).unwrap_or(thea_screen::Rgba(0, 0, 0, 255));
    (c.0, c.1, c.2)
}

/// An address a reader may open (content.md §1.3).
fn good_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len())
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && url.len() <= 2048
}

/// Pasted text with Markdown's marks in it is read as Markdown.
fn looks_like_markdown(text: &str) -> bool {
    let line_mark = text.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with("# ")
            || t.starts_with("## ")
            || t.starts_with("### ")
            || t.starts_with("- ")
            || t.starts_with("* ")
            || t.starts_with("> ")
            || t.starts_with("```")
            || t.split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    });
    let inline = text.contains("**") || text.contains("](http") || text.contains("](mailto:");
    line_mark || inline
}

/// Plain text as paragraphs, a line each.
fn plain_doc(text: &str) -> Doc {
    Doc::new(
        text.split('\n')
            .map(|l| Block::Para {
                align: Align::Left,
                runs: if l.is_empty() {
                    Vec::new()
                } else {
                    vec![Run::plain(l)]
                },
            })
            .collect(),
    )
}

/// Words as a reader counts them: every piece between spaces with a
/// letter or digit in it, "a" and "I" too (T16).
fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_counts() {
        assert_eq!(word_count("Half a thought"), 3);
        assert_eq!(word_count("I see 3 owls \u{2014} fine."), 5);
        assert_eq!(word_count("  "), 0);
    }

    #[test]
    fn pasted_markdown_is_noticed() {
        assert!(looks_like_markdown("# Title\n\ntext"));
        assert!(looks_like_markdown("Some **bold** words"));
        assert!(looks_like_markdown("1. one\n2. two"));
        assert!(looks_like_markdown("see [this](https://example.org)"));
        assert!(!looks_like_markdown("Just a line.\nAnd another, 2. Not a list."));
        assert!(!looks_like_markdown("a * b = c"));
    }

    #[test]
    fn only_openable_links() {
        assert!(good_link("https://example.org/a?b=c"));
        assert!(good_link("mailto:sam@example.org"));
        assert!(!good_link("javascript:alert(1)"));
        assert!(!good_link("https://"));
        assert!(!good_link("https://exa mple.org"));
        assert!(!good_link("file:///etc/passwd"));
    }

    #[test]
    fn plain_text_is_a_paragraph_a_line() {
        let d = plain_doc("one\n\ntwo");
        assert_eq!(d.blocks.len(), 3);
        assert_eq!(thea_rtext::plain(&d), "one\n\ntwo");
    }
}
