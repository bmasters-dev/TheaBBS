//! Icon buttons for the terminal and the admin windows (D-106).
//!
//! Buttons are square and show only an icon; the button's name, and what it
//! does, are in its tooltip and in its accessible name, so screen readers
//! still say it. The buttons of a question box keep their words, with an
//! icon to the left of the word ([`worded`]).
//!
//! Every icon is symbolic: the toolkit draws it in the text color of the
//! theme in use, so light and dark both work. Where the desktop's icon theme
//! has a fitting icon from the freedesktop naming spec (`document-save`,
//! `mail-send`, `edit-delete`…) it is used, so TheaBBS looks at home on the
//! desktop. The rest are drawn for TheaBBS, named `thea-…-symbolic`, and are
//! built into the programs from this crate's `icons/` folder.
//!
//! Call [`install`] once, after GTK has started.

use gtk::prelude::*;
use gtk4 as gtk;

/// Where the built-in icons are, as an icon-theme resource path.
const RESOURCE_PATH: &str = "/org/theabbs/icons";

/// Makes the built-in icons findable by name. Safe to call more than once.
pub fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        gtk::gio::resources_register_include!("icons.gresource")
            .expect("the built-in icons are packed into the program");
    });
    if let Some(display) = gtk::gdk::Display::default() {
        let theme = gtk::IconTheme::for_display(&display);
        if !theme.resource_path().iter().any(|p| p == RESOURCE_PATH) {
            theme.add_resource_path(RESOURCE_PATH);
        }
    }
}

/// The tooltip: the name in bold, then what it does, if that says more.
fn tip_markup(name: &str, tip: &str) -> String {
    let name = gtk::glib::markup_escape_text(name);
    if tip.is_empty() {
        format!("<b>{name}</b>")
    } else {
        format!("<b>{name}</b>\n{}", gtk::glib::markup_escape_text(tip))
    }
}

/// Gives `widget` its name and tip: the tooltip, and the accessible name
/// and description screen readers say.
pub fn name_it<W: IsA<gtk::Widget> + IsA<gtk::Accessible>>(widget: &W, name: &str, tip: &str) {
    widget.set_tooltip_markup(Some(&tip_markup(name, tip)));
    let mut props = vec![gtk::accessible::Property::Label(name)];
    if !tip.is_empty() {
        props.push(gtk::accessible::Property::Description(tip));
    }
    widget.update_property(&props);
}

/// A square button showing only `icon`; `name` (what the guides call it)
/// and `tip` are in its tooltip.
pub fn tool(icon: &str, name: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    name_it(&b, name, tip);
    b
}

/// A square toggle button showing only `icon`.
pub fn toggle(icon: &str, name: &str, tip: &str) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::new();
    b.set_icon_name(icon);
    name_it(&b, name, tip);
    b
}

/// A square button that opens `menu`, showing only `icon`.
pub fn menu(icon: &str, name: &str, tip: &str, menu: &gtk::gio::MenuModel) -> gtk::MenuButton {
    let b = gtk::MenuButton::new();
    b.set_icon_name(icon);
    b.set_menu_model(Some(menu));
    name_it(&b, name, tip);
    b
}

/// Turns an existing button (made elsewhere, or in a builder file) into a
/// square icon-only one.
pub fn make_tool(b: &gtk::Button, icon: &str, name: &str, tip: &str) {
    b.set_icon_name(icon);
    name_it(b, name, tip);
}

/// A button showing `icon` to the left of `word`, for question boxes and
/// the few places where words must stay. `word` may hold a mnemonic
/// (`_Remove`).
pub fn worded(icon: &str, word: &str) -> gtk::Button {
    let b = gtk::Button::new();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_halign(gtk::Align::Center);
    let image = gtk::Image::from_icon_name(icon);
    image.set_accessible_role(gtk::AccessibleRole::Presentation);
    let label = gtk::Label::with_mnemonic(word);
    label.set_mnemonic_widget(Some(&b));
    row.append(&image);
    row.append(&label);
    b.set_child(Some(&row));
    b
}

/// A bar of buttons that takes as few rows as fit: one row when there is
/// room, wrapping only when the window is too narrow.
pub fn bar() -> gtk::FlowBox {
    let f = gtk::FlowBox::new();
    f.set_selection_mode(gtk::SelectionMode::None);
    f.set_homogeneous(false);
    f.set_column_spacing(4);
    f.set_row_spacing(4);
    f.set_max_children_per_line(64);
    f.set_valign(gtk::Align::Start);
    f
}

/// Adds `w` to a [`bar`], without the flow box's own focus stop around it.
pub fn put<W: IsA<gtk::Widget>>(bar: &gtk::FlowBox, w: &W) {
    bar.append(w);
    if let Some(child) = w.parent().and_downcast::<gtk::FlowBoxChild>() {
        child.set_focusable(false);
    }
}

/// The icons built into the programs, by file name.
pub fn built_in() -> Vec<&'static str> {
    include_str!(concat!(env!("OUT_DIR"), "/icons.gresource.xml"))
        .lines()
        .filter_map(|l| {
            l.split_once('>')
                .and_then(|(_, r)| r.split_once('<'))
                .map(|(n, _)| n)
        })
        .filter(|n| n.ends_with(".svg"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltips_put_the_name_first_and_escape_it() {
        assert_eq!(tip_markup("Save", ""), "<b>Save</b>");
        assert_eq!(tip_markup("Q&A", "Ask <it>"), "<b>Q&amp;A</b>\nAsk &lt;it&gt;");
    }

    #[test]
    fn built_in_icons_are_symbolic() {
        let names = built_in();
        assert!(!names.is_empty());
        for n in names {
            assert!(n.starts_with("thea-") && n.ends_with("-symbolic.svg"), "{n}");
            let svg = std::fs::read_to_string(format!("{}/icons/{n}", env!("CARGO_MANIFEST_DIR")))
                .expect("read the icon");
            assert!(svg.contains("viewBox=\"0 0 16 16\""), "{n}: draw on a 16×16 grid");
            assert!(!svg.contains("<text"), "{n}: no text in an icon");
        }
    }
}
