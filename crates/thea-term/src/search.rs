//! The Search window (plan-m5.md 5.6, content.md §7): one box, and what
//! the board found grouped as Files, Forum messages, Documents and
//! Members. Choosing a result opens it in its own window.

use crate::files::{day, size_words};
use crate::gallery;
use crate::gtk_ui::{Here, column, empty, label, pad, row, set_text};
use crate::gtk_ui::{buttons, modal, worded};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_proto::moderation::{MAX_REASON, Reportable};
use thea_proto::search::{Found, MAX_HITS, MAX_WORDS, Results, SearchAsk, SearchNews};

#[derive(Debug, Default)]
pub struct SearchWin {
    words: String,
    results: Option<Results>,
    /// Words asked for and not answered yet.
    asked: Option<String>,
    notice: Option<String>,
    /// The box has had the keyboard once.
    focused: bool,
    pub outbox: Vec<SearchAsk>,
    /// Reports to the admin, with their reasons.
    pub reports: Vec<(Reportable, String)>,
    /// Goes up whenever the results change, for the window to redraw them.
    shown: u64,
    /// The searcher's own handle: their own profile offers no Report or
    /// Write to.
    me: Option<String>,
}

impl SearchWin {
    pub fn new(me: Option<String>) -> SearchWin {
        SearchWin {
            me,
            ..SearchWin::default()
        }
    }

    pub fn news(&mut self, n: SearchNews) {
        match n {
            SearchNews::Results(r) => {
                if self.asked.as_deref() == Some(r.words.as_str()) {
                    self.asked = None;
                }
                self.notice = None;
                // A search run again by the board (a profile hidden or
                // shown) redraws only when something changed.
                if self.results.as_ref() != Some(&*r) {
                    self.results = Some(*r);
                    self.shown += 1;
                }
            }
            SearchNews::Refused(why) => {
                self.asked = None;
                self.notice = Some(why);
            }
        }
    }

    /// Opens a result in its own window.
    fn open(&mut self, found: Found) {
        self.notice = None;
        self.outbox.push(SearchAsk::Open(found));
    }

    fn find(&mut self) {
        let words = self.words.trim().to_string();
        if words.is_empty() {
            return;
        }
        self.asked = Some(words.clone());
        self.outbox.push(SearchAsk::Find { words });
    }
}

// ----- the window (GTK4) -------------------------------------------------------

/// The Search window's widgets.
#[derive(Debug)]
pub struct View {
    words: gtk::Entry,
    notice: gtk::Label,
    busy: gtk::Box,
    results: gtk::Box,
    here: Here<SearchWin>,
    /// The results last drawn.
    drawn: Option<u64>,
}

