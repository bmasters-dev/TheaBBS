//! Publishing (plan-m10.md 10.7, D-93): the Publish button and its menu
//! (publish at a set time, cancel it, throw the draft away, the versions
//! published), and the activity log entries they make.

use gtk::prelude::*;
use gtk4 as gtk;
use std::sync::Arc;

use gtk::{gio, glib};
use thea_build::changes;
use thea_build::doc::{Dirs, Document};
use thea_screen::package::Package;
use thea_server::activity::{Entry, Kind};
use thea_server::screen_check::{Known, check_draft};

use super::buttons::{Answer, escape_closes, question};
use super::{Shared, Ui, fill_screens, open, refresh, save_draft, say};

/// The Publish button with its menu, its actions put on the window.
pub fn header(app: &Shared, ui: &Ui) -> gtk::Box {
    let plain = |name: &str, f: fn(&Shared, &Ui)| {
        let a = gio::SimpleAction::new(name, None);
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |_, _| f(&app, &ui2));
        ui.window.add_action(&a);
    };
    plain("publish", publish);
    plain("publish-at", ask_time);
    plain("publish-cancel", cancel_time);
    plain("throw-away", throw_away);
    plain("delete-screen", delete_screen);
    plain("versions", versions);

    let menu = gio::Menu::new();
    let when = gio::Menu::new();
    when.append(Some("Publish at a set time…"), Some("win.publish-at"));
    when.append(Some("Cancel the set time"), Some("win.publish-cancel"));
    menu.append_section(None, &when);
    let other = gio::Menu::new();
    other.append(Some("Screen reader check…"), Some("win.access-check"));
    other.append(Some("Versions published…"), Some("win.versions"));
    other.append(Some("Throw the draft away…"), Some("win.throw-away"));
    other.append(Some("Delete the screen…"), Some("win.delete-screen"));
    menu.append_section(None, &other);

    ui.publish.set_action_name(Some("win.publish"));
    ui.publish.add_css_class("suggested-action");
    let more = gtk::MenuButton::builder().menu_model(&menu).build();
    thea_icons::name_it(
        &more,
        "More publishing",
        "Publish later, screen reader check, versions, throw the draft away, delete the screen",
    );
    // The class goes on the button inside, so it is blue as Publish is.
    match more.first_child() {
        Some(inner) => inner.add_css_class("suggested-action"),
        None => more.add_css_class("suggested-action"),
    }
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("linked");
    b.append(&ui.publish);
    b.append(&more);
    if let Some(gapp) = ui.window.application() {
        gapp.set_accels_for_action("win.publish", &["<Ctrl><Shift>p"]);
    }
    b
}

/// A time, as the builder shows it: "Dec 16, 2026, 20:00".
pub fn when(t: i64) -> String {
    glib::DateTime::from_unix_local(t)
        .ok()
        .and_then(|d| d.format("%b %-d, %Y, %H:%M").ok())
        .map_or_else(|| t.to_string(), |s| s.to_string())
}

/// The same to the second: "Dec 16, 2026, 20:00:07".
fn when_exact(t: i64) -> String {
    glib::DateTime::from_unix_local(t)
        .ok()
        .and_then(|d| d.format("%b %-d, %Y, %H:%M:%S").ok())
        .map_or_else(|| t.to_string(), |s| s.to_string())
}

fn now() -> i64 {
    glib::DateTime::now_utc().map_or(0, |d| d.to_unix())
}

/// Writes `text` in the board's activity log, as the admin's doing.
fn note(dirs: &Dirs, text: &str) {
    if let Ok(board) = thea_conf::board::Board::open(&dirs.board) {
        let e = Entry::new(
            Kind::Screen,
            None,
            format!("{text} (by the admin, with thea-build)"),
        );
        // The log is the admin's record: a failure to write it changes nothing.
        let _ = board.run(board.store.log_activity(&e));
    }
}

