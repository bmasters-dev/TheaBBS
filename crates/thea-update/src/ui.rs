//! The **Check for updates** window: it checks, shows what's new, and on
//! **Update** downloads, checks and installs, then offers to reopen.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gtk4 as gtk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;

use crate::install::{self, Failure};
use crate::whats_new::{self, Section, Version};
use crate::{Installed, Release};

/// What the main button does now.
#[derive(Debug, Clone)]
enum Next {
    Nothing,
    Update(Box<Release>),
    Reopen,
}

#[derive(Debug)]
struct Dialog {
    window: gtk::Window,
    heading: gtk::Label,
    text: gtk::Label,
    notes: gtk::Label,
    scroll: gtk::ScrolledWindow,
    bar: gtk::ProgressBar,
    main: gtk::Button,
    close: gtk::Button,
    next: RefCell<Next>,
    closed: Cell<bool>,
    /// The program to start again: `thea-term`, `thea-conf`, `thea-build`.
    program: &'static str,
    /// Whether the board's package is here (an open board then needs
    /// reopening too).
    board: Cell<bool>,
}

/// Opens the window over `parent` and checks at once. `program` is the
/// running program's name, started again by **Reopen now**. `blocked`, when
/// given, is why this program may not connect out (the walled garden,
/// D-84): the window says so and checks nothing.
pub fn check_for_updates(parent: &impl IsA<gtk::Window>, program: &'static str, blocked: Option<String>) {
    let window = gtk::Window::builder()
        .title("Check for updates")
        .modal(true)
        .transient_for(parent)
        .default_width(620)
        .build();
    let heading = gtk::Label::new(None);
    heading.set_xalign(0.0);
    heading.set_wrap(true);
    heading.add_css_class("title-2");
    let text = gtk::Label::new(None);
    text.set_xalign(0.0);
    text.set_wrap(true);
    text.set_selectable(true);
    let notes = gtk::Label::new(None);
    notes.set_xalign(0.0);
    notes.set_yalign(0.0);
    notes.set_wrap(true);
    notes.set_margin_start(12);
    notes.set_margin_end(12);
    notes.set_margin_top(8);
    notes.set_margin_bottom(8);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&notes)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(300)
        .vexpand(true)
        .visible(false)
        .build();
    scroll.add_css_class("frame");
    let bar = gtk::ProgressBar::new();
    bar.set_show_text(true);
    bar.set_visible(false);
    let main = gtk::Button::with_label("Update");
    main.add_css_class("suggested-action");
    main.set_visible(false);
    let close = gtk::Button::with_label("Close");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&close);
    buttons.append(&main);
    let all = gtk::Box::new(gtk::Orientation::Vertical, 12);
    all.set_margin_start(18);
    all.set_margin_end(18);
    all.set_margin_top(18);
    all.set_margin_bottom(18);
    all.append(&heading);
    all.append(&text);
    all.append(&scroll);
    all.append(&bar);
    all.append(&buttons);
    window.set_child(Some(&all));

    let d = Rc::new(Dialog {
        window,
        heading,
        text,
        notes,
        scroll,
        bar,
        main,
        close,
        next: RefCell::new(Next::Nothing),
        closed: Cell::new(false),
        program,
        board: Cell::new(false),
    });
    {
        let d2 = d.clone();
        d.close.connect_clicked(move |_| d2.window.close());
    }
    {
        let d2 = d.clone();
        d.window.connect_close_request(move |_| {
            d2.closed.set(true);
            glib::Propagation::Proceed
        });
    }
    {
        let d2 = d.clone();
        d.main.connect_clicked(move |_| {
            let next = d2.next.replace(Next::Nothing);
            match next {
                Next::Nothing => {}
                Next::Update(r) => update(d2.clone(), *r),
                Next::Reopen => reopen(&d2),
            }
        });
    }
    d.window.present();
    match blocked {
        Some(why) => d.say("Updates are off for this board", &why, None),
        None => check(d),
    }
}

impl Dialog {
    /// Shows a heading and text, with `main` as the main button's label
    /// (no main button for `None`).
    fn say(&self, heading: &str, text: &str, main: Option<&str>) {
        self.heading.set_text(heading);
        self.text.set_text(text);
        self.text.set_visible(!text.is_empty());
        self.bar.set_visible(false);
        self.main.set_visible(main.is_some());
        self.main.set_sensitive(true);
        if let Some(m) = main {
            self.main.set_label(m);
        }
        self.close.set_visible(true);
        self.close.set_label(if main == Some("Update") {
            "Not now"
        } else {
            "Close"
        });
        self.window.set_deletable(true);
        // On the button, not the text (which would show a caret).
        if main.is_some() {
            self.main.grab_focus();
        } else {
            self.close.grab_focus();
        }
    }

