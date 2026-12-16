//! The Board page: the settings kept in the database, then every setting
//! of `thea-server.toml`, built from the file with its comments as help.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_conf::board_settings::{self as bs, Expired};
use thea_conf::settings::Kind;
use thea_server::join::JoinMode;
use thea_server::twostep::Required;

pub fn build(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Board",
        "These take effect at once, on a running board too. The settings file below is read when the board starts.",
    );
    let Some(cur) = state.borrow().board.as_ref().map(bs::current) else {
        return scroll.upcast();
    };

    let join = ui::section(&content, "Joining and connecting");
    switch_row(
        state,
        &join,
        "Walled garden",
        "On: only you make accounts (no joining, invitations or guests, whatever the settings below say), and the board never connects out to anything, updates included.",
        cur.walled_garden,
        bs::set_walled_garden,
    );
    let modes: Vec<&str> = JoinMode::ALL.iter().map(|m| m.word()).collect();
    let pick = gtk::DropDown::from_strings(&modes);
    pick.set_selected(JoinMode::ALL.iter().position(|m| *m == cur.join).unwrap_or(0) as u32);
    {
        let state = state.clone();
        pick.connect_selected_notify(move |d| {
            if let Some(m) = JoinMode::ALL.get(d.selected() as usize) {
                change(&state, |b| bs::set_join(b, *m));
            }
        });
    }
    ui::row(
        &join,
        "How people join",
        "open: at once · approval: after you approve them · invite: with an invitation code · closed: not at all",
        &pick,
    );
    switch_row(
        state,
        &join,
        "Guests",
        "Visitors without an account, on the guest template.",
        cur.guests,
        bs::set_guests,
    );
    switch_row(
        state,
        &join,
        "Hide locked tiles",
        "Off: tiles a member may not use are grayed out. On: they are hidden.",
        cur.hide_locked,
        bs::set_hide_locked,
    );
    let steps = [Required::None, Required::Admins, Required::Everyone];
    let pick = gtk::DropDown::from_strings(&["up to each member", "admins must", "everyone must"]);
    pick.set_selected(steps.iter().position(|r| *r == cur.two_step).unwrap_or(0) as u32);
    {
        let state = state.clone();
        pick.connect_selected_notify(move |d| {
            if let Some(r) = steps.get(d.selected() as usize) {
                change(&state, |b| bs::set_two_step(b, *r));
            }
        });
    }
    ui::row(
        &join,
        "Two-step sign-in",
        "Who must use a code from an authenticator app as well as a password.",
        &pick,
    );
    let pick = gtk::DropDown::from_strings(&["this computer and the local network", "the internet too"]);
    pick.set_selected(if cur.local_only { 0 } else { 1 });
    {
        let state = state.clone();
        pick.connect_selected_notify(move |d| {
            let local = d.selected() == 0;
            change(&state, |b| bs::set_local_only(b, local));
        });
    }
    ui::row(
        &join,
        "Who may connect",
        "Keep it local while you test the board at home.",
        &pick,
    );
    let reserved = ui::entry(&cur.reserved.join(", "), "admin, admin", 32);
    {
        let state = state.clone();
        ui::on_commit(&reserved, move |e| {
            let text = e.text().to_string();
            change(&state, |b| bs::set_reserved(b, &text));
        });
    }
    ui::row(
        &join,
        "Reserved usernames",
        "Usernames nobody may join as, comma separated.",
        &reserved,
    );

    let invitations = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&invitations);
    fill_invites(state, &invitations, None);

    let uploads = ui::section(&content, "Uploads");
    switch_row(
        state,
        &uploads,
        "Keep the camera's notes",
        "Off (usual): members' terminals leave the notes a camera or phone writes into a photo, such as where it was taken, out of uploads, unless a member keeps them. On: uploads keep them, and members are warned before sending a photo that has them.",
        cur.keep_camera_notes,
        bs::set_keep_camera_notes,
    );

    let time = ui::section(&content, "Time");
    let zone = ui::entry(cur.time_zone.as_deref().unwrap_or(""), "the server's", 22);
    {
        let state = state.clone();
        ui::on_commit(&zone, move |e| {
            let text = e.text().to_string();
            change(&state, |b| bs::set_time_zone(b, &text));
        });
    }
    ui::row(
        &time,
        "Time zone",
        "Days, weeks and months of allowances start by it. A name such as America/Chicago; empty for the server's.",
        &zone,
    );
    let chat_hours = ui::entry(&cur.chat_hours.to_string(), "always", 14);
    {
        let state = state.clone();
        ui::on_commit(&chat_hours, move |e| {
            let text = e.text().to_string();
            change(&state, |b| bs::set_chat_hours(b, &text));
        });
    }
    ui::row(
        &time,
        "Chat hours",
        "When “Ask the admin to chat” reaches you: always, never, or 18:00-23:00.",
        &chat_hours,
    );
    let templates = state
        .borrow()
        .board
        .as_ref()
        .map(thea_conf::members::templates)
        .unwrap_or_default();
    let mut choices = vec![
        "carry on as they are".to_string(),
        "refuse at sign-in".to_string(),
    ];
    choices.extend(templates.iter().map(|t| format!("put on {t}")));
    let refs: Vec<&str> = choices.iter().map(String::as_str).collect();
    let pick = gtk::DropDown::from_strings(&refs);
    pick.set_selected(match &cur.expired {
        Expired::Keep => 0,
        Expired::Refuse => 1,
        Expired::Template(t) => templates.iter().position(|x| x == t).map_or(0, |n| n as u32 + 2),
    });
    {
        let state = state.clone();
        pick.connect_selected_notify(move |d| {
            let what = match d.selected() {
                0 => Expired::Keep,
                1 => Expired::Refuse,
                n => match templates.get(n as usize - 2) {
                    Some(t) => Expired::Template(t.clone()),
                    None => return,
                },
            };
            change(&state, |b| bs::set_expired(b, &what));
        });
    }
    ui::row(
        &time,
        "Accounts past their last day",
        "Set a member's last day on the Members page.",
        &pick,
    );

    settings_file(state, &content);
    scroll.upcast()
}