/// What the board would say is wrong with `pkg` as screen `name`.
fn problems(app: &Shared, name: &str, pkg: &Package) -> Vec<String> {
    let a = app.borrow();
    let board = thea_conf::board::Board::open(&a.dirs.board).ok();
    let known = board.as_ref().and_then(|b| {
        let config = b.settings.config().ok()?;
        b.run(Known::read(&b.store, &config))
    });
    let places = a.dirs.places();
    check_draft(&a.folder, name, pkg, known.as_ref())
        .into_iter()
        .map(|p| draft_words(p, &|n| places.draft(n).is_file()))
        .collect()
}

/// A problem about a screen that is only a draft so far says so: the
/// board doesn't have it until it is published.
fn draft_words(problem: String, is_draft: &dyn Fn(&str) -> bool) -> String {
    let Some(i) = problem.find("screen \"") else {
        return problem;
    };
    let rest = &problem[i + 8..];
    let Some(end) = rest.find("\" does not exist") else {
        return problem;
    };
    if is_draft(&rest[..end]) {
        let name = &rest[..end];
        format!(
            "{}screen {name:?} is only a draft so far: publish it too",
            &problem[..i]
        )
    } else {
        problem
    }
}

/// What the board would say is wrong with the open screen.
pub(super) fn open_problems(app: &Shared) -> Vec<String> {
    let (name, pkg) = {
        let a = app.borrow();
        let Some(doc) = a.doc.as_ref() else {
            return Vec::new();
        };
        let Ok(pkg) = doc.package() else { return Vec::new() };
        (doc.name.clone(), pkg)
    };
    problems(app, &name, &pkg)
}

/// The open screen's name, saved first if it changed; or a word on why not.
fn saved_name(app: &Shared, ui: &Ui) -> Option<String> {
    let Some(name) = app.borrow().doc.as_ref().map(|d| d.name.clone()) else {
        say(ui, Err("Open a screen first.".into()));
        return None;
    };
    if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
        save_draft(app, ui, true);
    }
    Some(name)
}

fn publish(app: &Shared, ui: &Ui) {
    let Some(name) = saved_name(app, ui) else { return };
    let pkg = {
        let a = app.borrow();
        let Some(doc) = a.doc.as_ref() else { return };
        if !doc.draft {
            drop(a);
            say(
                ui,
                Ok(format!(
                    "Nothing to publish: {name} hasn't changed since it was published."
                )),
            );
            return;
        }
        doc.package()
    };
    let pkg = match pkg {
        Ok(p) => p,
        Err(e) => return say(ui, Err(format!("Publishing {name}: {e}"))),
    };
    if !readers_ok(app, ui, &name) {
        return;
    }
    let found = problems(app, &name, &pkg);
    if found.is_empty() {
        put_live_asking(app, ui, &name, &pkg);
        return;
    }
    let list = found
        .iter()
        .map(|p| format!("• {p}"))
        .collect::<Vec<_>>()
        .join("\n");
    confirm(
        ui,
        "Publish with problems?",
        &match found.len() {
            1 => format!(
                "The board found a problem in {name}:\n\n{list}\n\nMembers would meet it. Fix it first, or publish anyway."
            ),
            n => format!(
                "The board found {n} problems in {name}:\n\n{list}\n\nMembers would meet them. Fix them first, or publish anyway."
            ),
        },
        ("thea-publish-symbolic", "Publish anyway"),
        true,
        {
            let (app, ui, name) = (app.clone(), ui.clone(), name.clone());
            move || put_live_asking(&app, &ui, &name, &pkg)
        },
    );
}

/// Whether a screen reader can say everything on the screen (D-95: it
/// isn't published until it can); if not, the check's window says what's
/// missing.
fn readers_ok(app: &Shared, ui: &Ui, name: &str) -> bool {
    let n = super::checking::needs(app).len();
    if n == 0 {
        return true;
    }
    super::checking::show(app, ui);
    say(
        ui,
        Err(format!(
            "This draft of {name} isn't published: {} for screen readers first (listed in the window).",
            if n == 1 {
                "one thing needs words".to_string()
            } else {
                format!("{n} things need words")
            }
        )),
    );
    false
}

