//! See it as and Try it (plan-m10.md 10.8, D-94): the menu choosing who
//! the screen is drawn for, the switch drawing what they don't see faded,
//! and Try it, where buttons work as in the terminal.

use gtk::prelude::*;
use gtk4 as gtk;

use gtk::{gio, glib};
use thea_build::geom;
use thea_build::seeas::{self, Board, Outcome, Viewer};
use thea_screen::resolve::{Control, RItem};
use thea_screen::types::Action;

use super::buttons::{Answer, escape_closes, question};
use super::{Shared, Ui, open, refresh, say, screen_names, show_selection, sync_item_list};

/// Where a screen's Home goes: a new board's home screen.
const HOME: &str = "main";

/// Reads the board's templates, flags for all and admin powers. A board
/// that can't be opened leaves the menu with the viewers that need none.
pub fn load_board(app: &Shared) {
    let dir = app.borrow().dirs.board.clone();
    let Ok(b) = thea_conf::board::Board::open(&dir) else {
        return;
    };
    let board = Board {
        for_all: b
            .run(b.store.flag_definitions())
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f.granted_to_all)
            .map(|f| f.name)
            .collect(),
        powers: b.run(b.store.admin_powers()).unwrap_or_default(),
        templates: b.run(b.store.templates()).unwrap_or_default(),
        name: b.settings.config().map(|c| c.board.name).unwrap_or_default(),
    };
    app.borrow_mut().board = board;
}

/// The See it as menu button and the Try it switch, their actions put on
/// the window.
pub fn header(app: &Shared, ui: &Ui) -> gtk::Box {
    {
        let a = gio::SimpleAction::new("see-as", Some(glib::VariantTy::STRING));
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |_, v| {
            let Some(who) = v.and_then(|v| v.get::<String>()) else {
                return;
            };
            let viewer = {
                let a = app.borrow();
                match who.as_str() {
                    "visitor" => Some(Viewer::visitor()),
                    "admin" => Some(Viewer::admin(&a.board)),
                    "nobody" => Some(Viewer::nobody()),
                    t => t
                        .strip_prefix("t:")
                        .and_then(|t| a.board.templates.iter().find(|x| x.name == t))
                        .map(|t| Viewer::template(t, &a.board)),
                }
            };
            if let Some(v) = viewer {
                set_viewer(&app, &ui2, v);
            }
        });
        ui.window.add_action(&a);
    }
    {
        let a = gio::SimpleAction::new("see-member", None);
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |_, _| ask_member(&app, &ui2));
        ui.window.add_action(&a);
    }
    {
        let on = app.borrow().faded;
        let a = gio::SimpleAction::new_stateful("faded", None, &on.to_variant());
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |act, _| {
            let on = !act.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
            act.set_state(&on.to_variant());
            {
                let mut a = app.borrow_mut();
                a.faded = on;
                a.picture = None;
                a.generation += 1;
            }
            ui2.canvas.queue_draw();
            say(
                &ui2,
                Ok(if on {
                    "What they don't see is drawn faded: you can still select it.".into()
                } else {
                    "What they don't see is left out.".into()
                }),
            );
        });
        ui.window.add_action(&a);
    }

    let menu = gio::Menu::new();
    let who = gio::Menu::new();
    who.append(Some("Nobody in particular"), Some("win.see-as::nobody"));
    who.append(Some("A visitor"), Some("win.see-as::visitor"));
    // Visitors are on the guest template: "A visitor" says it already (#117 C8).
    for t in app
        .borrow()
        .board
        .templates
        .iter()
        .filter(|t| t.name != thea_server::starter::GUEST)
    {
        let item = gio::MenuItem::new(Some(&format!("A member: {}", t.name)), None);
        item.set_action_and_target_value(Some("win.see-as"), Some(&format!("t:{}", t.name).to_variant()));
        who.append_item(&item);
    }
    who.append(Some("A member by username…"), Some("win.see-member"));
    who.append(Some("The admin"), Some("win.see-as::admin"));
    menu.append_section(None, &who);
    let how = gio::Menu::new();
    how.append(Some("Show what they don't see, faded"), Some("win.faded"));
    menu.append_section(None, &how);
    ui.see_as.set_menu_model(Some(&menu));
    show_label(app, ui);

    {
        let (app, ui2) = (app.clone(), ui.clone());
        ui.try_it
            .connect_toggled(move |b| trying(&app, &ui2, b.is_active()));
    }
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    b.append(&ui.see_as);
    b.append(&ui.try_it);
    b
}

fn show_label(app: &Shared, ui: &Ui) {
    let a = app.borrow();
    let short: String = a.viewer.short.chars().take(14).collect();
    let more = if a.viewer.short.chars().count() > 14 {
        "…"
    } else {
        ""
    };
    ui.see_as_label.set_text(&format!("{short}{more}"));
    thea_icons::name_it(
        &ui.see_as,
        "As",
        &format!(
            "Drawn as {} sees it. Choose who: their flags and the board's settings decide the screen's conditions",
            a.viewer.label
        ),
    );
}

