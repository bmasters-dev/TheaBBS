//! The Admin menu's windows (plan-m6.md 6.4, D-64): who's online (send a
//! message, disconnect), the activity log as it grows, what waits for
//! approval, and broadcasts. One window each; the board says which this
//! member may open, and checks again for everything asked.

use crate::files::{day, size_words};
use crate::gallery;
use crate::gtk_ui::{
    Here, OK_ICON, REJECT_ICON, column, empty, label, line, pad, risky_tool, row, set_text, tool,
};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_proto::admin::{
    AdminAsk, AdminNews, AdminPage, ConnectionLine, LOG_KINDS, LogRow, MAX_DAYS, MAX_REASON, MAX_TEXT,
    WaitingFile, WaitingMember,
};
use thea_proto::moderation::{Reportable, ReportedLine};

/// Rows kept in an Activity log window.
const KEEP_ROWS: usize = 2000;
/// The log's day choices.
const SPANS: [u32; 5] = [1, 7, 30, 90, 365];

#[derive(Debug, Default)]
pub struct AdminWin {
    page: Option<AdminPage>,
    who: Vec<ConnectionLine>,
    /// Newest first.
    log: Vec<LogRow>,
    log_more: bool,
    members: Vec<WaitingMember>,
    files: Vec<WaitingFile>,
    reports: Vec<ReportedLine>,
    may: [bool; 2],
    /// What the board said last: (done, words).
    said: Option<(bool, String)>,
    /// Who's online: the message or reason typed.
    words: String,
    /// The log's filter: kind (0: every kind), member, days index.
    kind: u32,
    member: String,
    span: u32,
    /// The broadcast typed.
    broadcast: String,
    pub outbox: Vec<AdminAsk>,
    /// Goes up whenever the lists change, for the window to redraw them.
    shown: u64,
    /// When Who's online last came, for its minutes to go on counting.
    who_at: Option<std::time::Instant>,
}

impl AdminWin {
    /// Whole minutes since Who's online came (0 on the other pages).
    fn who_since(&self) -> u32 {
        match (self.page, self.who_at) {
            (Some(AdminPage::Who), Some(at)) => (at.elapsed().as_secs() / 60) as u32,
            _ => 0,
        }
    }

    pub fn news(&mut self, n: AdminNews) {
        match n {
            AdminNews::Opened(p) => self.page = Some(p),
            AdminNews::Who(list) => {
                self.who = list;
                self.who_at = Some(std::time::Instant::now());
            }
            AdminNews::Log { rows, fresh, more } => {
                if fresh {
                    self.log.clear();
                    self.log_more = more;
                }
                for r in rows {
                    self.log.insert(0, r);
                }
                self.log.truncate(KEEP_ROWS);
            }
            AdminNews::Waiting {
                members,
                files,
                reports,
                may,
            } => {
                self.members = members;
                self.files = files;
                self.reports = reports;
                self.may = may;
            }
            AdminNews::Done(t) => {
                self.said = Some((true, t));
                // What was typed went with it: a message sent is not the
                // next disconnect's reason, nor a reason the next file's.
                if self.page == Some(AdminPage::Broadcast) {
                    self.broadcast.clear();
                } else {
                    self.words.clear();
                }
            }
            AdminNews::Refused(t) => self.said = Some((false, t)),
        }
        self.shown += 1;
    }

    fn ask(&mut self, a: AdminAsk) {
        self.said = None;
        self.outbox.push(a);
    }

    fn message(&mut self, connection: u32) {
        let text = self.words.trim().to_string();
        if text.is_empty() {
            self.said = Some((false, "Type the message in the box first.".into()));
            self.shown += 1;
            return;
        }
        self.ask(AdminAsk::Message { connection, text });
    }

    fn disconnect(&mut self, connection: u32) {
        let reason = self.words.trim().to_string();
        self.ask(AdminAsk::Disconnect { connection, reason });
    }

    fn show_log(&mut self) {
        let kind = (self.kind as usize)
            .checked_sub(1)
            .and_then(|i| LOG_KINDS.get(i))
            .map(|k| (*k).to_string());
        let days = SPANS.get(self.span as usize).copied().unwrap_or(1).min(MAX_DAYS);
        self.ask(AdminAsk::Log {
            kind,
            username: self.member.trim().to_string(),
            days,
        });
    }