/// Publishes `pkg` as `name`, asking first when the published screen was
/// changed outside the builder since (that one is kept in the history).
fn put_live_asking(app: &Shared, ui: &Ui, name: &str, pkg: &Package) {
    let changed = {
        let a = app.borrow();
        a.changed_outside
            || a.dirs.places().changed_since_published(name)
            || super::watch::draft_behind(&a.dirs, name)
    };
    if !changed {
        return put_live(app, ui, name, pkg);
    }
    confirm(
        ui,
        "Replace a screen changed elsewhere?",
        &format!(
            "The published {name} was changed outside the builder (by hand, or with thea-admin) since it was last published here. Publishing replaces it with your draft. The changed one is kept: Versions published… has it."
        ),
        ("thea-publish-symbolic", "Publish"),
        true,
        {
            let (app, ui, name, pkg) = (app.clone(), ui.clone(), name.to_string(), pkg.clone());
            move || put_live(&app, &ui, &name, &pkg)
        },
    );
}

/// A screen that can't be opened: says why and, if a version of it is
/// kept, offers that one as a draft.
pub(super) fn offer_last_good(app: &Shared, ui: &Ui, name: &str, why: &str) {
    let last = app
        .borrow()
        .dirs
        .places()
        .history(name)
        .into_iter()
        .find_map(|v| Some((v.at, Package::load(&v.path).ok()?)));
    // The packing library's words, put plainly.
    let why = if why.contains("zip") || why.contains("Zip") || why.contains("is damaged") {
        format!("{name}.screen is damaged: it isn't a screen file the board can read any more.")
    } else {
        why.to_string()
    };
    let Some((at, pkg)) = last else {
        return say(ui, Err(format!("{name} can't be opened: {why}")));
    };
    confirm(
        ui,
        &format!("{name} can't be opened"),
        &format!(
            "{why}\n\nThe version published on {} is kept. Open it as your draft, to look over and publish again?",
            when(at)
        ),
        ("document-open-symbolic", "Open it as a draft"),
        false,
        {
            let (app, ui, name) = (app.clone(), ui.clone(), name.to_string());
            move || put_back(&app, &ui, &name, at, pkg.clone())
        },
    );
}

/// Publishes `pkg` as `name` now.
fn put_live(app: &Shared, ui: &Ui, name: &str, pkg: &Package) {
    let dirs = app.borrow().dirs.clone();
    match dirs.places().publish(name, pkg, now()) {
        Ok(()) => {
            {
                let mut a = app.borrow_mut();
                a.set_for = None;
                a.changed_outside = false;
                if let Some(doc) = a.doc.as_mut().filter(|d| d.name == name) {
                    doc.mark_published();
                }
            }
            note(&dirs, &format!("published the screen {name}"));
            fill_screens(app, ui);
            refresh(app, ui);
            say(ui, Ok(published_words(&dirs, name)));
        }
        Err(e) => say(ui, Err(format!("Publishing {name}: {e}"))),
    }
}

fn ask_time(app: &Shared, ui: &Ui) {
    let Some(name) = saved_name(app, ui) else { return };
    if !app.borrow().doc.as_ref().is_some_and(|d| d.draft) {
        say(
            ui,
            Ok(format!(
                "Nothing to publish: {name} hasn't changed since it was published."
            )),
        );
        return;
    }
    if !readers_ok(app, ui, &name) {
        return;
    }
    // The board checks again at the time, and with nobody there to say
    // "publish anyway" it publishes only a screen without problems.
    let pkg = match app.borrow().doc.as_ref().map(Document::package) {
        Some(Ok(p)) => p,
        Some(Err(e)) => return say(ui, Err(format!("Publishing {name}: {e}"))),
        None => return,
    };
    let found = problems(app, &name, &pkg);
    if found.is_empty() {
        return choose_time(app, ui, name);
    }
    let list = found
        .iter()
        .map(|p| format!("• {p}"))
        .collect::<Vec<_>>()
        .join("\n");
    confirm(
        ui,
        "Set a time with problems?",
        &format!(
            "The board found {} in {name}:\n\n{list}\n\nAt a set time nobody is there to say \u{201c}publish anyway\u{201d}, so the board publishes it then only if {} fixed by then; if not, it stays a draft and the activity log says why.",
            if found.len() == 1 {
                "a problem".to_string()
            } else {
                format!("{} problems", found.len())
            },
            if found.len() == 1 { "it is" } else { "they are" },
        ),
        ("alarm-symbolic", "Choose a time anyway"),
        false,
        {
            let (app, ui) = (app.clone(), ui.clone());
            move || choose_time(&app, &ui, name.clone())
        },
    );
}

