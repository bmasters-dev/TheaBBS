//! A small builder for what an add-on draws: a screen in the board's format
//! (`docs/screen-format.md`), without writing its text by hand.
//!
//! ```
//! use theabbs_addon::screen::{Look, Screen};
//!
//! let mut s = Screen::new("Trivia", 800, 520);
//! s.background("#102040");
//! s.text((20, 20, 760, 60), "Which planet is largest?", 32, "white");
//! s.card((20, 100, 100, 140), "QH");
//! s.button((20, 400, 200, 56), "&Next", "next");
//! s.text_with((20, 300, 760, 40), "Bold and centered", &Look::new(28, "gold").bold().center());
//! let ron = s.to_string(); // what ui::show sends
//! assert!(ron.starts_with("Screen(format: 1, title: \"Trivia\""));
//! ```
//!
//! Anything the builder lacks can be written as it is in the format with
//! [`Items::raw`]. The board checks every screen when it is shown; see
//! `docs/addons.md` §4 for what an add-on's window may hold.

use std::fmt;

/// A rectangle: x, y, width, height, in canvas units from the top left.
pub type Rect = (i32, i32, u32, u32);

/// A string as the screen format writes one, quoted.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn rect((x, y, w, h): Rect) -> String {
    format!("({x}, {y}, {w}, {h})")
}

/// Where text sits in its rectangle, across.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// How text looks: a face, a size (its height in canvas units), a color,
/// and a few touches.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub face: String,
    pub size: u32,
    pub color: String,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
    pub shadow: bool,
    pub wrap: bool,
}

impl Look {
    /// Plain sans text, left, wrapped inside its rectangle.
    pub fn new(size: u32, color: &str) -> Look {
        Look {
            face: "sans".into(),
            size,
            color: color.into(),
            bold: false,
            italic: false,
            align: Align::Left,
            shadow: false,
            wrap: true,
        }
    }

    /// Another face: `serif`, `sans`, `mono`, `symbol`, `dingbats`,
    /// `script` or `logotype`, or a font the admin installed.
    pub fn face(mut self, face: &str) -> Look {
        self.face = face.into();
        self
    }

    pub fn bold(mut self) -> Look {
        self.bold = true;
        self
    }

    pub fn italic(mut self) -> Look {
        self.italic = true;
        self
    }

    pub fn center(mut self) -> Look {
        self.align = Align::Center;
        self
    }

    pub fn right(mut self) -> Look {
        self.align = Align::Right;
        self
    }

    /// A black drop shadow, for text over pictures.
    pub fn shadow(mut self) -> Look {
        self.shadow = true;
        self
    }

    /// One line, cut off at the rectangle's edge rather than wrapped.
    pub fn one_line(mut self) -> Look {
        self.wrap = false;
        self
    }
}

/// A list of screen items, for a [`Screen`] or for `Generated` items on a
/// board's screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Items(Vec<String>);

impl Items {
    pub fn new() -> Items {
        Items::default()
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// An item written as the screen format has it:
    /// `raw("Ellipse(rect: (0, 0, 50, 50), fill: Solid(\"red\"))")`.
    pub fn raw(&mut self, item: impl Into<String>) -> &mut Items {
        self.0.push(item.into());
        self
    }

    /// Plain sans text, left, wrapped.
    pub fn text(&mut self, at: Rect, text: &str, size: u32, color: &str) -> &mut Items {
        self.text_with(at, text, &Look::new(size, color))
    }

    /// Text that looks as `look` says.
    pub fn text_with(&mut self, at: Rect, text: &str, look: &Look) -> &mut Items {
        let mut style = Vec::new();
        if look.bold {
            style.push("Bold");
        }
        if look.italic {
            style.push("Italic");
        }
        let mut item = format!(
            "Text(rect: {}, text: {}, font: Font(face: {}, size: (0, {}), style: [{}]), color: {}",
            rect(at),
            quote(text),
            quote(&look.face),
            look.size,
            style.join(", "),
            quote(&look.color),
        );
        match look.align {
            Align::Left => {}
            Align::Center => item.push_str(", align: Center"),
            Align::Right => item.push_str(", align: Right"),
        }
        if look.wrap {
            item.push_str(", wrap: true");
        }
        if look.shadow {
            item.push_str(", shadow: Some(Shadow(depth: 2, color: \"black\"))");
        }
        item.push(')');
        self.raw(item)
    }

    /// A filled rectangle.
    pub fn rect(&mut self, at: Rect, fill: &str) -> &mut Items {
        self.raw(format!("Rect(rect: {}, fill: Solid({}))", rect(at), quote(fill)))
    }

    /// A filled rectangle with rounded corners.
    pub fn round_rect(&mut self, at: Rect, radius: u32, fill: &str) -> &mut Items {
        self.raw(format!(
            "RoundRect(rect: {}, radius: ({radius}, {radius}), fill: Solid({}))",
            rect(at),
            quote(fill)
        ))
    }

    /// A rectangle's outline.
    pub fn frame(&mut self, at: Rect, color: &str, width: u32) -> &mut Items {
        self.raw(format!(
            "Rect(rect: {}, pen: Some(Pen(color: {}, width: {width})), fill: None)",
            rect(at),
            quote(color)
        ))
    }

    /// A line from one point to another.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), color: &str, width: u32) -> &mut Items {
        self.raw(format!(
            "Line(points: [({}, {}), ({}, {})], pen: Some(Pen(color: {}, width: {width})))",
            from.0,
            from.1,
            to.0,
            to.1,
            quote(color)
        ))
    }