/// Runs a change on the open board and says how it went.
fn change(state: &Shared, f: impl FnOnce(&thea_conf::board::Board) -> Result<String, String>) {
    let s = state.borrow();
    let Some(b) = s.board.as_ref() else { return };
    let r = f(b);
    s.say(r);
}

fn switch_row(
    state: &Shared,
    rows: &gtk::Box,
    name: &str,
    help: &str,
    on: bool,
    set: fn(&thea_conf::board::Board, bool) -> Result<String, String>,
) {
    let s = gtk::Switch::new();
    s.set_active(on);
    let state = state.clone();
    s.connect_active_notify(move |s| {
        let on = s.is_active();
        change(&state, |b| set(b, on));
    });
    ui::row(rows, name, help, &s);
}

/// Every setting of `thea-server.toml`, section by section.
fn settings_file(state: &Shared, content: &gtk::Box) {
    let Some(entries) = state.borrow().board.as_ref().map(|b| b.settings.entries()) else {
        return;
    };
    let path = state
        .borrow()
        .board
        .as_ref()
        .map(|b| b.settings.path().display().to_string())
        .unwrap_or_default();
    let note = gtk::Label::new(Some(&format!(
        "The settings file, {path}. A change is checked the way the board checks the file, saved with your comments kept, and used the next time the board starts."
    )));
    note.set_xalign(0.0);
    note.set_wrap(true);
    note.add_css_class("dim-label");
    content.append(&note);
    let mut section = String::new();
    let mut rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for e in entries {
        if e.section != section {
            section = e.section.clone();
            rows = ui::section(content, &format!("[{section}]"));
        }
        let control = control_for(state, &e);
        ui::row(&rows, &e.key, &e.help, &control);
    }
}

/// The control for one setting, saving each change.
fn control_for(state: &Shared, e: &thea_conf::settings::Entry) -> gtk::Widget {
    if !e.editable {
        let text = match &e.value {
            Kind::Text(t) => t.clone(),
            Kind::Number(n) => n.to_string(),
            Kind::Switch(b) => b.to_string(),
            Kind::List(l) => l.join(", "),
        };
        let l = gtk::Label::new(Some(&text));
        l.set_selectable(true);
        l.add_css_class("dim-label");
        return l.upcast();
    }
    let (section, key) = (e.section.clone(), e.key.clone());
    let save = {
        let state = state.clone();
        move |value: Kind| -> bool {
            let mut s = state.borrow_mut();
            let Some(b) = s.board.as_mut() else { return false };
            let r = b.settings.set(&section, &key, &value);
            let ok = r.is_ok();
            if ok {
                b.note(
                    thea_server::activity::Kind::Setting,
                    None,
                    format!("changed {section}.{key} in the settings file"),
                );
            }
            let mut said =
                r.map(|()| format!("Saved {section}.{key}. The board uses it from its next start."));
            // A home screen that isn't there is said at once (the guide test's A5).
            if ok
                && (section.as_str(), key.as_str()) == ("server", "home")
                && let Ok(config) = b.settings.config()
                && let Some(p) = thea_server::screen_check::setup_problems(&config)
                    .into_iter()
                    .next()
            {
                said = Err(format!("Saved {section}.{key}, but {p}."));
            }
            s.say(said);
            ok
        }
    };
    match &e.value {
        Kind::Switch(on) => {
            let s = gtk::Switch::new();
            s.set_active(*on);
            s.connect_active_notify(move |s| {
                if !save(Kind::Switch(s.is_active())) {
                    s.set_active(!s.is_active());
                }
            });
            s.upcast()
        }
        Kind::Number(n) => {
            // A box of its own, not a spin button: that turned "abc" and -7
            // into 0 and a huge number into its top, each "Saved" (the
            // guide test's A21). What is typed is checked as the board
            // checks the file.
            let entry = ui::entry(&n.to_string(), "", 10);
            let last = std::rc::Rc::new(std::cell::Cell::new(*n));
            let (state, key) = (state.clone(), e.key.clone());
            ui::on_commit(&entry, move |en| {
                let text = en.text();
                match text.trim().parse::<i64>() {
                    Ok(v) if v == last.get() => {}
                    Ok(v) => {
                        if save(Kind::Number(v)) {
                            last.set(v);
                        } else {
                            en.set_text(&last.get().to_string());
                        }
                    }
                    Err(_) => {
                        state.borrow().say(Err(format!(
                            "not saved: {key} is a whole number, such as {}",
                            last.get()
                        )));
                        en.set_text(&last.get().to_string());
                    }
                }
            });
            entry.upcast()
        }
        Kind::Text(t) => {
            let entry = ui::entry(t, "", 26);
            ui::on_commit(&entry, move |e| {
                save(Kind::Text(e.text().to_string()));
            });
            entry.upcast()
        }
        Kind::List(items) => {
            let entry = ui::entry(&items.join(", "), "none", 26);
            ui::on_commit(&entry, move |e| {
                let list = e
                    .text()
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                save(Kind::List(list));
            });
            entry.upcast()
        }
    }
}