/// The dialog that sets when the draft of `name` is published.
fn choose_time(app: &Shared, ui: &Ui, name: String) {
    // The next whole hour, or the time already set.
    let start = app.borrow().set_for.unwrap_or_else(|| (now() / 3600 + 1) * 3600);
    let start = glib::DateTime::from_unix_local(start).ok();
    let calendar = gtk::Calendar::new();
    if let Some(d) = &start {
        calendar.select_day(d);
    }
    let spin = |max: f64, v: i32| {
        let s = gtk::SpinButton::with_range(0.0, max, 1.0);
        s.set_wrap(true);
        s.set_value(f64::from(v));
        // "07", like a clock.
        s.connect_output(|s| {
            s.set_text(&format!("{:02}", s.value() as i32));
            glib::Propagation::Stop
        });
        s
    };
    let hour = spin(23.0, start.as_ref().map_or(0, glib::DateTime::hour));
    let minute = spin(59.0, start.as_ref().map_or(0, glib::DateTime::minute));
    let clock = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    clock.append(&gtk::Label::new(Some("At")));
    clock.append(&hour);
    clock.append(&gtk::Label::new(Some(":")));
    clock.append(&minute);
    let note_ = gtk::Label::new(Some(
        "Your draft is published then, as it is at that time: you can keep working on it till then. The board does it while it's open; if it's closed then, it publishes when it next opens, and says so in the activity log. The time is this computer's.",
    ));
    note_.set_wrap(true);
    note_.set_max_width_chars(48);
    note_.set_xalign(0.0);
    note_.add_css_class("dim-label");
    let set = thea_icons::worded("alarm-symbolic", "Set the time");
    set.add_css_class("suggested-action");
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let dialog = dialog_with(ui, &format!("Publish {name} at…"), &set, &cancel, |body| {
        body.append(&calendar);
        body.append(&clock);
        body.append(&note_);
    });
    {
        let (app, ui, dialog) = (app.clone(), ui.clone(), dialog.clone());
        set.connect_clicked(move |_| {
            let d = calendar.date();
            let at = glib::DateTime::from_local(
                d.year(),
                d.month(),
                d.day_of_month(),
                hour.value() as i32,
                minute.value() as i32,
                0.0,
            )
            .map_or(0, |t| t.to_unix());
            if at <= now() {
                note_.add_css_class("error");
                note_.set_text("That time has passed: choose one to come, or use Publish.");
                return;
            }
            let dirs = app.borrow().dirs.clone();
            match dirs.places().schedule(&name, Some(at)) {
                Ok(()) => {
                    app.borrow_mut().set_for = Some(at);
                    note(
                        &dirs,
                        &format!("set the screen {name} to be published on {}", when(at)),
                    );
                    refresh(&app, &ui);
                    say(&ui, Ok(format!("{name} will be published on {}.", when(at))));
                    dialog.close();
                }
                Err(e) => {
                    note_.add_css_class("error");
                    note_.set_text(&e);
                }
            }
        });
    }
    dialog.present();
}

