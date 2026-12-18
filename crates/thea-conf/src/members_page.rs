//! The Members page: a searchable list, and the chosen member in full
//! with what the admin can do to the account.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::rc::Rc;
use thea_conf::board::Board;
use thea_conf::members;

pub fn build(state: &Shared) -> gtk::Widget {
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Find a member"));
    search.set_margin_start(12);
    search.set_margin_end(12);
    search.set_margin_top(12);
    search.set_margin_bottom(6);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    let list_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&list)
        .build();
    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.set_width_request(280);
    left.append(&search);
    left.append(&list_scroll);
    let fields = thea_icons::tool(
        "thea-profile-fields-symbolic",
        "Profile fields…",
        "What members fill in about themselves, and who sees it",
    );
    let reported = thea_icons::tool(
        "thea-report-symbolic",
        "Reports…",
        "Profiles members reported to you",
    );
    let under = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    under.set_margin_start(12);
    under.set_margin_end(12);
    under.set_margin_top(6);
    under.set_margin_bottom(12);
    let starter = thea_icons::tool(
        "user-bookmarks-symbolic",
        "Starter bookmarks…",
        "The bookmarks each new member begins with",
    );
    under.append(&fields);
    under.append(&reported);
    under.append(&starter);
    left.append(&under);

    let detail = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .build();
    detail.set_child(Some(&ui::placeholder("Members", "Choose a member on the left.")));

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&left);
    body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    body.append(&detail);
    {
        let (state, detail, list) = (state.clone(), detail.clone(), list.clone());
        fields.connect_clicked(move |_| {
            list.unselect_all();
            crate::profile_fields_page::show(&state, &detail, None);
        });
    }
    {
        let (state, detail, list) = (state.clone(), detail.clone(), list.clone());
        reported.connect_clicked(move |_| {
            list.unselect_all();
            crate::reports_page::show(&state, &detail);
        });
    }
    {
        let (state, detail, list) = (state.clone(), detail.clone(), list.clone());
        starter.connect_clicked(move |_| {
            list.unselect_all();
            crate::starter_bookmarks_page::show(&state, &detail);
        });
    }

    let ids: Rc<RefCell<Vec<i64>>> = Rc::default();
    let refill = {
        let (state, list, ids, search) = (state.clone(), list.clone(), ids.clone(), search.clone());
        let f: Refill =
            Rc::new(move |keep: Option<i64>| fill_list(&state, &list, &ids, &search.text(), keep));
        f
    };
    refill(None);
    {
        let refill = refill.clone();
        search.connect_search_changed(move |_| {
            refill(None);
        });
    }
    {
        let (state, ids, detail) = (state.clone(), ids.clone(), detail.clone());
        let refill = refill.clone();
        list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let Some(id) = usize::try_from(row.index())
                .ok()
                .and_then(|i| ids.borrow().get(i).copied())
            else {
                return;
            };
            show(&state, &detail, id, refill.clone());
        });
    }
    body.upcast()
}

/// Refreshes the list, keeping a member selected; whether they still are.
type Refill = Rc<dyn Fn(Option<i64>) -> bool>;

/// Lists the members matching `search`, selecting `keep` again if it is
/// among them (which shows it); whether it was.
fn fill_list(
    state: &Shared,
    list: &gtk::ListBox,
    ids: &Rc<RefCell<Vec<i64>>>,
    search: &str,
    keep: Option<i64>,
) -> bool {
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }
    ids.borrow_mut().clear();
    let s = state.borrow();
    let Some(b) = s.board.as_ref() else { return false };
    let found = match members::list(b, search) {
        Ok(f) => f,
        Err(e) => {
            s.say(Err(e));
            return false;
        }
    };
    drop(s);
    for m in found {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
        row.set_margin_start(12);
        row.set_margin_end(12);
        row.set_margin_top(8);
        row.set_margin_bottom(8);
        let name = gtk::Label::new(Some(&m.username));
        name.set_xalign(0.0);
        let mut about = m.template.clone().unwrap_or_else(|| "no template".into());
        if !m.approved {
            about += " · waiting for approval";
        }
        let small = gtk::Label::new(Some(&about));
        small.set_xalign(0.0);
        small.add_css_class("dim-label");
        small.add_css_class("caption");
        row.append(&name);
        row.append(&small);
        list.append(&row);
        ids.borrow_mut().push(m.id);
    }
    let at = keep.and_then(|k| ids.borrow().iter().position(|&i| i == k));
    let row = at
        .and_then(|i| i32::try_from(i).ok())
        .and_then(|i| list.row_at_index(i));
    list.select_row(row.as_ref());
    // Focus would otherwise fall to the first label of the rebuilt pane.
    if let Some(r) = &row {
        r.grab_focus();
    }
    row.is_some()
}

