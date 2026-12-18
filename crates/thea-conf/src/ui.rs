//! Small pieces every page is made of, so the pages look alike.

use crate::Shared;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use thea_conf::board::Board;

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
    x.set_selectable(true);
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

/// Runs a change on the open board and says how it went; whether it worked.
pub fn change(state: &Shared, f: impl FnOnce(&Board) -> Result<String, String>) -> bool {
    let s = state.borrow();
    let Some(b) = s.board.as_ref() else { return false };
    let r = f(b);
    let ok = r.is_ok();
    s.say(r);
    ok
}

/// Reads something from the open board (nothing when it fails).
pub fn read<T>(state: &Shared, f: impl FnOnce(&Board) -> Result<T, String>) -> Option<T> {
    state.borrow().board.as_ref().and_then(|b| f(b).ok())
}

/// A text box that saves on Enter or on leaving it, then shows what the
/// board holds now (`now`), whether the change worked or not.
pub fn saving_entry(
    state: &Shared,
    text: &str,
    placeholder: &str,
    width: i32,
    save: impl Fn(&Board, &str) -> Result<String, String> + 'static,
    now: impl Fn(&Board) -> Option<String> + 'static,
) -> gtk::Entry {
    saving_entry_then(state, text, placeholder, width, save, now, || {})
}

/// The same, running `then` after a change that worked (to refresh a
/// list, say).
pub fn saving_entry_then(
    state: &Shared,
    text: &str,
    placeholder: &str,
    width: i32,
    save: impl Fn(&Board, &str) -> Result<String, String> + 'static,
    now: impl Fn(&Board) -> Option<String> + 'static,
    then: impl Fn() + 'static,
) -> gtk::Entry {
    let e = entry(text, placeholder, width);
    let state = state.clone();
    on_commit(&e, move |e| {
        let typed = e.text().to_string();
        let ok = change(&state, |b| save(b, &typed));
        if let Some(t) = state.borrow().board.as_ref().and_then(&now) {
            e.set_text(&t);
        }
        if ok {
            then();
        }
    });
    e
}

/// Checks a condition as it is typed: red, with the reason as a tooltip,
/// until it is one. Empty is fine (it means the default).
pub fn check_as_typed(e: &gtk::Entry) {
    e.connect_changed(|e| {
        let text = e.text();
        match (
            text.trim().is_empty(),
            thea_conf::templates::check_condition(&text),
        ) {
            (false, Err(why)) => {
                e.add_css_class("error");
                e.set_tooltip_text(Some(&why));
            }
            _ => {
                e.remove_css_class("error");
                e.set_tooltip_text(None);
            }
        }
    });
}

/// Asks which of `buttons` (the first is Cancel); `then` hears the index
/// picked, 0 for Cancel, Escape or a closed box.
pub fn choose(
    state: &Shared,
    message: &str,
    detail: &str,
    buttons: &[&str],
    then: impl FnOnce(usize) + 'static,
) {
    let parent = state.borrow().window.clone();
    ask(&parent, message, detail, buttons, then);
}

/// How a question box's button looks (D-106): its icon, left of the word,
/// and whether it is the one that destroys something (drawn red).
fn look(word: &str) -> (&'static str, bool) {
    match word {
        "Cancel" => ("window-close-symbolic", false),
        "Remove" | "Delete" | "Remove and erase" => ("user-trash-symbolic", true),
        "Reject" | "Revoke" => ("action-unavailable-symbolic", true),
        "Restore" => ("document-revert-symbolic", true),
        "Turn it off" => ("system-shutdown-symbolic", true),
        "Remove picture" => ("thea-remove-picture-symbolic", true),
        "Clear words" => ("edit-clear-symbolic", true),
        "Save and clear" => ("document-save-symbolic", true),
        "Install anyway" => ("thea-install-symbolic", false),
        "Grant" => ("thea-grant-symbolic", false),
        _ => ("object-select-symbolic", false),
    }
}