impl View {
    pub fn new(here: Here<SearchWin>) -> (View, gtk::Widget) {
        let root = column(8);
        pad(&root, 12);
        let top = row(8);
        let words = gtk::Entry::builder()
            .placeholder_text("words to find")
            .max_length(MAX_WORDS as i32)
            .hexpand(true)
            .build();
        {
            let here = here.clone();
            words.connect_changed(move |e| {
                let t = e.text().to_string();
                here.run(|s| s.words = t);
            });
        }
        {
            let here = here.clone();
            words.connect_activate(move |_| here.run(SearchWin::find));
        }
        top.append(&words);
        let go = {
            let here = here.clone();
            crate::gtk_ui::tool(
                "edit-find-symbolic",
                "Search",
                "Or press Enter in the box",
                move || here.run(SearchWin::find),
            )
        };
        top.append(&go);
        root.append(&top);
        let notice = label("", &["error"]);
        notice.set_visible(false);
        root.append(&notice);
        let busy = row(8);
        busy.append(&gtk::Spinner::builder().spinning(true).build());
        busy.append(&label("Searching…", &["dim-label"]));
        busy.set_visible(false);
        root.append(&busy);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let results = column(4);
        root.append(
            &gtk::ScrolledWindow::builder()
                .child(&results)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        words.grab_focus();
        let v = View {
            words,
            notice,
            busy,
            results,
            here,
            drawn: None,
        };
        (v, root.upcast())
    }

    pub fn refresh(&mut self, s: &mut SearchWin) {
        set_text(&self.words, &s.words);
        if !s.focused {
            self.words.grab_focus();
            s.focused = true;
        }
        self.notice.set_text(s.notice.as_deref().unwrap_or(""));
        self.notice.set_visible(s.notice.is_some());
        self.busy.set_visible(s.asked.is_some());
        if self.drawn == Some(s.shown) {
            return;
        }
        self.drawn = Some(s.shown);
        empty(&self.results);
        let Some(r) = &s.results else {
            self.results.append(&label(
                "Files, forum messages, documents and members: all you may see.",
                &["dim-label"],
            ));
            return;
        };
        let total = r.files.len() + r.messages.len() + r.documents.len() + r.members.len();
        if total == 0 {
            self.results.append(&label(
                &format!("Nothing found for \u{201c}{}\u{201d}.", r.words),
                &[],
            ));
            return;
        }
        let out = &self.results;
        let here = &self.here;
        group(out, "Files", r.files.len(), r.more[0], |b| {
            for f in &r.files {
                let line = format!(
                    "{} \u{b7} {} \u{b7} {}",
                    f.library,
                    size_words(f.size),
                    day(f.uploaded)
                );
                hit(b, here, &f.name, &line, &f.about, Found::File(f.id));
            }
        });
        group(out, "Forum messages", r.messages.len(), r.more[1], |b| {
            for m in &r.messages {
                let by = m.author.as_deref().unwrap_or("a former member");
                let line = format!("{} \u{b7} {by} \u{b7} {}", m.forum, day(m.at));
                hit(b, here, &m.topic, &line, &m.snippet, Found::Message(m.id));
            }
        });
        group(out, "Documents", r.documents.len(), r.more[2], |b| {
            for d in &r.documents {
                hit(b, here, &d.title, "", &d.snippet, Found::Document(d.name.clone()));
            }
        });
        group(out, "Members", r.members.len(), r.more[3], |b| {
            for m in &r.members {
                let mut top = m.username.clone();
                if !m.location.is_empty() {
                    top = format!("{top}  from {}", m.location);
                }
                let card = row(12);
                let words = column(2);
                words.set_hexpand(true);
                if let Some(t) = m.picture.as_deref().and_then(gallery::texture) {
                    let p = gtk::Image::from_paintable(Some(&t));
                    p.set_pixel_size(72);
                    p.set_valign(gtk::Align::Start);
                    card.append(&p);
                }
                card.append(&words);
                b.append(&card);
                let b = &words;
                b.append(&label(&top, &["heading"]));
                if m.hidden {
                    b.append(&label(
                        "Hidden from members after reports, until the admin looks at it.",
                        &["error"],
                    ));
                }
                let write = thea_icons::tool(
                    "mail-message-new-symbolic",
                    &format!("Write to {}", m.username),
                    "A private letter, by Mail",
                );
                write.add_css_class("flat");
                {
                    let (here, found) = (here.clone(), Found::Member(m.username.clone()));
                    write.connect_clicked(move |_| {
                        let found = found.clone();
                        here.run(|s| s.open(found));
                    });
                }
                let last = m
                    .last_visit
                    .map_or("never visited".to_string(), |t| format!("last visit {}", day(t)));
                b.append(&label(
                    &format!(
                        "member since {} \u{b7} {} visit{} \u{b7} {last}",
                        day(m.since),
                        m.visits,
                        if m.visits == 1 { "" } else { "s" }
                    ),
                    &["dim-label"],
                ));
                if !m.about.is_empty() {
                    b.append(&label(&m.about, &[]));
                }
                // Each field's name in gray over what the member wrote, so
                // a name and an answer are not read as one sentence (C28).
                for (name, value) in &m.fields {
                    let f = column(0);
                    f.set_margin_top(4);
                    f.append(&label(name, &["dim-label", "caption"]));
                    f.append(&label(value, &[]));
                    b.append(&f);
                }
                let report = thea_icons::tool(
                    "thea-report-symbolic",
                    "Report\u{2026}",
                    "Tell the admin something is wrong with this profile",
                );
                report.add_css_class("flat");
                {
                    let (here, username) = (here.clone(), m.username.clone());
                    report.connect_clicked(move |btn| {
                        ask_reason(&here, &username, btn.root().and_downcast::<gtk::Window>());
                    });
                }
                let mine =
                    s.me.as_deref()
                        .is_some_and(|me| me.to_lowercase() == m.username.to_lowercase());
                if !mine {
                    let acts = row(4);
                    acts.append(&write);
                    if !m.hidden {
                        acts.append(&report);
                    }
                    b.append(&acts);
                }
                b.append(&gap());
            }
        });
    }
}

fn gap() -> gtk::Box {
    let g = row(0);
    g.set_height_request(6);
    g
}

/// A heading with its count, then the results (none: the group is left out).
fn group(out: &gtk::Box, name: &str, n: usize, more: bool, body: impl FnOnce(&gtk::Box)) {
    if n == 0 {
        return;
    }
    let heading = if more {
        format!("{name} (the first {MAX_HITS})")
    } else {
        format!("{name} ({n})")
    };
    let h = label(&heading, &["title-4"]);
    h.set_margin_top(6);
    out.append(&h);
    let b = column(2);
    body(&b);
    out.append(&b);
    if more {
        out.append(&label(
            "There are more: add a word to narrow the search.",
            &["dim-label"],
        ));
    }
}

/// One result: its name as a link, a line about it, and some of its words.
fn hit(out: &gtk::Box, here: &Here<SearchWin>, name: &str, line: &str, words: &str, found: Found) {
    let link = gtk::Button::builder()
        .tooltip_text("Open")
        .halign(gtk::Align::Start)
        .build();
    let l = label(name, &["heading"]);
    l.add_css_class("accent");
    link.set_child(Some(&l));
    link.add_css_class("flat");
    let here = here.clone();
    link.connect_clicked(move |_| {
        let found = found.clone();
        here.run(|s| s.open(found));
    });
    out.append(&link);
    if !line.is_empty() {
        out.append(&label(line, &["dim-label"]));
    }
    if !words.is_empty() {
        out.append(&label(words, &[]));
    }
    out.append(&gap());
}

/// Asks why a profile is reported, then sends the report.
fn ask_reason(here: &Here<SearchWin>, username: &str, parent: Option<gtk::Window>) {
    let body = column(10);
    pad(&body, 16);
    body.append(&label(
        &format!(
            "What is wrong with {username}'s profile? The admin reads this; {username} does not. When enough members report a profile, it is hidden until the admin has looked."
        ),
        &[],
    ));
    let reason = gtk::Entry::builder()
        .placeholder_text("for example: an offensive picture")
        .max_length(MAX_REASON as i32)
        .width_chars(48)
        .build();
    body.append(&reason);
    // Said in words, not only by a red box (T17).
    let need = label("Say why first: the admin reads it.", &["error"]);
    need.set_visible(false);
    body.append(&need);
    {
        let need = need.clone();
        reason.connect_changed(move |e| {
            e.remove_css_class("error");
            need.set_visible(false);
        });
    }
    let shut: std::rc::Rc<std::cell::RefCell<Option<gtk::Window>>> = Default::default();
    let close = {
        let shut = shut.clone();
        move || {
            if let Some(w) = shut.borrow_mut().take() {
                w.destroy();
            }
        }
    };
    let cancel = {
        let close = close.clone();
        worded("window-close-symbolic", "Cancel", "", close)
    };
    let send = {
        let (here, username, reason, close, need, back) = (
            here.clone(),
            username.to_string(),
            reason.clone(),
            close.clone(),
            need.clone(),
            parent.clone(),
        );
        let b = worded("thea-report-symbolic", "Report", "", move || {
            let why = reason.text().trim().to_string();
            if why.is_empty() {
                need.set_visible(true);
                reason.add_css_class("error");
                reason.grab_focus();
                return;
            }
            let what = Reportable::Profile(username.clone());
            here.run(|s| s.reports.push((what, why)));
            close();
            // Search stays in front, so the board's thanks opens over it
            // and closing that leaves Search where it was (T17).
            if let Some(p) = &back {
                p.present();
            }
        });
        b.add_css_class("destructive-action");
        b
    };
    {
        let send = send.clone();
        reason.connect_activate(move |_| {
            send.emit_clicked();
        });
    }
    body.append(&buttons(vec![cancel, send]));
    let w = modal(parent.as_ref(), "Report a profile", &body, close);
    *shut.borrow_mut() = Some(w);
}