/// Shows one member in the right-hand pane.
fn show(state: &Shared, pane: &gtk::ScrolledWindow, id: i64, refill: Refill) {
    let s = state.borrow();
    let Some(b) = s.board.as_ref() else { return };
    let d = match members::detail(b, id) {
        Ok(d) => d,
        Err(e) => return s.say(Err(e)),
    };
    let u = &d.user;
    let (_, content) = ui::page(&u.username, u.real_name.as_deref().unwrap_or(""));
    let facts = ui::section(&content, "Account");
    let fact = |rows: &gtk::Box, name: &str, value: &str| {
        let l = gtk::Label::new(Some(value));
        l.set_selectable(true);
        ui::row(rows, name, "", &l);
    };
    fact(&facts, "Approved", if u.approved { "yes" } else { "no, waiting" });
    fact(&facts, "Template", u.template.as_deref().unwrap_or("none"));
    fact(
        &facts,
        "Flags",
        &if u.flags.is_empty() {
            "none".into()
        } else {
            u.flags.join(", ")
        },
    );
    fact(
        &facts,
        "Their own flags",
        &if d.own_flags.is_empty() {
            "none".into()
        } else {
            d.own_flags.join(", ")
        },
    );
    fact(&facts, "Visits", &u.visits.to_string());
    fact(&facts, "Last visit", d.last_visit.as_deref().unwrap_or("never"));
    fact(&facts, "Credits", &d.credits.to_string());
    fact(&facts, "Two-step sign-in", if u.two_step { "on" } else { "off" });
    fact(
        &facts,
        "Last day",
        d.expires
            .as_deref()
            .unwrap_or("none: the account does not expire"),
    );

    if let Ok(answers) = thea_conf::profile_fields::answers(b, id) {
        let about = ui::section(&content, "About them");
        if let Ok(Some(bytes)) = thea_conf::reports::picture(b, id)
            && let Some(p) = crate::reports_page::picture(&bytes, 96)
        {
            let r = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            r.append(&p);
            let remove = thea_icons::tool(
                "thea-remove-picture-symbolic",
                "Remove",
                "Remove their picture. Asks first.",
            );
            remove.set_valign(gtk::Align::Center);
            let (state, pane, refill) = (state.clone(), pane.clone(), refill.clone());
            remove.connect_clicked(move |_| {
                let (state2, pane, refill) = (state.clone(), pane.clone(), refill.clone());
                ui::confirm(
                    &state,
                    "Remove their picture?",
                    "This cannot be undone.",
                    "Remove",
                    move |yes| {
                        if yes && ui::change(&state2, |b| thea_conf::reports::remove_picture(b, id)) {
                            show(&state2, &pane, id, refill.clone());
                        }
                    },
                );
            });
            r.append(&remove);
            ui::row(&about, "Picture", "", &r);
        }
        if thea_conf::reports::is_hidden(b, id).unwrap_or(false) {
            let fine = thea_icons::tool(
                "object-select-symbolic",
                "Looks fine",
                "Show their picture and what they wrote to members again",
            );
            let (state, pane, refill) = (state.clone(), pane.clone(), refill.clone());
            fine.connect_clicked(move |_| {
                if ui::change(&state, |b| thea_conf::reports::fine(b, id)) {
                    show(&state, &pane, id, refill.clone());
                }
            });
            ui::row(
                &about,
                "Hidden",
                "Members do not see their picture or what they wrote until you say it looks fine.",
                &fine,
            );
        }
        for (name, answer, admin_only) in answers {
            let l = gtk::Label::new(Some(if answer.is_empty() { "not said" } else { &answer }));
            l.set_selectable(true);
            l.set_wrap(true);
            l.set_max_width_chars(50);
            if answer.is_empty() {
                l.add_css_class("dim-label");
            }
            ui::row(
                &about,
                &name,
                if admin_only { "only the admin sees it" } else { "" },
                &l,
            );
        }
    }

    let allow = ui::section(&content, "Allowances");
    if d.allowances.is_empty() {
        fact(&allow, "Everything", "without limit");
    }
    for a in &d.allowances {
        let value = match &a.used {
            Some((used, left)) => format!("{} allowed · {used} used · {left} left", a.allowed),
            None => format!("{} allowed", a.allowed),
        };
        let name = thea_server::amounts::name(&a.resource, &a.period);
        fact(&allow, &name, &value);
    }

    let acts = ui::section(&content, "Change");
    let redo: Rc<dyn Fn(Result<String, String>)> = {
        let (state, pane) = (state.clone(), pane.clone());
        let refill = refill.clone();
        Rc::new(move |r: Result<String, String>| {
            let ok = r.is_ok();
            state.borrow().say(r);
            if ok {
                let (state, pane, refill) = (state.clone(), pane.clone(), refill.clone());
                // After this click's handler returns, as the pane is rebuilt.
                // Selecting the member again shows them; if the search now
                // hides them, show them anyway.
                gtk::glib::idle_add_local_once(move || {
                    if !refill(Some(id)) {
                        show(&state, &pane, id, refill);
                    }
                });
            }
        })
    };
    let act = |icon: &str, label: &str, help: &str, f: fn(&Board, i64) -> Result<String, String>| {
        let button = thea_icons::tool(icon, label, help);
        let (state, redo) = (state.clone(), redo.clone());
        button.connect_clicked(move |_| {
            let r = state.borrow().board.as_ref().map(|b| f(b, id));
            if let Some(r) = r {
                redo(r);
            }
        });
        ui::row(&acts, label, help, &button);
    };
    if u.approved {
        act(
            "edit-undo-symbolic",
            "Back to the waiting room",
            "Until you approve them again.",
            members::wait,
        );
    } else {
        act(
            "object-select-symbolic",
            "Approve",
            "Puts them on the board's new-member template.",
            members::approve,
        );
    }
    if u.two_step {
        act(
            "thea-two-step-off-symbolic",
            "Turn two-step sign-in off",
            "For a member who lost their authenticator: the password alone logs them in.",
            members::two_step_off,
        );
    }

    let password = gtk::PasswordEntry::new();
    password.set_show_peek_icon(true);
    password.set_placeholder_text(Some("temporary password"));
    {
        let (state, redo) = (state.clone(), redo.clone());
        password.connect_activate(move |p| {
            let text = p.text().to_string();
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| members::temporary_password(b, id, &text));
            if let Some(r) = r {
                p.set_text("");
                redo(r);
            }
        });
    }
    ui::row(
        &acts,
        "Temporary password",
        "Type it and press Enter: they choose their own at their next sign-in.",
        &password,
    );

    let templates = members::templates(b);
    let refs: Vec<&str> = templates.iter().map(String::as_str).collect();
    let pick = gtk::DropDown::from_strings(&refs);
    if let Some(n) = u
        .template
        .as_ref()
        .and_then(|t| templates.iter().position(|x| x == t))
    {
        pick.set_selected(n as u32);
    }
    let minimum = gtk::CheckButton::with_label("only what is better");
    let apply = thea_icons::tool(
        "object-select-symbolic",
        "Apply",
        "Put them on the template chosen",
    );
    {
        let (state, redo, pick, minimum) = (state.clone(), redo.clone(), pick.clone(), minimum.clone());
        apply.connect_clicked(move |_| {
            let Some(name) = templates.get(pick.selected() as usize).cloned() else {
                return;
            };
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| members::set_template(b, id, &name, minimum.is_active()));
            if let Some(r) = r {
                redo(r);
            }
        });
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&pick);
    line.append(&minimum);
    line.append(&apply);
    ui::row(
        &acts,
        "Template",
        "Exactly the template (their own flags and allowances go), or only what is better than they have.",
        &line,
    );

    let own = ui::entry(&d.own_flags.join(", "), "none", 24);
    {
        let (state, redo) = (state.clone(), redo.clone());
        ui::on_commit(&own, move |e| {
            let text = e.text().to_string();
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| members::set_own_flags(b, id, &text));
            if let Some(r) = r {
                if r.is_err() {
                    // The box shows what is kept, as elsewhere.
                    let kept = ui::read(&state, |b| {
                        b.run(b.store.own_flags(id)).map_err(|e| e.to_string())
                    });
                    if let Some(kept) = kept {
                        e.set_text(&kept.join(", "));
                    }
                }
                redo(r);
            }
        });
    }
    ui::row(
        &acts,
        "Their own flags",
        "Comma separated, on top of their template's. Applying a template exactly removes them.",
        &own,
    );

    let amount = gtk::SpinButton::with_range(1.0, 1_000_000.0, 1.0);
    let reason = ui::entry("", "why (optional)", 16);
    let give = thea_icons::tool(
        "thea-credits-give-symbolic",
        "Give",
        "Give them this many credits",
    );
    let take = thea_icons::tool(
        "thea-credits-take-symbolic",
        "Take",
        "Take this many credits from them, never below 0",
    );
    for (button, sign) in [(&give, 1), (&take, -1)] {
        let (state, redo, amount, reason) = (state.clone(), redo.clone(), amount.clone(), reason.clone());
        button.connect_clicked(move |_| {
            let n = i64::from(amount.value_as_int()) * sign;
            let why = reason.text().to_string();
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| members::credits(b, id, n, &why));
            if let Some(r) = r {
                redo(r);
            }
        });
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&amount);
    line.append(&reason);
    line.append(&give);
    line.append(&take);
    ui::row(
        &acts,
        "Credits",
        "Points, no money. Taking never goes below 0.",
        &line,
    );

    let last = ui::entry("", "2027-06-30 or never", 18);
    {
        let (state, redo) = (state.clone(), redo.clone());
        last.connect_activate(move |e| {
            let text = e.text().to_string();
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| members::set_last_day(b, id, &text));
            if let Some(r) = r {
                e.set_text("");
                redo(r);
            }
        });
    }
    ui::row(
        &acts,
        "Last day",
        "Type a date and press Enter. What happens after it is on the Board page.",
        &last,
    );
    let gone = ui::section(&content, "Remove");
    let remove = thea_icons::tool(
        "user-trash-symbolic",
        "Remove…",
        "Close the account, keeping or erasing what they wrote. Asks first.",
    );
    remove.add_css_class("destructive-action");
    {
        let (state, pane, refill, username) =
            (state.clone(), pane.clone(), refill.clone(), u.username.clone());
        remove.connect_clicked(move |_| ask_remove(&state, &pane, &refill, id, &username));
    }
    ui::row(
        &gone,
        "Remove the member",
        "Closes the account. You choose whether what they wrote stays or is erased too; their username is held for 90 days either way.",
        &remove,
    );
    drop(s);
    pane.set_child(Some(&content));
}

