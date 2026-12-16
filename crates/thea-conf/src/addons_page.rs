//! The Add-ons page (M7 step 7.1, D-80): install an add-on, read what it
//! asks to do, grant it, switch it on or off, change its settings, remove
//! it.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;
use thea_conf::addons;
use thea_server::addons::Refused;

pub fn build(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Add-ons",
        "Add-ons bring games, forms and more to the board. Each runs in a sandbox and can do only what you grant it: read what it asks before you grant it. A running board picks changes up within a second.",
    );

    let rows = ui::section(&content, "Install an add-on");
    let typed = ui::entry("", "an add-on's folder, or a .theaaddon file", 40);
    let choose = thea_icons::tool(
        "document-open-symbolic",
        "Choose a file…",
        "Choose a .theaaddon file to install",
    );
    let install = thea_icons::tool(
        "thea-install-symbolic",
        "Install",
        "Install the add-on from the folder or file typed",
    );
    install.add_css_class("suggested-action");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&typed);
    line.append(&choose);
    line.append(&install);
    ui::row(
        &rows,
        "Folder or file",
        "A newer version by the same author replaces the one installed. A new add-on starts off, with nothing granted.",
        &line,
    );

    let heading = gtk::Label::new(Some("Add-ons on this board"));
    heading.add_css_class("heading");
    heading.set_xalign(0.0);
    content.append(&heading);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    content.append(&list);

    let refresh: Rc<dyn Fn()> = {
        let (state, list) = (state.clone(), list.clone());
        Rc::new(move || fill(&state, &list))
    };
    // Each row's buttons refresh the list through this.
    REFRESH.with(|r| *r.borrow_mut() = Some(refresh.clone()));
    refresh();
    {
        let refresh = refresh.clone();
        scroll.connect_map(move |_| refresh());
    }
    {
        let (state, typed, refresh) = (state.clone(), typed.clone(), refresh.clone());
        install.connect_clicked(move |_| {
            let path = typed.text().to_string();
            let mut ask = None;
            let done = ui::change(&state, |b| match addons::install(b, &path, false) {
                Err(Refused::Replace(why)) => {
                    ask = Some(why.clone());
                    Err(why)
                }
                r => r.map_err(String::from),
            });
            if done {
                typed.set_text("");
            }
            if let Some(why) = ask {
                let (state2, typed, refresh) = (state.clone(), typed.clone(), refresh.clone());
                ui::confirm(&state, "Install it anyway?", &why, "Install anyway", move |yes| {
                    if yes && ui::change(&state2, |b| addons::install(b, &path, true).map_err(String::from)) {
                        typed.set_text("");
                    }
                    refresh();
                });
            }
            refresh();
        });
    }
    {
        // A file chooser: never opened by the tests.
        let (state, typed) = (state.clone(), typed.clone());
        choose.connect_clicked(move |_| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Add-ons (.theaaddon)"));
            filter.add_suffix("theaaddon");
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let dialog = gtk::FileDialog::builder()
                .title("An add-on to install")
                .modal(true)
                .filters(&filters)
                .build();
            let window = state.borrow().window.clone();
            let typed = typed.clone();
            dialog.open(Some(&window), None::<&gtk::gio::Cancellable>, move |picked| {
                if let Ok(Some(path)) = picked.map(|f| f.path()) {
                    typed.set_text(&path.display().to_string());
                }
            });
        });
    }
    scroll.upcast()
}

thread_local! {
    static REFRESH: std::cell::RefCell<Option<Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

fn refresh_later() {
    if let Some(r) = REFRESH.with(|r| r.borrow().clone()) {
        gtk::glib::idle_add_local_once(move || r());
    }
}

fn fill(state: &Shared, list: &gtk::ListBox) {
    list.remove_all();
    let Some(found) = ui::read(state, addons::list) else {
        return;
    };
    if found.is_empty() {
        let none = gtk::Label::new(Some("No add-ons yet."));
        none.add_css_class("dim-label");
        none.set_margin_top(8);
        none.set_margin_bottom(8);
        list.append(&none);
        return;
    }
    for a in found {
        list.append(&row(state, &a));
    }
    ui::pause_clicks(list);
}

fn label(text: &str, class: Option<&str>) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.set_wrap(true);
    if let Some(c) = class {
        l.add_css_class(c);
    }
    l
}