fn cancel_time(app: &Shared, ui: &Ui) {
    let Some(name) = app.borrow().doc.as_ref().map(|d| d.name.clone()) else {
        return say(ui, Err("Open a screen first.".into()));
    };
    let dirs = app.borrow().dirs.clone();
    // As it is on disk: the board may have published it already.
    if dirs.places().scheduled(&name).is_none() {
        app.borrow_mut().set_for = None;
        refresh(app, ui);
        return say(ui, Ok(format!("{name} has no time set to be published.")));
    }
    match dirs.places().schedule(&name, None) {
        Ok(()) => {
            app.borrow_mut().set_for = None;
            note(
                &dirs,
                &format!("canceled the set time to publish the screen {name}"),
            );
            refresh(app, ui);
            say(
                ui,
                Ok(format!("{name} has no time set any more: it stays a draft.")),
            );
        }
        Err(e) => say(ui, Err(e)),
    }
}

fn throw_away(app: &Shared, ui: &Ui) {
    let Some((name, draft, dirty)) = app
        .borrow()
        .doc
        .as_ref()
        .map(|d| (d.name.clone(), d.draft, d.dirty))
    else {
        return say(ui, Err("Open a screen first.".into()));
    };
    if !draft && !dirty {
        return say(ui, Ok(format!("{name} has no draft: it is as published.")));
    }
    let published = app.borrow().dirs.published(&name).exists();
    let text = if published {
        format!(
            "Your changes to {name} since it was last published are lost. Members go on seeing the published screen, which opens here again."
        )
    } else {
        format!("{name} was never published, so this deletes it.")
    };
    confirm(
        ui,
        "Throw the draft away?",
        &text,
        ("user-trash-symbolic", "Throw it away"),
        true,
        {
            let (app, ui) = (app.clone(), ui.clone());
            move || {
                let dirs = app.borrow().dirs.clone();
                {
                    let mut a = app.borrow_mut();
                    a.doc = None;
                    a.selection.clear();
                    a.set_for = None;
                    a.generation += 1;
                }
                let r =
                    Document::discard_draft(&dirs, &name).and_then(|()| dirs.places().schedule(&name, None));
                if published {
                    let _ = open(&app, &ui, &name);
                } else {
                    fill_screens(&app, &ui);
                    refresh(&app, &ui);
                    ui.canvas.queue_draw();
                }
                say(
                    &ui,
                    r.map(|()| match published {
                        true => format!("Threw the draft away: {name} is as published."),
                        false => format!("Threw the draft away: {name} is gone."),
                    }),
                );
            }
        },
    );
}

/// What to say once `name` is published (#117 A20): "members see it
/// now" only when the board is running and some screen leads there.
fn published_words(dirs: &Dirs, name: &str) -> String {
    let home = thea_server::config::Config::load(&dirs.board.join("thea-server.toml"))
        .map(|c| c.server.home.clone())
        .unwrap_or_else(|_| "main".into());
    let reached = needed_because(name, &home).is_some()
        || super::screen_names(dirs)
            .into_iter()
            .map(|(n, _)| n)
            .filter(|n| n != name)
            .filter_map(|n| Package::load(&dirs.published(&n)).ok())
            .any(|p| thea_build::links::leads_to(&p.screen, name));
    let running = thea_server::lock::running(&dirs.board);
    match (running, reached) {
        (true, true) => format!("Published {name}: members see it now."),
        (true, false) => format!(
            "Published {name}, but no published screen leads to it yet: give a button or menu Goto(\"{name}\") so members can reach it."
        ),
        (false, true) => format!("Published {name}. The board isn't running: members see it once it starts."),
        (false, false) => format!(
            "Published {name}. The board isn't running, and no published screen leads to it yet: give a button or menu Goto(\"{name}\")."
        ),
    }
}

/// Why the board can't do without screen `name`, if it can't.
fn needed_because(name: &str, home: &str) -> Option<&'static str> {
    if name == home {
        return Some("it is the board's home screen, where members arrive and Home goes");
    }
    thea_server::publish::needed(home)
        .iter()
        .any(|n| n == name)
        .then_some("members see it before or just after signing in, when their time runs out, or when something goes wrong")
}