    fn send_broadcast(&mut self) {
        let text = self.broadcast.trim().to_string();
        if text.is_empty() {
            self.said = Some((false, "Type the broadcast in the box first.".into()));
            self.shown += 1;
            return;
        }
        self.ask(AdminAsk::Broadcast { text });
    }
}

/// "12-14 15:02" in the member's own time.
fn when(t: i64) -> String {
    jiff::Timestamp::from_second(t)
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn minutes(m: u32) -> String {
    match m {
        0 | 1 => "1 min".into(),
        m if m < 60 => format!("{m} min"),
        m => format!("{}:{:02} h", m / 60, m % 60),
    }
}

// ----- the window (GTK4) -------------------------------------------------------

#[derive(Debug)]
pub struct View {
    here: Here<AdminWin>,
    said: gtk::Label,
    /// Who's online's box, the broadcast's box: the text typed.
    words: Option<gtk::Entry>,
    text: Option<gtk::TextView>,
    list: gtk::Box,
    page: AdminPage,
    /// The lists' turn and the minutes since Who's online came, as drawn.
    drawn: Option<(u64, u32)>,
}

impl View {
    pub fn new(here: Here<AdminWin>, page: AdminPage) -> (View, gtk::Widget) {
        let root = column(8);
        pad(&root, 12);
        // Always there, one line: buttons below don't move when it
        // speaks (the guide test's C3).
        let said = crate::notice::label();
        let list = column(2);
        let mut words = None;
        let mut text = None;
        match page {
            AdminPage::Who => {
                let e = gtk::Entry::builder()
                    .placeholder_text("a message, or the reason for a disconnect (they see it)")
                    .max_length(MAX_TEXT as i32)
                    .hexpand(true)
                    .build();
                let h = here.clone();
                e.connect_changed(move |e| {
                    let t = e.text().to_string();
                    h.run(|s| s.words = t);
                });
                root.append(&e);
                words = Some(e);
            }
            AdminPage::Log => root.append(&log_controls(&here)),
            AdminPage::Waiting => {
                let e = gtk::Entry::builder()
                    .placeholder_text("why, when turning an upload down (the uploader is told)")
                    .max_length(MAX_REASON as i32)
                    .hexpand(true)
                    .build();
                let h = here.clone();
                e.connect_changed(move |e| {
                    let t = e.text().to_string();
                    h.run(|s| s.words = t);
                });
                root.append(&e);
                words = Some(e);
            }
            AdminPage::Broadcast => {
                root.append(&label(
                    "To everyone on now. It shows as a notice from the admin; members who come later do not see it.",
                    &["dim-label"],
                ));
                let t = gtk::TextView::builder()
                    .wrap_mode(gtk::WrapMode::WordChar)
                    .height_request(120)
                    .build();
                t.add_css_class("card");
                {
                    let h = here.clone();
                    t.buffer().connect_changed(move |b| {
                        let s = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
                        h.run(|w| w.broadcast = s);
                    });
                }
                root.append(&t);
                let h = here.clone();
                let send = tool("mail-send-symbolic", "Send to everyone", "", move || {
                    h.run(AdminWin::send_broadcast)
                });
                send.add_css_class("suggested-action");
                send.set_halign(gtk::Align::Start);
                root.append(&send);
                text = Some(t);
            }
        }
        root.append(&said);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        root.append(
            &gtk::ScrolledWindow::builder()
                .child(&list)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let v = View {
            here,
            said,
            words,
            text,
            list,
            page,
            drawn: None,
        };
        (v, root.upcast())
    }

    pub fn refresh(&mut self, s: &mut AdminWin) {
        if let Some(e) = &self.words {
            set_text(e, &s.words);
        }
        if let Some(t) = &self.text {
            let b = t.buffer();
            if b.text(&b.start_iter(), &b.end_iter(), false) != s.broadcast {
                b.set_text(&s.broadcast);
            }
        }
        let said = s.said.as_ref().map(|(ok, t)| (t.clone(), !ok));
        crate::notice::show(&self.said, &said);
        let since = s.who_since();
        if self.drawn == Some((s.shown, since)) {
            return;
        }
        // The list changes under the pointer after an action: a second
        // click of a double one must not land on the next row (C3).
        if self.page == AdminPage::Waiting && self.drawn.is_some() {
            crate::gtk_ui::pause_clicks(&self.list);
        }
        self.drawn = Some((s.shown, since));
        empty(&self.list);
        match self.page {
            AdminPage::Who => self.draw_who(s),
            AdminPage::Log => self.draw_log(s),
            AdminPage::Waiting => self.draw_waiting(s),
            AdminPage::Broadcast => {}
        }
    }

    fn draw_who(&self, s: &AdminWin) {
        let since = s.who_since();
        if s.who.is_empty() {
            self.list.append(&label("Nobody is on.", &["dim-label"]));
        }
        for c in &s.who {
            let r = row(8);
            r.set_margin_top(4);
            r.set_margin_bottom(4);
            let words = column(2);
            words.set_hexpand(true);
            let mut top = format!("{}  {}", c.connection, c.username);
            if c.guest {
                top.push_str(" (a guest)");
            }
            if c.you {
                top.push_str(" (you)");
            }
            words.append(&line(&top, &["heading"]));
            let doing: Vec<&str> = c.doing.iter().map(|k| k.doing()).collect();
            let left = c
                .minutes_left
                .map_or("no limit".to_string(), |m| match m.saturating_sub(since) {
                    0 => "no time left".to_string(),
                    m => format!("{} left", minutes(m)),
                });
            let on = match c.minutes_on.saturating_add(since) {
                0 => "just came".to_string(),
                m => format!("on {}", minutes(m)),
            };
            let mut about = format!(
                "{on} · {left} · at {} · {} · from {}",
                if c.screen.is_empty() { "?" } else { &c.screen },
                doing.join(", "),
                c.address
            );
            if c.busy {
                about.push_str(" · do not disturb");
            }
            words.append(&label(&about, &["dim-label"]));
            r.append(&words);
            if !c.you {
                let connection = c.connection;
                let h = self.here.clone();
                r.append(&tool(
                    "mail-send-symbolic",
                    "Message",
                    "Sends what is typed above",
                    move || h.run(|s| s.message(connection)),
                ));
                let h = self.here.clone();
                let d = tool(
                    "call-stop-symbolic",
                    "Disconnect",
                    "Ends their visit; the reason typed above is shown to them",
                    move || h.run(|s| s.disconnect(connection)),
                );
                d.add_css_class("destructive-action");
                r.append(&d);
            }
            self.list.append(&r);
        }
    }

    fn draw_log(&self, s: &AdminWin) {
        if s.log.is_empty() {
            self.list
                .append(&label("Nothing in the log for that.", &["dim-label"]));
            return;
        }
        let grid = gtk::Grid::builder().column_spacing(12).row_spacing(2).build();
        for (i, r) in s.log.iter().enumerate() {
            let i = i32::try_from(i).unwrap_or(i32::MAX);
            let cells = [
                line(&when(r.at), &["monospace", "dim-label"]),
                line(&r.kind.replace('_', " "), &[]),
                line(&r.who, &[]),
                label(&r.text, &[]),
            ];
            for (c, l) in cells.into_iter().enumerate() {
                l.set_valign(gtk::Align::Start);
                grid.attach(&l, c as i32, i, 1, 1);
            }
        }
        self.list.append(&grid);
        if s.log_more {
            self.list.append(&label(
                "Older entries are not shown: choose fewer days, a kind or a member.",
                &["dim-label"],
            ));
        }
    }

    fn draw_waiting(&self, s: &AdminWin) {
        if s.may[0] {
            self.list.append(&label("New members", &["title-4"]));
            if s.members.is_empty() {
                self.list.append(&label("Nobody is waiting.", &["dim-label"]));
            }
            for m in &s.members {
                let r = row(8);
                // Who they say they are, when and where from (C6).
                let words = column(2);
                words.set_hexpand(true);
                let mut top = m.username.clone();
                if !m.real_name.is_empty() {
                    top = format!("{top}  ({})", m.real_name);
                }
                words.append(&line(&top, &["heading"]));
                let mut facts = Vec::new();
                if m.joined > 0 {
                    facts.push(format!("joined {}", when(m.joined)));
                }
                if !m.address.is_empty() {
                    facts.push(format!("from {}", m.address));
                }
                if !facts.is_empty() {
                    words.append(&line(&facts.join(" \u{b7} "), &["dim-label"]));
                }
                r.append(&words);
                let (h, who) = (self.here.clone(), m.username.clone());
                let ok = tool(OK_ICON, "Approve", "", move || {
                    let username = who.clone();
                    h.run(|s| s.ask(AdminAsk::Approve { username }))
                });
                ok.add_css_class("suggested-action");
                r.append(&ok);
                let (h, who) = (self.here.clone(), m.username.clone());
                let away = risky_tool(
                    REJECT_ICON,
                    "Turn away",
                    "Removes the account",
                    format!(
                        "Turn {} away? The account is removed, and the username held for a while.",
                        m.username
                    ),
                    "Turn away",
                    move || {
                        let username = who.clone();
                        h.run(|s| s.ask(AdminAsk::TurnAway { username }))
                    },
                );
                r.append(&away);
                self.list.append(&r);
            }
        }
        if s.may[1] {
            let h = label("Uploads", &["title-4"]);
            h.set_margin_top(10);
            self.list.append(&h);
            if s.files.is_empty() {
                self.list
                    .append(&label("No uploads are waiting.", &["dim-label"]));
            }
            for f in &s.files {
                let r = row(8);
                let words = column(2);
                words.set_hexpand(true);
                words.append(&line(&f.name, &["heading"]));
                if !f.title.is_empty() && f.title != f.name {
                    words.append(&label(&f.title, &[]));
                }
                words.append(&label(
                    &format!(
                        "{} · by {} · {} · {}",
                        f.library,
                        f.uploader.as_deref().unwrap_or("a former member"),
                        size_words(f.size),
                        day(f.uploaded)
                    ),
                    &["dim-label"],
                ));
                r.append(&words);
                let (h, file) = (self.here.clone(), f.id);
                let open = tool(
                    "document-open-symbolic",
                    "Open",
                    "In a Files window, to look at it or download it",
                    move || h.run(|s| s.ask(AdminAsk::OpenFile { file })),
                );
                r.append(&open);
                let h = self.here.clone();
                let ok = tool(OK_ICON, "Approve", "", move || {
                    h.run(|s| {
                        s.ask(AdminAsk::File {
                            file,
                            approve: true,
                            reason: String::new(),
                        })
                    })
                });
                ok.add_css_class("suggested-action");
                r.append(&ok);
                let h = self.here.clone();
                r.append(&risky_tool(
                    REJECT_ICON,
                    "Turn down",
                    "With the reason typed above",
                    format!(
                        "Turn down {}? The file is deleted, and its uploader told.",
                        f.name
                    ),
                    "Turn down",
                    move || {
                        h.run(|s| {
                            let reason = s.words.trim().to_string();
                            s.ask(AdminAsk::File {
                                file,
                                approve: false,
                                reason,
                            })
                        })
                    },
                ));
                // The buttons keep their height beside the three lines.
                let mut c = r.first_child();
                while let Some(w) = c {
                    if w.is::<gtk::Button>() {
                        w.set_valign(gtk::Align::Center);
                    }
                    c = w.next_sibling();
                }
                self.list.append(&r);
            }
        }
        if s.may[0] {
            self.draw_reports(s);
        }
    }

    /// What members reported, each with its reasons and what to do.
    fn draw_reports(&self, s: &AdminWin) {
        let h = label("Reported", &["title-4"]);
        h.set_margin_top(10);
        self.list.append(&h);
        if s.reports.is_empty() {
            self.list.append(&label("Nothing is reported.", &["dim-label"]));
        }
        for r in &s.reports {
            let Reportable::Profile(username) = &r.what;
            let card = row(10);
            card.set_margin_bottom(8);
            if let Some(t) = r.picture.as_deref().and_then(gallery::texture) {
                let p = gtk::Image::from_paintable(Some(&t));
                p.set_pixel_size(64);
                p.set_valign(gtk::Align::Start);
                card.append(&p);
            }
            let words = column(2);
            words.set_hexpand(true);
            let mut title = format!("{username}'s profile");
            if r.hidden {
                title.push_str(if r.reports.is_empty() {
                    " \u{b7} hidden by the admin"
                } else {
                    " \u{b7} hidden from members"
                });
            }
            words.append(&line(&title, &["heading"]));
            if !r.words.is_empty() {
                words.append(&label(&r.words, &[]));
            }
            for (by, why, at) in &r.reports {
                words.append(&label(&format!("{by}, {}: {why}", when(*at)), &["dim-label"]));
            }
            card.append(&words);
            let acts = row(4);
            acts.set_valign(gtk::Align::Start);
            let act = |icon: &str, text: &str, tip: &str, ask: AdminAsk| {
                let h = self.here.clone();
                tool(icon, text, tip, move || {
                    let ask = ask.clone();
                    h.run(|s| s.ask(ask))
                })
            };
            let fine = act(
                OK_ICON,
                "Looks fine",
                "Clears the reports and shows the profile again",
                AdminAsk::LooksFine(r.what.clone()),
            );
            fine.add_css_class("suggested-action");
            acts.append(&fine);
            // Every button is always there, grayed when it does not
            // apply, so none moves into another's place (C3).
            let hide = act(
                "thea-hide-symbolic",
                "Hide it",
                "Hidden from members until you say it looks fine",
                AdminAsk::Hide(r.what.clone()),
            );
            hide.set_sensitive(!r.hidden);
            acts.append(&hide);
            let risky = |icon: &str, text: &str, tip: &str, question: String, ask: AdminAsk| {
                let h = self.here.clone();
                risky_tool(icon, text, tip, question, text, move || {
                    let ask = ask.clone();
                    h.run(|s| s.ask(ask))
                })
            };
            let picture = risky(
                "thea-remove-picture-symbolic",
                "Remove the picture",
                "",
                format!("Remove {username}'s picture? It can't be brought back."),
                AdminAsk::RemovePicture {
                    username: username.clone(),
                },
            );
            picture.set_sensitive(r.picture.is_some());
            acts.append(&picture);
            {
                let clear = risky(
                    "edit-clear-symbolic",
                    "Clear what they wrote",
                    "Where they are, their line and their fields",
                    format!(
                        "Clear what {username} wrote about themselves: where they are, their line and every field, the ones only you see too? It can't be brought back."
                    ),
                    AdminAsk::ClearWords {
                        username: username.clone(),
                    },
                );
                clear.set_sensitive(!r.words.is_empty());
                acts.append(&clear);
            }
            card.append(&acts);
            self.list.append(&card);
        }
    }
}

/// The Activity log's filter: kind, member, days, and Show.
fn log_controls(here: &Here<AdminWin>) -> gtk::Box {
    let r = row(8);
    let mut kinds = vec!["every kind".to_string()];
    kinds.extend(LOG_KINDS.iter().map(|k| k.replace('_', " ")));
    let refs: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let kind = gtk::DropDown::from_strings(&refs);
    {
        let h = here.clone();
        kind.connect_selected_notify(move |d| {
            let i = d.selected();
            h.run(|s| s.kind = i);
        });
    }
    let member = gtk::Entry::builder()
        .placeholder_text("every member")
        .width_chars(14)
        .build();
    {
        let h = here.clone();
        member.connect_changed(move |e| {
            let t = e.text().to_string();
            h.run(|s| s.member = t);
        });
        let h = here.clone();
        member.connect_activate(move |_| h.run(AdminWin::show_log));
    }
    let days = gtk::DropDown::from_strings(&[
        "the last day",
        "the last 7 days",
        "the last 30 days",
        "the last 90 days",
        "the last year",
    ]);
    {
        let h = here.clone();
        days.connect_selected_notify(move |d| {
            let i = d.selected();
            h.run(|s| s.span = i);
        });
    }
    let h = here.clone();
    let show = tool(
        "edit-find-symbolic",
        "Show",
        "Shows the entries that match",
        move || h.run(AdminWin::show_log),
    );
    show.add_css_class("suggested-action");
    r.append(&kind);
    r.append(&member);
    r.append(&days);
    r.append(&show);
    r.append(&label(
        "New entries appear at the top as they happen.",
        &["dim-label"],
    ));
    r
}

impl AdminWin {
    /// Which window this is, once the board said.
    pub fn page(&self) -> Option<AdminPage> {
        self.page
    }
}
