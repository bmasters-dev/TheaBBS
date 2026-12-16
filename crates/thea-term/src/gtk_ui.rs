//! The GTK plumbing every window shares (plan-m6.md §6.0, D-65).
//!
//! The app lives in one `Rc<RefCell<App>>` on the GTK thread. A widget's
//! callback changes the app through [`act`] (or a window's [`Here`]),
//! which then asks for one update pass ([`App::update`]) on the next idle
//! moment: read the network, drain the outboxes, bring the widgets up to
//! date. A callback fired while the update pass itself changes a widget
//! finds the app busy and does nothing: that change came from the app.

use crate::App;
use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub use thea_canvas::gtk_view::surface_of;

thread_local! {
    static APP: RefCell<Weak<RefCell<App>>> = const { RefCell::new(Weak::new()) };
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

/// Makes `app` the one [`act`] reaches.
pub fn install(app: &Rc<RefCell<App>>) {
    APP.with(|a| *a.borrow_mut() = Rc::downgrade(app));
}

fn app() -> Option<Rc<RefCell<App>>> {
    APP.with(|a| a.borrow().upgrade())
}

/// Changes the app from a widget's callback, then updates the windows.
pub fn act(f: impl FnOnce(&mut App)) {
    let Some(app) = app() else { return };
    let Ok(mut a) = app.try_borrow_mut() else {
        return;
    };
    f(&mut a);
    drop(a);
    later();
}

/// Changes the app soon (on the next idle moment), from inside another
/// change: [`act`] would find the app busy.
pub fn act_later(f: impl FnOnce(&mut App) + 'static) {
    glib::idle_add_local_once(move || act(f));
}

/// Asks for an update pass on the next idle moment (once, however often
/// it is asked).
pub fn later() {
    if PENDING.with(|p| p.replace(true)) {
        return;
    }
    glib::idle_add_local_once(|| {
        PENDING.with(|p| p.set(false));
        let Some(app) = app() else { return };
        match app.try_borrow_mut() {
            Ok(mut a) => a.update(),
            Err(_) => later(),
        };
    });
}

/// Where a window's state is in the app: callbacks change it through
/// [`Here::run`], without knowing where that is.
pub struct Here<T: 'static> {
    find: Find<T>,
}

type Find<T> = Rc<dyn Fn(&mut App) -> Option<&mut T>>;

impl<T> std::fmt::Debug for Here<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Here")
    }
}

impl<T> Clone for Here<T> {
    fn clone(&self) -> Self {
        Here {
            find: self.find.clone(),
        }
    }
}

impl<T: 'static> Here<T> {
    pub fn new(find: impl for<'a> Fn(&'a mut App) -> Option<&'a mut T> + 'static) -> Here<T> {
        Here { find: Rc::new(find) }
    }

    /// One part of this: the part `pick` finds (a window's editor…).
    pub fn part<U: 'static>(&self, pick: fn(&mut T) -> Option<&mut U>) -> Here<U> {
        let find = self.find.clone();
        Here::new(move |app: &mut App| find(app).and_then(pick))
    }

    /// Changes the window's state (if it is still open), then updates.
    pub fn run(&self, f: impl FnOnce(&mut T)) {
        let find = self.find.clone();
        act(move |app| {
            if let Some(t) = find(app) {
                f(t);
            }
        });
    }
}

// ----- small widget helpers ----------------------------------------------

/// A left-aligned label that wraps, with style classes (`heading`,
/// `dim-label`, `error`, `monospace`…).
pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        // Wraps at the width it is given; asks for no more than this.
        .max_width_chars(64)
        .build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// A label on one line, cut short with "…" when there is no room.
pub fn line(text: &str, classes: &[&str]) -> gtk::Label {
    let l = label(text, classes);
    l.set_wrap(false);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l
}

pub fn button(text: &str, tip: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    if !tip.is_empty() {
        b.set_tooltip_text(Some(tip));
    }
    b.connect_clicked(move |_| on());
    b
}

/// A square icon-only button (D-106): `name`, what the guides call it, and
/// `tip` are in its tooltip and its accessible name.
pub fn tool(icon: &str, name: &str, tip: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = thea_icons::tool(icon, name, tip);
    b.connect_clicked(move |_| on());
    b
}

/// A button with `icon` to the left of `word`, for question boxes (D-106).
pub fn worded(icon: &str, word: &str, tip: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = thea_icons::worded(icon, word);
    if !tip.is_empty() {
        b.set_tooltip_text(Some(tip));
    }
    b.connect_clicked(move |_| on());
    b
}