fn set_viewer(app: &Shared, ui: &Ui, v: Viewer) {
    let label = v.label.clone();
    {
        let mut a = app.borrow_mut();
        let super::App { samples, board, .. } = &mut *a;
        v.apply(samples, board);
        a.viewer = v;
        a.picture = None;
        a.generation += 1;
    }
    show_label(app, ui);
    refresh(app, ui);
    say(ui, Ok(format!("Drawn as {label} sees it.")));
}

fn ask_member(app: &Shared, ui: &Ui) {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("username"));
    entry.set_activates_default(true);
    let note = gtk::Label::new(Some(
        "The screen is drawn with their flags and details, as the board has them now.",
    ));
    note.set_wrap(true);
    note.set_xalign(0.0);
    note.add_css_class("dim-label");
    let go = thea_icons::worded("avatar-default-symbolic", "See it as them");
    go.add_css_class("suggested-action");
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&go);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    for m in [16, 16] {
        body.set_margin_start(m);
        body.set_margin_end(m);
        body.set_margin_top(m);
        body.set_margin_bottom(m);
    }
    body.append(&entry);
    body.append(&note);
    body.append(&buttons);
    let dialog = gtk::Window::builder()
        .title("See it as a member")
        .transient_for(&ui.window)
        .modal(true)
        .default_width(380)
        .child(&body)
        .build();
    dialog.set_default_widget(Some(&go));
    escape_closes(&dialog);
    {
        let d = dialog.clone();
        cancel.connect_clicked(move |_| d.close());
    }
    {
        let (app, ui, dialog) = (app.clone(), ui.clone(), dialog.clone());
        go.connect_clicked(move |_| {
            let name = entry.text().trim().to_string();
            if name.is_empty() {
                return;
            }
            let dir = app.borrow().dirs.board.clone();
            let found = thea_conf::board::Board::open(&dir)
                .and_then(|b| b.run(b.store.user_by_username(&name)).map_err(|e| e.to_string()));
            match found {
                Ok(Some(u)) => {
                    dialog.close();
                    set_viewer(&app, &ui, Viewer::member(&u));
                }
                Ok(None) => {
                    note.add_css_class("error");
                    note.set_text(&format!("There is no member called {name}."));
                }
                Err(e) => {
                    note.add_css_class("error");
                    note.set_text(&e);
                }
            }
        });
    }
    dialog.present();
}

/// Turns Try it on or off.
fn trying(app: &Shared, ui: &Ui, on: bool) {
    if !on {
        if app.borrow_mut().trying.take().is_some() {
            {
                let mut a = app.borrow_mut();
                // Back to placeholders as written, to build with.
                a.samples.show = false;
                a.picture = None;
                a.generation += 1;
            }
            ui.canvas.set_cursor_from_name(None);
            ui.canvas.queue_draw();
            say(ui, Ok("Back to building.".into()));
        }
        return;
    }
    let Some(name) = app.borrow().doc.as_ref().map(|d| d.name.clone()) else {
        ui.try_it.set_active(false);
        return say(ui, Err("Open a screen first.".into()));
    };
    super::checking::stop_tab_order(app, ui);
    {
        let mut a = app.borrow_mut();
        a.trying = Some(vec![name]);
        // Placeholders show the viewer's values (samples for the rest), as
        // the board fills them in.
        a.samples.show = true;
        // Drawn again without what the viewer doesn't see.
        a.picture = None;
        a.generation += 1;
        a.selection.clear();
        a.boxsel = None;
        a.tool = None;
    }
    sync_item_list(app, ui);
    show_selection(app, ui);
    ui.canvas.set_cursor_from_name(Some("pointer"));
    ui.canvas.grab_focus();
    ui.canvas.queue_draw();
    let who = app.borrow().viewer.label.clone();
    say(
        ui,
        Ok(format!(
            "Try it, as {who}: click the buttons. Flags they set change what shows. Esc or Try it again goes back to building."
        )),
    );
}

/// Stops Try it, if it is on (Esc).
pub fn stop_trying(ui: &Ui) -> bool {
    if ui.try_it.is_active() {
        ui.try_it.set_active(false);
        true
    } else {
        false
    }
}