    /// Takes the notes away, and the room they took.
    fn no_notes(&self) {
        self.scroll.set_visible(false);
        self.window.set_default_size(620, -1);
    }

    /// Something going on: the bar shows, the main button doesn't.
    fn busy(&self, heading: &str, text: &str) {
        self.say(heading, text, None);
        self.bar.set_visible(true);
        self.bar.set_text(None);
        self.bar.set_fraction(0.0);
    }

    fn failed(&self, text: &str) {
        self.no_notes();
        self.say("The update didn't finish", text, None);
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

fn check(d: Rc<Dialog>) {
    d.busy("Checking for updates…", "Asking GitHub for the newest TheaBBS.");
    let pulse = {
        let bar = d.bar.clone();
        glib::timeout_add_local(Duration::from_millis(120), move || {
            bar.pulse();
            glib::ControlFlow::Continue
        })
    };
    glib::spawn_future_local(async move {
        let found = gio::spawn_blocking(|| {
            let installed = Installed::now();
            let list = crate::fetch_list();
            (installed, list)
        })
        .await;
        pulse.remove();
        let Ok((installed, list)) = found else {
            d.say(
                "Couldn't check for updates",
                "The check stopped unexpectedly.",
                None,
            );
            return;
        };
        let running = crate::running();
        let have = match (installed.newest(), running.as_ref()) {
            (Some(i), Some(r)) => Some(i.max(r).clone()),
            (i, r) => i.or(r).cloned(),
        };
        let Some(have) = have else {
            d.say(
                "Couldn't check for updates",
                "This program doesn't know its own version.",
                None,
            );
            return;
        };
        d.board
            .set(installed.packages.iter().any(|(p, _)| p == "theabbs"));
        let newest = list.and_then(|l| crate::newest(&l, &have, &installed));
        let installed_newer = running.as_ref().is_some_and(|r| *r < have);
        match newest {
            Err(e) => d.say("Couldn't check for updates", &e, None),
            Ok(Some(r)) if r.debs.is_empty() => {
                d.say(
                    &format!("TheaBBS {} is out", show(&r.version)),
                    &format!(
                        "You have {}. This copy of TheaBBS wasn't installed from its packages, so it can't \
                         update itself: download the new version from {}.",
                        show(&have),
                        crate::RELEASES_PAGE
                    ),
                    None,
                );
                notes(&d, &r);
            }
            Ok(Some(r)) => {
                let names: Vec<&str> = r.debs.iter().map(|d| d.package.as_str()).collect();
                let mut text = format!(
                    "You have {}. Updating downloads {} ({}) and installs {}; your computer asks for \
                     your password.",
                    show(&have),
                    if names.len() == 1 {
                        "its package"
                    } else {
                        "its packages"
                    },
                    mb(r.size()),
                    names.join(" and ")
                );
                if d.board.get() {
                    text.push_str(" The board is backed up first.");
                }
                d.say(
                    &format!("TheaBBS {} is out", show(&r.version)),
                    &text,
                    Some("Update"),
                );
                notes(&d, &r);
                d.next.replace(Next::Update(Box::new(r)));
            }
            Ok(None) if installed_newer => {
                d.say(
                    &format!("TheaBBS {} is installed", show(&have)),
                    "Close this program and open it again to use it.",
                    Some("Reopen now"),
                );
                d.next.replace(Next::Reopen);
            }
            Ok(None) => d.say(
                "TheaBBS is up to date",
                &format!("{} is the newest version.", show(&have)),
                None,
            ),
        }
    });
}

/// A version as people read it.
fn show(v: &Version) -> String {
    v.to_string()
}

fn notes(d: &Dialog, r: &Release) {
    if r.notes.trim().is_empty() {
        return;
    }
    let section = Section {
        heading: format!("What's new in {}", show(&r.version)),
        version: Some(r.version.clone()),
        unreleased: false,
        body: r.notes.trim().to_string(),
    };
    d.notes.set_markup(&whats_new::markup(&[section]));
    d.scroll.set_visible(true);
}

fn update(d: Rc<Dialog>, r: Release) {
    let version = show(&r.version);
    let total = r.size().max(1);
    d.busy(&format!("Updating to TheaBBS {version}"), "Downloading…");
    let done = Arc::new(AtomicU64::new(0));
    let watch = {
        let (bar, done) = (d.bar.clone(), done.clone());
        glib::timeout_add_local(Duration::from_millis(100), move || {
            let got = done.load(Ordering::Relaxed);
            bar.set_fraction((got as f64 / total as f64).min(1.0));
            bar.set_text(Some(&format!("{} of {}", mb(got), mb(total))));
            glib::ControlFlow::Continue
        })
    };
    glib::spawn_future_local(async move {
        let got = {
            let r = r.clone();
            gio::spawn_blocking(move || crate::download_all(&r, &Installed::now(), &done)).await
        };
        watch.remove();
        let paths = match got {
            Ok(Ok(p)) => p,
            Ok(Err(e)) => return d.failed(&e),
            Err(_) => return d.failed("The download stopped unexpectedly."),
        };
        if d.closed.get() {
            // Closed while downloading: nothing is installed unseen.
            return;
        }
        d.busy(
            &format!("Updating to TheaBBS {version}"),
            "Installing… Your computer asks for your password.",
        );
        // Not to be closed half-way.
        d.window.set_deletable(false);
        d.close.set_visible(false);
        d.bar.set_text(None);
        let bar = d.bar.clone();
        let mut result = install::packagekit(&paths, move |p| match p {
            Some(p) => bar.set_fraction(p),
            None => bar.pulse(),
        })
        .await;
        if matches!(result, Err(Failure::NoPackageKit)) {
            let pulse = {
                let bar = d.bar.clone();
                glib::timeout_add_local(Duration::from_millis(120), move || {
                    bar.pulse();
                    glib::ControlFlow::Continue
                })
            };
            let p = paths.clone();
            result = gio::spawn_blocking(move || install::pkexec(&p))
                .await
                .unwrap_or_else(|_| Err(Failure::Failed("The install stopped unexpectedly.".into())));
            pulse.remove();
        }
        installed(&d, &r, &paths, result);
    });
}

fn installed(d: &Dialog, r: &Release, paths: &[PathBuf], result: Result<(), Failure>) {
    let version = show(&r.version);
    let by_hand = format!(
        "To install it yourself, run this in a terminal:\n\n{}",
        crate::by_hand(paths)
    );
    match result {
        Ok(()) => {
            d.no_notes();
            let mut text = "Close this program and open it again to use it.".to_string();
            if d.board.get() {
                text.push_str(
                    " A board that's open goes on with the old version until you close its window \
                     and open it again.",
                );
            }
            if d.program == "thea-term" {
                text.push_str(" Reopening ends a visit to a board.");
            }
            d.say(
                &format!("TheaBBS {version} is installed"),
                &text,
                Some("Reopen now"),
            );
            d.next.replace(Next::Reopen);
        }
        Err(Failure::Refused(why)) => {
            d.failed(&format!("Nothing was changed. {why}\n\n{by_hand}"));
            d.main.set_label("Try again");
            d.main.set_visible(true);
            d.main.grab_focus();
            d.next.replace(Next::Update(Box::new(r.clone())));
        }
        Err(Failure::Failed(why)) => d.failed(&format!("{why}\n\n{by_hand}")),
        Err(Failure::NoInstaller | Failure::NoPackageKit) => {
            d.no_notes();
            d.say(
                &format!("TheaBBS {version} is downloaded"),
                &format!("This computer has no installer TheaBBS can use. {by_hand}"),
                None,
            );
        }
    }
}

/// Starts this program again, from the newly installed version, and ends
/// this one. The new one gets a systemd scope of its own where it can:
/// started as a child in this one's, it would be ended with it wherever the
/// desktop ran this one as a service.
fn reopen(d: &Dialog) {
    let program = format!("/usr/bin/{}", d.program);
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let scoped = std::process::Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "--"])
        .arg(&program)
        .args(&args)
        .stdin(std::process::Stdio::null())
        .spawn();
    let started = scoped.or_else(|_| std::process::Command::new(&program).args(&args).spawn());
    match started {
        Ok(_) => match d.window.transient_for().and_then(|p| p.application()) {
            Some(app) => app.quit(),
            None => std::process::exit(0),
        },
        Err(e) => d.say(
            "Couldn't reopen",
            &format!("{program}: {e}. Close this program and open it again yourself."),
            None,
        ),
    }
}
