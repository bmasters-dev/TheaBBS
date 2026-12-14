//! The Search window (plan-m5.md 5.6, content.md §7): one box, and what
//! the board found grouped as Files, Forum messages, Documents and
//! Members. Choosing a result opens it in its own window.

use crate::files::{day, size_words};
use crate::gtk_ui::{Here, column, empty, label, pad, row, set_text};
use gtk::prelude::*;
use gtk4 as gtk;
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
    /// Goes up whenever the results change, for the window to redraw them.
    shown: u64,
}

impl SearchWin {
    pub fn news(&mut self, n: SearchNews) {
        match n {
            SearchNews::Results(r) => {
                if self.asked.as_deref() == Some(r.words.as_str()) {
                    self.asked = None;
                }
                self.notice = None;
                self.results = Some(*r);
                self.shown += 1;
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
            crate::gtk_ui::button("Search", "", move || here.run(SearchWin::find))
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
                let line = format!("{} \u{b7} {by} \u{b7} {}", m.conference, day(m.at));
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
                let mut top = m.handle.clone();
                if !m.location.is_empty() {
                    top = format!("{top}  from {}", m.location);
                }
                b.append(&label(&top, &["heading"]));
                let write = gtk::Button::with_label(&format!("Write to {}", m.handle));
                write.add_css_class("flat");
                write.set_halign(gtk::Align::Start);
                {
                    let (here, found) = (here.clone(), Found::Member(m.handle.clone()));
                    write.connect_clicked(move |_| {
                        let found = found.clone();
                        here.run(|s| s.open(found));
                    });
                }
                let last = m
                    .last_call
                    .map_or("never called".to_string(), |t| format!("last call {}", day(t)));
                b.append(&label(
                    &format!(
                        "member since {} \u{b7} {} call{} \u{b7} {last}",
                        day(m.since),
                        m.calls,
                        if m.calls == 1 { "" } else { "s" }
                    ),
                    &["dim-label"],
                ));
                if !m.about.is_empty() {
                    b.append(&label(&m.about, &[]));
                }
                for (name, value) in &m.fields {
                    let shown = if value.contains('\n') {
                        format!("{name}:\n{value}")
                    } else {
                        format!("{name}: {value}")
                    };
                    b.append(&label(&shown, &[]));
                }
                b.append(&write);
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