    /// One of the add-on's pictures, `img/...`, stretched to the rectangle.
    pub fn image(&mut self, at: Rect, src: &str) -> &mut Items {
        self.raw(format!("Image(rect: {}, src: {})", rect(at), quote(src)))
    }

    /// One of the add-on's pictures, kept in shape inside the rectangle.
    pub fn image_contained(&mut self, at: Rect, src: &str) -> &mut Items {
        self.raw(format!(
            "Image(rect: {}, src: {}, fit: Contain)",
            rect(at),
            quote(src)
        ))
    }

    /// A playing card the terminal draws itself: rank and suit, "QH",
    /// "10S", "AD"; "JOKER1", "JOKER2"; a back, "BACK1".
    pub fn card(&mut self, at: Rect, card: &str) -> &mut Items {
        self.raw(format!("Card(rect: {}, card: {})", rect(at), quote(card)))
    }

    /// A raised button; a click hands `callback` back to the add-on. An `&`
    /// in the caption makes the next letter its key: "&Next".
    pub fn button(&mut self, at: Rect, caption: &str, callback: &str) -> &mut Items {
        self.raw(format!(
            "Button(rect: {}, style: Raised(caption: {}), actions: [Callback({})])",
            rect(at),
            quote(caption),
            quote(callback)
        ))
    }

    /// A flat button.
    pub fn flat_button(&mut self, at: Rect, caption: &str, callback: &str) -> &mut Items {
        self.raw(format!(
            "Button(rect: {}, style: Flat(caption: {}), actions: [Callback({})])",
            rect(at),
            quote(caption),
            quote(callback)
        ))
    }

    /// One of the add-on's pictures that is a button: a card to play.
    pub fn picture_button(&mut self, at: Rect, src: &str, callback: &str) -> &mut Items {
        self.raw(format!(
            "Button(rect: {}, style: ImageButton(normal: {}), actions: [Callback({})])",
            rect(at),
            quote(src),
            quote(callback)
        ))
    }

    /// An invisible button over what is drawn underneath: put one over a
    /// [`card`](Items::card) to make it clickable.
    pub fn hotspot(&mut self, at: Rect, callback: &str) -> &mut Items {
        self.raw(format!(
            "Button(rect: {}, style: Hotspot, actions: [Callback({})])",
            rect(at),
            quote(callback)
        ))
    }

    /// Hands every key a visitor presses (that no button has) to the
    /// add-on as `Input::Key`: for games played at the keyboard.
    pub fn any_key(&mut self) -> &mut Items {
        self.raw("Button(rect: (0, 0, 1, 1), style: Hotspot, key: Some(AnyKey), actions: [])")
    }
}

impl fmt::Display for Items {
    /// The list, as `Generated` items are written: `[..., ...]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}]", self.0.join(", "))
    }
}

/// A whole screen for an add-on's window: a title, a canvas, a
/// background and items. It holds [`Items`], so every item method works
/// on it too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    title: String,
    canvas: (u32, u32),
    background: String,
    items: Items,
}

impl Screen {
    /// A black screen of `width` by `height` canvas units (each 100 to
    /// 4000), scaled to the window.
    pub fn new(title: &str, width: u32, height: u32) -> Screen {
        Screen {
            title: title.into(),
            canvas: (width, height),
            background: "Solid(\"black\")".into(),
            items: Items::new(),
        }
    }

    /// A solid background color: "navy", "#102040".
    pub fn background(&mut self, color: &str) -> &mut Screen {
        self.background = format!("Solid({})", quote(color));
        self
    }

    /// One of the add-on's pictures as the background, covering the canvas.
    pub fn background_picture(&mut self, src: &str) -> &mut Screen {
        self.background = format!("Image(src: {}, fit: Cover)", quote(src));
        self
    }
}

impl std::ops::Deref for Screen {
    type Target = Items;
    fn deref(&self) -> &Items {
        &self.items
    }
}

impl std::ops::DerefMut for Screen {
    fn deref_mut(&mut self) -> &mut Items {
        &mut self.items
    }
}

impl fmt::Display for Screen {
    /// The screen as the board's format writes it, for `ui::show`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Screen(format: 1, title: {}, canvas: ({}, {}), background: {}, items: {})",
            quote(&self.title),
            self.canvas.0,
            self.canvas.1,
            self.background,
            self.items
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_format() {
        let mut s = Screen::new("Say \"hi\"", 640, 200);
        s.background("navy")
            .text((20, 20, 600, 40), "Line one\nline two", 28, "white")
            .button((20, 100, 200, 56), "&Again", "again");
        assert_eq!(
            s.to_string(),
            "Screen(format: 1, title: \"Say \\\"hi\\\"\", canvas: (640, 200), background: Solid(\"navy\"), items: [\
             Text(rect: (20, 20, 600, 40), text: \"Line one\\nline two\", font: Font(face: \"sans\", size: (0, 28), style: []), color: \"white\", wrap: true), \
             Button(rect: (20, 100, 200, 56), style: Raised(caption: \"&Again\"), actions: [Callback(\"again\")])])"
        );
        let mut items = Items::new();
        items.card((0, 0, 100, 140), "QH");
        assert_eq!(items.to_string(), "[Card(rect: (0, 0, 100, 140), card: \"QH\")]");
        assert_eq!(quote("a\u{1b}b"), "\"a b\"");
    }
}