fn ask_remove(state: &Shared, pane: &gtk::ScrolledWindow, refill: &Refill, id: i64, username: &str) {
    // The only admin is refused before the question (the guide test's A25).
    let check = state.borrow().board.as_ref().map(|b| members::removable(b, id));
    if let Some(Err(e)) = check {
        state.borrow().say(Err(e));
        return;
    }
    let files = ui::read(state, |b| Ok(members::upload_names(b, id))).unwrap_or_default();
    let files = if files.is_empty() {
        "They uploaded no files.".to_string()
    } else {
        format!(
            "Erasing deletes these files they uploaded, from the libraries' folders too: {}.",
            files.join(", ")
        )
    };
    let detail = format!(
        "Remove: {username} can no longer sign in. Their posts, uploads and chat lines stay, shown as by a former member; their mail, keys, flags, allowances and credits are deleted.\n\n\
         Remove and erase: for when {username} asks you to erase their data. Their posts, uploads (files too), chat lines and activity-log entries are deleted as well, and the log no longer names them. {files} Letters are sealed so the board can't change them: the copies others hold keep what was written in them, but no longer name the sender.\n\n\
         Either can be undone only by restoring a backup. If they are on now, they are signed out."
    );
    let (state2, pane, refill) = (state.clone(), pane.clone(), refill.clone());
    ui::choose(
        state,
        &format!("Remove {username}?"),
        &detail,
        &["Cancel", "Remove", "Remove and erase"],
        move |picked| {
            if picked == 0 {
                return;
            }
            let erase = picked == 2;
            let r = state2
                .borrow()
                .board
                .as_ref()
                .map(|b| members::remove(b, id, erase));
            let Some(r) = r else { return };
            let ok = r.is_ok();
            state2.borrow().say(r);
            if ok {
                gtk::glib::idle_add_local_once(move || {
                    refill(None);
                    pane.set_child(Some(&ui::placeholder("Members", "Choose a member on the left.")));
                });
            }
        },
    );
}
