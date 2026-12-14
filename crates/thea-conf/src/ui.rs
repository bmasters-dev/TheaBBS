//! Small pieces every page is made of, so the pages look alike.

use gtk::prelude::*;
use gtk4 as gtk;

/// A page not built yet, or no board open: a title and what it is for.
pub fn placeholder(title: &str, text: &str) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
    b.set_valign(gtk::Align::Center);
    b.set_halign(gtk::Align::Center);
    b.set_margin_start(48);
    b.set_margin_end(48);
    let t = gtk::Label::new(Some(title));
    t.add_css_class("title-2");
    let x = gtk::Label::new(Some(text));
    x.set_wrap(true);
    x.set_max_width_chars(60);
    x.set_justify(gtk::Justification::Center);
    x.add_css_class("dim-label");
    b.append(&t);
    b.append(&x);
    b.upcast()
}

/// A scrolling page with a title; add its parts to the returned box.
pub fn page(title: &str, intro: &str) -> (gtk::ScrolledWindow, gtk::Box) {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.set_margin_start(28);
    content.set_margin_end(28);
    content.set_margin_top(20);
    content.set_margin_bottom(28);
    let t = gtk::Label::new(Some(title));
    t.add_css_class("title-1");
    t.set_xalign(0.0);
    content.append(&t);
    if !intro.is_empty() {
        let i = gtk::Label::new(Some(intro));
        i.set_xalign(0.0);
        i.set_wrap(true);
        i.add_css_class("dim-label");
        content.append(&i);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    (scroll, content)
}

/// A framed group of rows with a heading; add rows to the returned box.
pub fn section(parent: &gtk::Box, heading: &str) -> gtk::Box {
    let h = gtk::Label::new(Some(heading));
    h.add_css_class("heading");
    h.set_xalign(0.0);
    parent.append(&h);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&rows));
    parent.append(&frame);
    rows
}

/// One row of a section: a name, help under it, and the control on the
/// right.
pub fn row(rows: &gtk::Box, name: &str, help: &str, control: &impl IsA<gtk::Widget>) {
    if rows.first_child().is_some() {
        rows.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    line.set_margin_start(14);
    line.set_margin_end(14);
    line.set_margin_top(10);
    line.set_margin_bottom(10);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    let n = gtk::Label::new(Some(name));
    n.set_xalign(0.0);
    words.append(&n);
    if !help.is_empty() {
        let h = gtk::Label::new(Some(help));
        h.set_xalign(0.0);
        h.set_wrap(true);
        h.set_max_width_chars(70);
        h.add_css_class("dim-label");
        h.add_css_class("caption");
        words.append(&h);
    }
    line.append(&words);
    control.set_valign(gtk::Align::Center);
    line.append(control);
    rows.append(&line);
}

/// A text box that says what it wants and commits on Enter or on leaving it.
pub fn entry(text: &str, placeholder: &str, width: i32) -> gtk::Entry {
    let e = gtk::Entry::new();
    e.set_text(text);
    e.set_placeholder_text(Some(placeholder));
    e.set_width_chars(width);
    e
}

/// Runs `commit` when the text is entered or the box loses focus, once
/// per change. Text `commit` itself puts in the box counts as committed.
pub fn on_commit(e: &gtk::Entry, commit: impl Fn(&gtk::Entry) + 'static) {
    let commit = std::rc::Rc::new(commit);
    let last = std::rc::Rc::new(std::cell::RefCell::new(e.text().to_string()));
    let fire = {
        let last = last.clone();
        move |e: &gtk::Entry, commit: &dyn Fn(&gtk::Entry)| {
            let now = e.text().to_string();
            if *last.borrow() != now {
                *last.borrow_mut() = now;
                commit(e);
                *last.borrow_mut() = e.text().to_string();
            }
        }
    };
    {
        let (fire, commit) = (fire.clone(), commit.clone());
        e.connect_activate(move |e| fire(e, &*commit));
    }
    let focus = gtk::EventControllerFocus::new();
    {
        let e2 = e.clone();
        focus.connect_leave(move |_| fire(&e2, &*commit));
    }
    e.add_controller(focus);
}