/// Takes the open screen off the board, after asking: not one the board
/// needs; the screens that lead to it named first; the live version kept
/// in the history, so it can be put back.
fn delete_screen(app: &Shared, ui: &Ui) {
    let Some(name) = app.borrow().doc.as_ref().map(|d| d.name.clone()) else {
        return say(ui, Err("Open a screen first.".into()));
    };
    let dirs = app.borrow().dirs.clone();
    let home = thea_server::config::Config::load(&dirs.board.join("thea-server.toml"))
        .map(|c| c.server.home.clone())
        .unwrap_or_else(|_| "main".into());
    if let Some(why) = needed_because(&name, &home) {
        question(
            &ui.window,
            &format!("{name} can't be deleted"),
            &format!(
                "The board can't do without it: {why}. Change it instead, or use Versions published… to put an earlier version back."
            ),
            &[Answer {
                icon: "window-close-symbolic",
                word: "Close",
                class: None,
            }],
            0,
            0,
            |_| {},
        );
        return;
    }
    let leading: Vec<String> = super::screen_names(&dirs)
        .into_iter()
        .map(|(n, _)| n)
        .filter(|n| *n != name)
        .filter(|n| {
            [dirs.published(n), dirs.draft(n)]
                .iter()
                .filter_map(|p| Package::load(p).ok())
                .any(|p| thea_build::links::leads_to(&p.screen, &name))
        })
        .collect();
    let published = dirs.published(&name).exists();
    let mut text = if published {
        format!(
            "Members will no longer see {name}, and your draft of it goes too. The version members see now is kept: to put it back, make a new screen called {name} and use Versions published…."
        )
    } else {
        format!("{name} was never published, so this deletes your draft of it for good.")
    };
    if !leading.is_empty() {
        text.push_str(&format!(
            "\n\nThese screens lead to it, and would then lead nowhere until you change them: {}.",
            leading.join(", ")
        ));
    }
    confirm(
        ui,
        &format!("Delete {name}?"),
        &text,
        ("user-trash-symbolic", "Delete it"),
        true,
        {
            let (app, ui) = (app.clone(), ui.clone());
            move || {
                {
                    let mut a = app.borrow_mut();
                    a.doc = None;
                    a.selection.clear();
                    a.set_for = None;
                    a.generation += 1;
                }
                let r = dirs.places().delete(&name, now());
                if let Ok(true) = r {
                    note(&dirs, &format!("deleted the screen {name}"));
                }
                fill_screens(&app, &ui);
                refresh(&app, &ui);
                ui.canvas.queue_draw();
                say(
                    &ui,
                    r.map(|was| match was {
                        true => format!("Deleted {name}. Its published versions are kept, to put it back."),
                        false => format!("Deleted your draft of {name}."),
                    }),
                );
            }
        },
    );
}