/// The Invitations section, made again after each change; `code` is a
/// new code to show, with its number: it stays while this page is open,
/// until that invitation is revoked (C18).
fn fill_invites(state: &Shared, holder: &gtk::Box, code: Option<(i64, String)>) {
    while let Some(c) = holder.first_child() {
        holder.remove(&c);
    }
    let rows = ui::section(holder, "Invitations");
    let list = ui::read(state, bs::invites).unwrap_or_default();
    let now = thea_store::now();
    let code = code.filter(|(id, _)| list.iter().any(|i| i.id == *id));
    // Make one comes first: what is listed below can change without
    // moving its button (the guide test's C3).
    let make = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let uses = gtk::SpinButton::with_range(1.0, 1000.0, 1.0);
    uses.set_value(1.0);
    let days = gtk::SpinButton::with_range(0.0, 3650.0, 1.0);
    days.set_value(14.0);
    days.set_tooltip_text(Some("0: no end date"));
    make.append(&gtk::Label::new(Some("joins")));
    make.append(&uses);
    make.append(&gtk::Label::new(Some("days")));
    make.append(&days);
    let button = thea_icons::tool(
        "contact-new-symbolic",
        "Make one",
        "A new invitation code, good for this many joins and days",
    );
    make.append(&button);
    {
        let (st, h) = (state.clone(), holder.clone());
        button.connect_clicked(move |_| {
            #[expect(clippy::cast_possible_truncation, reason = "whole numbers in range")]
            let (n, d) = (uses.value() as i64, days.value() as i64);
            let d = (d > 0).then_some(d);
            if let Some(code) = ui::read(&st, |b| bs::make_invite(b, n, d)) {
                // The newest is the one just made.
                let id = ui::read(&st, bs::invites).and_then(|l| l.iter().map(|i| i.id).max());
                st.borrow()
                    .say(Ok(format!("Made invitation #{}.", id.unwrap_or_default())));
                fill_invites(&st, &h, id.map(|id| (id, code)));
            }
        });
    }
    ui::row(
        &rows,
        "Make an invitation",
        "For the invite way of joining: good for this many joins, for this many days (0: no end date).",
        &make,
    );
    if let Some((id, code)) = &code {
        let shown = gtk::Label::new(Some(code));
        shown.set_selectable(true);
        shown.add_css_class("title-3");
        shown.add_css_class("monospace");
        ui::row(
            &rows,
            &format!("The new code, #{id}"),
            "Give it to whoever you invite. It is shown only until you leave this page; capitals or small letters both work.",
            &shown,
        );
    }
    for i in &list {
        let revoke = thea_icons::tool(
            "action-unavailable-symbolic",
            "Revoke",
            "Its code stops working at once. Asks first.",
        );
        let (st, h, id, code) = (state.clone(), holder.clone(), i.id, code.clone());
        revoke.connect_clicked(move |_| {
            let (st2, h, code) = (st.clone(), h.clone(), code.clone());
            ui::confirm(
                &st,
                &format!("Revoke invitation #{id}?"),
                "Its code stops working at once. This cannot be undone.",
                "Revoke",
                move |yes| {
                    if yes && ui::change(&st2, |b| bs::revoke_invite(b, id)) {
                        fill_invites(&st2, &h, code);
                    }
                },
            );
        });
        ui::row(&rows, &format!("#{}", i.id), &bs::invite_words(i, now), &revoke);
    }
}