fn row(state: &Shared, a: &addons::Listed) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
    b.set_margin_top(10);
    b.set_margin_bottom(10);
    b.set_margin_start(12);
    b.set_margin_end(12);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let name = label(
        &format!("{} {}  ({})", a.title, a.version, a.name),
        Some("heading"),
    );
    name.set_hexpand(true);
    top.append(&name);
    let on = gtk::Switch::new();
    on.set_active(a.enabled);
    on.set_valign(gtk::Align::Center);
    on.set_tooltip_text(Some("On or off"));
    {
        let (state, n) = (state.clone(), a.name.clone());
        on.connect_state_set(move |_, want| {
            ui::change(&state, |b| addons::set_enabled(b, &n, want));
            refresh_later();
            gtk::glib::Propagation::Proceed
        });
    }
    top.append(&on);
    b.append(&top);

    if !a.about.is_empty() {
        b.append(&label(&a.about, Some("dim-label")));
    }
    if a.asks.is_empty() {
        b.append(&label(
            "It asks for nothing beyond what every add-on may do.",
            None,
        ));
    } else {
        b.append(&label(&format!("It asks to: {}.", a.asks.join("; ")), None));
    }
    let status = label(&a.status, None);
    if a.status != "On." && a.status != "Off." {
        status.add_css_class("warning");
    }
    b.append(&status);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_margin_top(4);
    let grant = thea_icons::tool(
        "thea-grant-symbolic",
        "Grant what it asks",
        "Let it do what it asks to. Asks first.",
    );
    grant.set_sensitive(!a.granted);
    {
        let (state, n, asks) = (state.clone(), a.name.clone(), a.asks.clone());
        grant.connect_clicked(move |_| {
            let n2 = n.clone();
            let state2 = state.clone();
            ui::confirm(
                &state,
                &format!("Grant {n} what it asks?"),
                &format!("It will be able to:\n• {}", asks.join("\n• ")),
                "Grant",
                move |yes| {
                    if yes {
                        ui::change(&state2, |b| addons::grant(b, &n2));
                        refresh_later();
                    }
                },
            );
        });
    }
    buttons.append(&grant);
    let remove = thea_icons::tool(
        "edit-delete-symbolic",
        "Remove…",
        "Remove the add-on, its settings and what it noted. Asks first.",
    );
    {
        let (state, n) = (state.clone(), a.name.clone());
        remove.connect_clicked(move |_| {
            let n2 = n.clone();
            let state2 = state.clone();
            ui::confirm(
                &state,
                &format!("Remove {n}?"),
                "Its files, its settings and everything it noted for the board and for members are deleted.",
                "Remove",
                move |yes| {
                    if yes {
                        ui::change(&state2, |b| addons::remove(b, &n2));
                        refresh_later();
                    }
                },
            );
        });
    }
    buttons.append(&remove);
    b.append(&buttons);

    if !a.settings.is_empty() {
        let grid = gtk::Grid::new();
        grid.set_column_spacing(10);
        grid.set_row_spacing(6);
        for (i, (key, about, value)) in a.settings.iter().enumerate() {
            let row = i32::try_from(i).unwrap_or(0);
            grid.attach(&label(key, None), 0, row, 1, 1);
            let (n, k) = (a.name.clone(), key.clone());
            let (n2, k2) = (a.name.clone(), key.clone());
            let entry = ui::saving_entry(
                state,
                value,
                "",
                24,
                move |b, typed| addons::set_setting(b, &n, &k, typed),
                move |b| {
                    addons::list(b)
                        .ok()?
                        .into_iter()
                        .find(|x| x.name == n2)?
                        .settings
                        .into_iter()
                        .find(|(key, _, _)| *key == k2)
                        .map(|(_, _, v)| v)
                },
            );
            grid.attach(&entry, 1, row, 1, 1);
            grid.attach(&label(about, Some("dim-label")), 2, row, 1, 1);
        }
        let settings = gtk::Expander::new(Some("Settings"));
        settings.set_child(Some(&grid));
        b.append(&settings);
    }
    b
}