/// The window listing the versions of the open screen published.
fn versions(app: &Shared, ui: &Ui) {
    let Some(name) = app.borrow().doc.as_ref().map(|d| d.name.clone()) else {
        return say(ui, Err("Open a screen first.".into()));
    };
    let dirs = app.borrow().dirs.clone();
    let list: Vec<(i64, Package)> = dirs
        .places()
        .history(&name)
        .into_iter()
        .filter_map(|v| Some((v.at, Package::load(&v.path).ok()?)))
        .collect();
    if list.is_empty() {
        return say(
            ui,
            Ok(format!(
                "{name} has no versions kept yet: they are kept from its first publish here."
            )),
        );
    }
    let rows = gtk::ListBox::new();
    rows.add_css_class("navigation-sidebar");
    let live = if dirs.published(&name).exists() {
        "what members see"
    } else {
        "the last published, before it was deleted"
    };
    for (i, (at, pkg)) in list.iter().enumerate() {
        let what = match list.get(i + 1) {
            Some((_, older)) => changes::summary(older, pkg),
            None => "the oldest kept".into(),
        };
        // Two in the same minute are told apart by the second.
        let same_minute = |j: Option<usize>| {
            j.and_then(|j| list.get(j))
                .is_some_and(|(t, _)| when(*t) == when(*at))
        };
        let stamp = if same_minute(i.checked_sub(1)) || same_minute(Some(i + 1)) {
            when_exact(*at)
        } else {
            when(*at)
        };
        let top = gtk::Label::new(Some(&if i == 0 {
            format!("{stamp}  ·  {live}")
        } else {
            stamp
        }));
        top.set_xalign(0.0);
        let below = gtk::Label::new(Some(&what));
        below.set_xalign(0.0);
        below.set_wrap(true);
        below.add_css_class("dim-label");
        let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
        b.set_margin_top(4);
        b.set_margin_bottom(4);
        b.append(&top);
        b.append(&below);
        rows.append(&b);
    }
    let list = Arc::new(list);
    let preview = gtk::DrawingArea::new();
    preview.set_content_width(480);
    preview.set_content_height(360);
    preview.set_hexpand(true);
    preview.set_vexpand(true);
    let shown: std::rc::Rc<std::cell::Cell<usize>> = std::rc::Rc::default();
    {
        let (app, list, shown, name) = (app.clone(), list.clone(), shown.clone(), name.clone());
        preview.set_draw_func(move |_, cr, w, h| {
            let Some((_, pkg)) = list.get(shown.get()) else {
                return;
            };
            draw_preview(&app, &name, pkg, cr, w, h);
        });
    }
    {
        let (preview, shown) = (preview.clone(), shown.clone());
        rows.connect_row_selected(move |_, row| {
            if let Some(r) = row {
                shown.set(r.index().max(0) as usize);
                preview.queue_draw();
            }
        });
    }
    rows.select_row(rows.row_at_index(0).as_ref());
    let back = thea_icons::worded("document-revert-symbolic", "Put it back as a draft");
    back.add_css_class("suggested-action");
    back.set_tooltip_text(Some(
        "Open this version as your draft of the screen, to look over and publish again",
    ));
    let close = thea_icons::worded("window-close-symbolic", "Close");
    let side = gtk::ScrolledWindow::builder()
        .child(&rows)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(300)
        .vexpand(true)
        .build();
    let pane = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    pane.append(&side);
    pane.append(&preview);
    let dialog = dialog_with(
        ui,
        &format!("Versions of {name} published"),
        &back,
        &close,
        |body| {
            body.append(&pane);
        },
    );
    dialog.set_default_size(900, 520);
    {
        let (app, ui, dialog) = (app.clone(), ui.clone(), dialog.clone());
        back.connect_clicked(move |_| {
            let i = shown.get();
            let Some((at, pkg)) = list.get(i).cloned() else {
                return;
            };
            let has_draft = app.borrow().doc.as_ref().is_some_and(|d| d.draft || d.dirty);
            let go = {
                let (app, ui, dialog, name) = (app.clone(), ui.clone(), dialog.clone(), name.clone());
                move || {
                    put_back(&app, &ui, &name, at, pkg.clone());
                    dialog.close();
                }
            };
            if has_draft {
                confirm(
                    &ui,
                    "Replace your draft?",
                    &format!("{name} has a draft not yet published. Putting this version back replaces it."),
                    ("document-revert-symbolic", "Replace the draft"),
                    true,
                    go,
                );
            } else {
                go();
            }
        });
    }
    dialog.present();
}

/// Makes version `pkg` (published at `at`) the draft of `name`, open.
fn put_back(app: &Shared, ui: &Ui, name: &str, at: i64, pkg: Package) {
    let dirs = app.borrow().dirs.clone();
    let mut doc = Document::from_package(name, pkg, true);
    if let Err(e) = doc.save_draft(&dirs) {
        return say(ui, Err(format!("Putting it back: {e}")));
    }
    {
        let mut a = app.borrow_mut();
        a.doc = Some(doc);
        a.selection.clear();
        a.picture = None;
        a.generation += 1;
    }
    note(
        &dirs,
        &format!(
            "put back the screen {name} as published on {}, as a draft",
            when(at)
        ),
    );
    fill_screens(app, ui);
    refresh(app, ui);
    let members = if dirs.published(name).exists() {
        "members still see the published screen until you publish"
    } else {
        "members see it again once you publish"
    };
    say(
        ui,
        Ok(format!(
            "Put back {name} as published on {}: it's your draft now; {members}.",
            when(at)
        )),
    );
}