/// The words with a mnemonic each (`_Cancel`, `_Remove`, `Remove _and
/// erase`): a word's first letter, or another start of a word, or any
/// letter, not taken by an earlier button.
fn mnemonics(words: &[&str]) -> Vec<String> {
    let mut used: Vec<char> = Vec::new();
    words
        .iter()
        .map(|w| {
            let chars: Vec<char> = w.chars().collect();
            let free = |i: &usize| {
                let c = chars[*i];
                c.is_alphanumeric() && !used.contains(&c.to_lowercase().next().unwrap_or(c))
            };
            let starts = (0..chars.len()).filter(|&i| i == 0 || chars[i - 1] == ' ');
            let pick = starts.clone().find(free).or_else(|| (0..chars.len()).find(free));
            if let Some(i) = pick {
                let c = chars[i];
                used.push(c.to_lowercase().next().unwrap_or(c));
            }
            let mut out = String::new();
            for (i, c) in chars.iter().enumerate() {
                if Some(i) == pick {
                    out.push('_');
                }
                if *c == '_' {
                    out.push('_');
                }
                out.push(*c);
            }
            out
        })
        .collect()
}

/// What a question box calls once, with the index of the button picked.
type Answer = Rc<RefCell<Option<Box<dyn FnOnce(usize)>>>>;

/// A small modal question box over `parent`, in place of an alert dialog
/// (whose buttons can only be words): each button has its icon left of
/// its word. The first button is Cancel, which is the default, and what
/// Escape and closing the box mean; `then` hears the index picked.
fn ask(
    parent: &gtk::ApplicationWindow,
    message: &str,
    detail: &str,
    buttons: &[&str],
    then: impl FnOnce(usize) + 'static,
) {
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .title(parent.title().unwrap_or_default())
        .accessible_role(gtk::AccessibleRole::AlertDialog)
        .build();
    let all = gtk::Box::new(gtk::Orientation::Vertical, 12);
    all.set_margin_start(24);
    all.set_margin_end(24);
    all.set_margin_top(24);
    all.set_margin_bottom(24);
    let heading = gtk::Label::new(Some(message));
    heading.add_css_class("title-3");
    heading.set_wrap(true);
    heading.set_max_width_chars(46);
    heading.set_justify(gtk::Justification::Center);
    all.append(&heading);
    if !detail.is_empty() {
        let body = gtk::Label::new(Some(detail));
        body.set_wrap(true);
        body.set_max_width_chars(52);
        body.set_justify(gtk::Justification::Center);
        all.append(&body);
    }
    win.update_property(&[
        gtk::accessible::Property::Label(message),
        gtk::accessible::Property::Description(detail),
    ]);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_homogeneous(true);
    row.set_margin_top(12);
    all.append(&row);
    win.set_child(Some(&all));

    let then: Answer = Rc::new(RefCell::new(Some(Box::new(then))));
    let words = mnemonics(buttons);
    let mut cancel = None;
    for (i, (word, shown)) in buttons.iter().zip(&words).enumerate() {
        let (icon, destructive) = look(word);
        let b = thea_icons::worded(icon, shown);
        if destructive && i > 0 {
            b.add_css_class("destructive-action");
        }
        let (win, then) = (win.clone(), then.clone());
        b.connect_clicked(move |_| {
            let answer = then.borrow_mut().take();
            win.destroy();
            if let Some(answer) = answer {
                answer(i);
            }
        });
        row.append(&b);
        if i == 0 {
            cancel = Some(b);
        }
    }
    {
        let then = then.clone();
        win.connect_close_request(move |_| {
            if let Some(answer) = then.borrow_mut().take() {
                answer(0);
            }
            gtk::glib::Propagation::Proceed
        });
    }
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::CallbackAction::new(|w, _| {
            if let Some(w) = w.downcast_ref::<gtk::Window>() {
                w.close();
            }
            gtk::glib::Propagation::Stop
        })),
    ));
    win.add_controller(keys);
    win.set_default_widget(cancel.as_ref());
    win.present();
    if let Some(c) = cancel {
        c.grab_focus();
    }
}

/// Takes no clicks for a moment: after an action that changes a list
/// under the pointer, the second click of a double one does not land on
/// whatever moved there (the guide test's C3). Nothing is grayed.
pub fn pause_clicks(w: &impl IsA<gtk::Widget>) {
    let w = w.as_ref().clone();
    w.set_can_target(false);
    let weak = w.downgrade();
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
        if let Some(w) = weak.upgrade() {
            w.set_can_target(true);
        }
    });
}

