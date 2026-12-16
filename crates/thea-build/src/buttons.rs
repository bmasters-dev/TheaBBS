//! The builder's own pieces on top of `thea_icons` (D-106): menu buttons
//! that show a value beside their icon, and question boxes with worded
//! buttons.

use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::Cell;
use std::rc::Rc;

/// A menu button showing `icon` and a short value beside it (the zoom, who
/// the screen is drawn for): the value is something the admin needs to see
/// at a glance. The label is returned, to change the value.
pub fn value_menu(icon: &str, name: &str, tip: &str) -> (gtk::MenuButton, gtk::Label) {
    let b = gtk::MenuButton::new();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let image = gtk::Image::from_icon_name(icon);
    image.set_accessible_role(gtk::AccessibleRole::Presentation);
    let label = gtk::Label::new(None);
    row.append(&image);
    row.append(&label);
    b.set_child(Some(&row));
    thea_icons::name_it(&b, name, tip);
    (b, label)
}

/// Escape closes `w`, as Cancel does.
pub fn escape_closes(w: &gtk::Window) {
    let keys = gtk::EventControllerKey::new();
    let w2 = w.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            w2.close();
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    w.add_controller(keys);
}

/// One button of a [`question`]: its icon, its word, and its CSS class
/// (`suggested-action`, `destructive-action` or none).
pub struct Answer<'a> {
    pub icon: &'a str,
    pub word: &'a str,
    pub class: Option<&'a str>,
}

/// A small modal box over `parent` saying `text`, with worded buttons in a
/// row at the bottom right. `then` gets the button chosen; Escape or
/// closing the box is answer `cancel`. `default` is what Enter does.
pub fn question(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    text: &str,
    answers: &[Answer],
    default: usize,
    cancel: usize,
    then: impl Fn(usize) + 'static,
) {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_max_width_chars(60);
    label.set_xalign(0.0);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.append(&label);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::End);
    body.append(&row);
    let dialog = gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .child(&body)
        .build();
    let then = Rc::new(then);
    // Set once a button answers, so closing the box doesn't answer again.
    let answered = Rc::new(Cell::new(false));
    let mut buttons = Vec::new();
    for (i, a) in answers.iter().enumerate() {
        let b = thea_icons::worded(a.icon, a.word);
        if let Some(c) = a.class {
            b.add_css_class(c);
        }
        let (then, answered, d) = (then.clone(), answered.clone(), dialog.clone());
        b.connect_clicked(move |_| {
            answered.set(true);
            d.close();
            then(i);
        });
        row.append(&b);
        buttons.push(b);
    }
    dialog.set_default_widget(buttons.get(default));
    {
        let (then, answered) = (then.clone(), answered.clone());
        dialog.connect_close_request(move |_| {
            if !answered.replace(true) {
                then(cancel);
            }
            gtk::glib::Propagation::Proceed
        });
    }
    escape_closes(&dialog);
    dialog.present();
    if let Some(b) = buttons.get(default) {
        b.grab_focus();
    }
}