/// While Try it is on, a click on the canvas presses what's under it
/// instead of selecting: taken before the canvas's own gestures see it.
pub fn connect(app: &Shared, ui: &Ui) {
    let click = gtk::GestureClick::builder()
        .button(gtk::gdk::BUTTON_PRIMARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let (app, ui2) = (app.clone(), ui.clone());
    click.connect_pressed(move |g, _, x, y| {
        if app.borrow().trying.is_none() {
            g.set_state(gtk::EventSequenceState::Denied);
            return;
        }
        g.set_state(gtk::EventSequenceState::Claimed);
        press(&app, &ui2, x, y);
    });
    ui.canvas.add_controller(click);
}

fn press(app: &Shared, ui: &Ui, x: f64, y: f64) {
    // The screen as drawn: buttons from included screens and add-ons too.
    // Where buttons overlap, the one earlier in the list takes the click,
    // as in the terminal (screen-format.md 7.1), even when a later one is
    // drawn over it.
    let found: Option<(String, Vec<Action>)> = {
        let a = app.borrow();
        let Some(doc) = &a.doc else { return };
        let at = super::canvas::to_canvas(&a, ui, x, y);
        let r = thea_screen::resolve::resolve(&doc.name, &doc.as_members_see_it(), &a.samples, &a.folder);
        r.screen
            .items
            .iter()
            .find_map(|it| match it {
                RItem::Button {
                    control,
                    rect,
                    label,
                    tip,
                    ..
                } if geom::contains(*rect, at) => Some((*control, button_words(label, tip))),
                _ => None,
            })
            .and_then(|(c, words)| match r.controls.get(c as usize) {
                Some(Control::Button { actions }) => Some((words, actions.clone())),
                _ => None,
            })
    };
    let Some((words, actions)) = found else {
        return say(ui, Ok("That's not a button. (Esc goes back to building.)".into()));
    };
    if actions.is_empty() {
        return say(ui, Ok(format!("Nothing happens: {words} has no actions.")));
    }
    run(app, ui, &actions);
}

/// A button as Try it names it: "the button "Flat one"", or "a button
/// with no words" (a hotspot, say).
fn button_words(label: &str, tip: &str) -> String {
    let words = if label.trim().is_empty() {
        tip.trim()
    } else {
        label.trim()
    };
    if words.is_empty() {
        "the button there (it has no words)".to_string()
    } else {
        format!("the button \u{201c}{words}\u{201d}")
    }
}

/// Runs `actions` and shows what they did.
fn run(app: &Shared, ui: &Ui, actions: &[Action]) {
    let out = {
        let mut a = app.borrow_mut();
        let out = seeas::run(actions, &mut a.samples);
        a.picture = None;
        a.generation += 1;
        out
    };
    let mut notes: Vec<String> = Vec::new();
    for o in out {
        match o {
            Outcome::Flag(t) => notes.push(t),
            Outcome::OnBoard(w) => notes.push(format!("on the board this {w}")),
            Outcome::Message(t) => {
                // The screen's own message, as the terminal shows it.
                question(
                    &ui.window,
                    "Message",
                    &t,
                    &[Answer {
                        icon: "window-close-symbolic",
                        word: "Close",
                        class: None,
                    }],
                    0,
                    0,
                    |_| {},
                );
            }
            Outcome::Confirm { text, yes, no } => {
                let (app, ui2) = (app.clone(), ui.clone());
                // The screen's own question: Yes is what Enter does, as in
                // the terminal; Escape is No.
                question(
                    &ui.window,
                    "Question",
                    &text,
                    &[
                        Answer {
                            icon: "window-close-symbolic",
                            word: "No",
                            class: None,
                        },
                        Answer {
                            icon: "object-select-symbolic",
                            word: "Yes",
                            class: Some("suggested-action"),
                        },
                    ],
                    1,
                    0,
                    move |i| {
                        let branch = if i == 1 { &yes } else { &no };
                        if !branch.is_empty() {
                            run(&app, &ui2, branch);
                        }
                    },
                );
            }
            Outcome::Goto(name) => {
                notes.extend(go(app, ui, &name, false));
            }
            Outcome::Home => notes.extend(go(app, ui, HOME, false)),
            Outcome::Back => {
                let back = {
                    let mut a = app.borrow_mut();
                    a.trying.as_mut().and_then(|t| {
                        (t.len() > 1).then(|| {
                            t.pop();
                            t.last().cloned()
                        })
                    })
                }
                .flatten();
                match back {
                    Some(name) => notes.extend(go(app, ui, &name, true)),
                    None => notes.push("there is nothing to go back to".into()),
                }
            }
        }
    }
    refresh(app, ui);
    ui.canvas.queue_draw();
    if !notes.is_empty() {
        let mut t = notes.join("; ");
        if let Some(first) = t.get(..1) {
            t = first.to_uppercase() + &t[1..];
        }
        say(ui, Ok(format!("{t}.")));
    }
}

/// Opens screen `name` in Try it; what to say if it can't.
fn go(app: &Shared, ui: &Ui, name: &str, back: bool) -> Option<String> {
    let known = screen_names(&app.borrow().dirs).iter().any(|(n, _)| n == name);
    if !known {
        return Some(format!(
            "there is no screen {name}: on the board this shows the missing screen"
        ));
    }
    let _ = open(app, ui, name);
    let mut a = app.borrow_mut();
    if !back && let Some(t) = a.trying.as_mut() {
        t.push(name.to_string());
    }
    Some(format!("went {}to {name}", if back { "back " } else { "" }))
}