/// `pkg` drawn to fit `w`×`h`.
fn draw_preview(app: &Shared, name: &str, pkg: &Package, cr: &gtk::cairo::Context, w: i32, h: i32) {
    let (cw, ch) = pkg.screen.canvas();
    let s = (f64::from(w) / f64::from(cw)).min(f64::from(h) / f64::from(ch));
    let size = ((f64::from(cw) * s) as u32, (f64::from(ch) * s) as u32);
    if size.0 == 0 || size.1 == 0 {
        return;
    }
    let mut a = app.borrow_mut();
    let shared = Arc::new(pkg.clone());
    let resolution = thea_screen::resolve::resolve(name, &shared, &a.samples, &a.folder);
    let a = &mut *a;
    let Some(frame) = a.renderer.render(
        &resolution.screen,
        &resolution.assets,
        size,
        &thea_render::UiState::default(),
    ) else {
        return;
    };
    let Some(surface) = thea_canvas::gtk_view::surface_of(&frame.pixmap) else {
        return;
    };
    let x = (f64::from(w) - f64::from(size.0)) / 2.0;
    let y = (f64::from(h) - f64::from(size.1)) / 2.0;
    if cr.set_source_surface(&surface, x, y).is_ok() {
        let _ = cr.paint();
    }
}

/// A small window over the builder: `fill` adds the body, then the two
/// buttons go below, `yes` the default.
fn dialog_with(
    ui: &Ui,
    title: &str,
    yes: &gtk::Button,
    no: &gtk::Button,
    fill: impl FnOnce(&gtk::Box),
) -> gtk::Window {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    fill(&body);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(no);
    buttons.append(yes);
    body.append(&buttons);
    let dialog = gtk::Window::builder()
        .title(title)
        .transient_for(&ui.window)
        .modal(true)
        .child(&body)
        .build();
    dialog.set_default_widget(Some(yes));
    let d = dialog.clone();
    no.connect_clicked(move |_| d.close());
    escape_closes(&dialog);
    dialog
}

/// Asks before `then`: `text`, with Cancel and `yes` (its icon `icon`).
/// Cancel is what Enter and Escape do.
fn confirm(
    ui: &Ui,
    title: &str,
    text: &str,
    (icon, yes): (&str, &str),
    risky: bool,
    then: impl Fn() + 'static,
) {
    let answers = [
        Answer {
            icon: "window-close-symbolic",
            word: "Cancel",
            class: None,
        },
        Answer {
            icon,
            word: yes,
            class: Some(if risky {
                "destructive-action"
            } else {
                "suggested-action"
            }),
        },
    ];
    question(&ui.window, title, text, &answers, 0, 0, move |i| {
        if i == 1 {
            then();
        }
    });
}

/// What the subtitle adds after the screen's name.
pub fn status(draft: bool, set_for: Option<i64>) -> String {
    match (draft, set_for) {
        (_, Some(at)) => format!(" · draft, to be published on {}", when(at)),
        (true, None) => " · draft".into(),
        (false, None) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_named_as_one() {
        let said = draft_words(
            "the button \"Lab\", step 1: screen \"lab\" does not exist".into(),
            &|n| n == "lab",
        );
        assert_eq!(
            said,
            "the button \"Lab\", step 1: screen \"lab\" is only a draft so far: publish it too"
        );
        let other = "screen \"gone\" does not exist".to_string();
        assert_eq!(draft_words(other.clone(), &|n| n == "lab"), other);
    }
}