pub fn row(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

/// Margins all round.
pub fn pad<W: IsA<gtk::Widget>>(w: &W, m: i32) {
    w.set_margin_start(m);
    w.set_margin_end(m);
    w.set_margin_top(m);
    w.set_margin_bottom(m);
}

/// Takes every child out of a box.
pub fn empty(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

/// Bold or plain, without the bigger type of the `heading` style.
pub fn set_bold(l: &gtk::Label, on: bool) {
    let bold = l.attributes().is_some_and(|a| {
        a.attributes()
            .iter()
            .any(|x| x.type_() == pango::AttrType::Weight)
    });
    if bold != on {
        if on {
            let a = pango::AttrList::new();
            a.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
            l.set_attributes(Some(&a));
        } else {
            l.set_attributes(None);
        }
    }
}

/// Sets a label's text only when it differs.
pub fn set_label(l: &gtk::Label, text: &str) {
    if l.text() != text {
        l.set_text(text);
    }
}

/// Sets an entry's text only when it differs, so the caret stays put.
pub fn set_text(e: &impl IsA<gtk::Editable>, text: &str) {
    if e.text() != text {
        e.set_text(text);
    }
}

/// A text view's whole text.
pub fn text_of(v: &gtk::TextView) -> String {
    let b = v.buffer();
    b.text(&b.start_iter(), &b.end_iter(), false).to_string()
}

/// Takes no clicks for a moment: after an action that changes a list
/// under the pointer, the second click of a double one does not land on
/// whatever moved there (the guide test's C3). Nothing is grayed.
pub fn pause_clicks(w: &impl IsA<gtk::Widget>) {
    let w = w.as_ref().clone();
    w.set_can_target(false);
    let weak = w.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
        if let Some(w) = weak.upgrade() {
            w.set_can_target(true);
        }
    });
}

/// A modal window over `parent`, closed with Escape (which runs `cancel`).
/// The member adds the body; the window is shown at once.
pub fn modal(
    parent: Option<&gtk::Window>,
    title: &str,
    body: &impl IsA<gtk::Widget>,
    cancel: impl Fn() + 'static,
) -> gtk::Window {
    let w = gtk::Window::builder()
        .title(title)
        .modal(true)
        .resizable(false)
        .destroy_with_parent(true)
        .child(body)
        .build();
    if let Some(p) = parent {
        w.set_transient_for(Some(p));
    }
    let cancel = Rc::new(cancel);
    {
        let cancel = cancel.clone();
        // Closing it any way at all is the same as cancelling: the app
        // takes the window away when it is no longer wanted.
        w.connect_close_request(move |_| {
            cancel();
            glib::Propagation::Stop
        });
    }
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            cancel();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    w.add_controller(keys);
    w.present();
    w
}

/// A button for something that can't be undone: it asks `question` first,
/// in a small window over its own, and does `on` only after `yes` (the
/// guide test's A7). Cancel is the default. The terminal's own windows
/// use [`risky_tool`] now (D-106); this worded one stays for the rest.
#[allow(dead_code)]
pub fn risky_button(
    text: &str,
    tip: &str,
    question: String,
    yes: &str,
    on: impl Fn() + 'static,
) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class("destructive-action");
    if !tip.is_empty() {
        b.set_tooltip_text(Some(tip));
    }
    ask_first(&b, question, DELETE_ICON, yes, on);
    b
}

/// [`risky_button`] as a square icon-only button (D-106): `name` and `tip`
/// are in its tooltip. Its question box keeps its words, `yes` shown with
/// the same icon.
pub fn risky_tool(
    icon: &str,
    name: &str,
    tip: &str,
    question: String,
    yes: &str,
    on: impl Fn() + 'static,
) -> gtk::Button {
    let b = thea_icons::tool(icon, name, tip);
    b.add_css_class("destructive-action");
    ask_first(&b, question, icon, yes, on);
    b
}

/// The icon of a question box's Cancel (and No).
pub const CANCEL_ICON: &str = "window-close-symbolic";
/// The icon of a question box's OK, Yes and the like.
pub const OK_ICON: &str = "object-select-symbolic";
/// The icon of deleting, removing, throwing away.
pub const DELETE_ICON: &str = "user-trash-symbolic";

/// When `b` is clicked, asks `question` in a small window over its own,
/// with worded Cancel and `yes` buttons, and does `on` only after `yes`.
fn ask_first(b: &gtk::Button, question: String, yes_icon: &str, yes: &str, on: impl Fn() + 'static) {
    let on = Rc::new(on);
    let yes = yes.to_string();
    let yes_icon = yes_icon.to_string();
    b.connect_clicked(move |b| {
        let parent = b.root().and_downcast::<gtk::Window>();
        let body = column(10);
        pad(&body, 16);
        body.append(&label(&question, &[]));
        let shut: Rc<std::cell::RefCell<Option<gtk::Window>>> = Default::default();
        let close = {
            let shut = shut.clone();
            move || {
                if let Some(w) = shut.borrow_mut().take() {
                    w.destroy();
                }
            }
        };
        let cancel = worded(CANCEL_ICON, "Cancel", "", close.clone());
        let go = {
            let (on, close) = (on.clone(), close.clone());
            worded(&yes_icon, &yes, "", move || {
                close();
                on();
            })
        };
        go.add_css_class("destructive-action");
        body.append(&buttons(vec![cancel.clone(), go]));
        let w = modal(parent.as_ref(), "Are you sure?", &body, close);
        cancel.grab_focus();
        *shut.borrow_mut() = Some(w);
    });
}

/// Buttons in a row at the end of a dialog.
pub fn buttons(list: Vec<gtk::Button>) -> gtk::Box {
    let r = row(8);
    r.set_halign(gtk::Align::End);
    r.set_margin_top(8);
    for b in list {
        r.append(&b);
    }
    r
}