/// A "Remove…" button (#62): `ask` says what would go with it (or why it
/// can't go); the admin is asked, then `remove` runs and `then` follows.
pub fn remove_button(
    state: &Shared,
    what: &str,
    ask: impl Fn(&Board) -> Result<Option<String>, String> + 'static,
    remove: impl Fn(&Board) -> Result<String, String> + 'static,
    then: impl Fn() + 'static,
) -> gtk::Button {
    let button = thea_icons::tool(
        "user-trash-symbolic",
        "Remove…",
        &format!("Remove {what}. Asks first."),
    );
    button.add_css_class("destructive-action");
    let (remove, then) = (Rc::new(remove), Rc::new(then));
    let (state2, what) = (state.clone(), what.to_string());
    button.connect_clicked(move |_| {
        let asked = state2.borrow().board.as_ref().map(&ask);
        let detail = match asked {
            None => return,
            Some(Err(e)) => return state2.borrow().say(Err(e)),
            Some(Ok(Some(q))) => q,
            Some(Ok(None)) => "It can't be brought back.".to_string(),
        };
        let (state, remove, then) = (state2.clone(), remove.clone(), then.clone());
        confirm(
            &state2,
            &format!("Remove {what}?"),
            &detail,
            "Remove",
            move |yes| {
                if yes && change(&state, |b| remove(b)) {
                    then();
                }
            },
        );
    });
    button
}

/// Asks before something hard to undo; `then` hears whether to go ahead.
/// The box's buttons are Cancel (the default) and `yes`, each with its
/// icon.
pub fn confirm(state: &Shared, message: &str, detail: &str, yes: &str, then: impl FnOnce(bool) + 'static) {
    choose(state, message, detail, &["Cancel", yes], move |picked| {
        then(picked == 1)
    });
}

/// A switch that saves when flipped; a refused change flips it back.
/// With `ask_off` (a question and what it means), turning it off asks
/// first, for a change that is hard to undo.
pub fn saving_switch(
    state: &Shared,
    on: bool,
    set: impl Fn(&Board, bool) -> Result<String, String> + 'static,
    ask_off: Option<(&'static str, &'static str)>,
) -> gtk::Switch {
    let switch = gtk::Switch::new();
    switch.set_active(on);
    let undoing = Rc::new(Cell::new(false));
    let set = Rc::new(set);
    let state = state.clone();
    switch.connect_state_set(move |sw, on| {
        if undoing.get() {
            return gtk::glib::Propagation::Proceed;
        }
        // Shows `to` once the click is over, without saving it again.
        let put = {
            let (sw, undoing) = (sw.clone(), undoing.clone());
            move |to: bool| {
                gtk::glib::idle_add_local_once(move || {
                    undoing.set(true);
                    sw.set_active(to);
                    sw.set_state(to);
                    undoing.set(false);
                });
            }
        };
        if !on && let Some((question, detail)) = ask_off {
            let (state2, set) = (state.clone(), set.clone());
            confirm(&state, question, detail, "Turn it off", move |yes| {
                put(!(yes && change(&state2, |b| set(b, false))));
            });
            return gtk::glib::Propagation::Stop;
        }
        if change(&state, |b| set(b, on)) {
            gtk::glib::Propagation::Proceed
        } else {
            put(!on);
            gtk::glib::Propagation::Stop
        }
    });
    switch
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_buttons_get_different_mnemonics() {
        assert_eq!(
            mnemonics(&["Cancel", "Remove", "Remove and erase"]),
            ["_Cancel", "_Remove", "Remove _and erase"]
        );
        assert_eq!(mnemonics(&["Cancel", "Clear words"]), ["_Cancel", "Clear _words"]);
        assert_eq!(mnemonics(&["Cancel", "Ca_n"]), ["_Cancel", "C_a__n"]);
    }

    #[test]
    fn question_buttons_have_symbolic_icons_and_only_cancel_is_safe_by_default() {
        for w in [
            "Cancel",
            "Remove",
            "Reject",
            "Restore",
            "Turn it off",
            "Grant",
            "Anything",
        ] {
            assert!(look(w).0.ends_with("-symbolic"), "{w}");
        }
        assert!(!look("Cancel").1);
        assert!(look("Remove").1 && look("Remove and erase").1 && look("Delete").1);
    }
}
