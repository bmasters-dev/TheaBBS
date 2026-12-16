//! The Areas page, in four views: forums, file libraries (with their
//! files), uploads waiting for approval, and chat rooms.

use crate::split::{Item, Split};
use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_conf::areas::{self, LibraryChange};
use thea_conf::board::Board;
use thea_conf::templates::permission_help;
use thea_store::files::{FileStatus, View};
use thea_store::permissions::Scope;

pub fn build(state: &Shared) -> gtk::Widget {
    let views = gtk::Stack::new();
    views.set_vexpand(true);
    let forums = forums_view(state);
    views.add_titled(&forums.body, Some("forums"), "Forums");
    let libraries = libraries_view(state);
    views.add_titled(&libraries.body, Some("libraries"), "Libraries");
    let waiting = gtk::Box::new(gtk::Orientation::Vertical, 0);
    fill_waiting(state, &waiting);
    views.add_titled(&waiting, Some("waiting"), "Waiting files");
    views.add_titled(&rooms_view(state), Some("rooms"), "Chat rooms");
    {
        // What another view changed shows when coming back.
        let state = state.clone();
        views.connect_visible_child_name_notify(move |v| match v.visible_child_name().as_deref() {
            Some("waiting") => fill_waiting(&state, &waiting),
            Some("forums") => {
                // Its libraries as the Libraries tab left them (the guide
                // test's A28).
                let keep = forums.selected();
                if !forums.fill(forum_items(&state), keep, false) && keep.is_some() {
                    forums
                        .detail
                        .set_child(Some(&ui::placeholder("Forums", "Choose one on the left.")));
                }
            }
            Some("libraries") => {
                // The one shown is shown again, or the welcome if it is gone.
                let keep = libraries.selected();
                if !libraries.fill(library_items(&state), keep, false) && keep.is_some() {
                    libraries
                        .detail
                        .set_child(Some(&ui::placeholder("Libraries", "Choose one on the left.")));
                }
            }
            _ => {}
        });
    }
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&views));
    switcher.set_halign(gtk::Align::Center);
    switcher.set_margin_top(8);
    switcher.set_margin_bottom(8);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&switcher);
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    page.append(&views);
    page.upcast()
}

/// Makes something new and says how it went; its id if it worked.
fn make(state: &Shared, f: impl FnOnce(&Board) -> Result<(i64, String), String>) -> Option<i64> {
    let s = state.borrow();
    let b = s.board.as_ref()?;
    match f(b) {
        Ok((id, said)) => {
            s.say(Ok(said));
            Some(id)
        }
        Err(e) => {
            s.say(Err(e));
            None
        }
    }
}

/// The "make one" form under a list: its boxes, the button (named
/// `button`) on the last box's line.
fn form(split: &Split, boxes: &[&gtk::Widget], button: &str, tip: &str) -> gtk::Button {
    let make = thea_icons::tool("list-add-symbolic", button, tip);
    let Some((last, rest)) = boxes.split_last() else {
        split.under.append(&make);
        return make;
    };
    for b in rest {
        split.under.append(*b);
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    last.set_hexpand(true);
    line.append(*last);
    line.append(&make);
    split.under.append(&line);
    make
}

/// The permissions one forum or library sets for itself.
fn permission_rows(state: &Shared, content: &gtk::Box, heading: &str, scope: Scope) {
    let Some(list) = ui::read(state, |b| areas::area_permissions(b, scope)) else {
        return;
    };
    let rows = ui::section(content, heading);
    for p in list {
        let name = p.name;
        let e = ui::saving_entry(
            state,
            p.here.as_deref().unwrap_or(""),
            &format!("otherwise: {}", p.otherwise),
            24,
            move |b, text| areas::set_area_permission(b, scope, name, text),
            move |b| {
                areas::area_permissions(b, scope)
                    .ok()?
                    .into_iter()
                    .find(|q| q.name == name)
                    .map(|q| q.here.unwrap_or_default())
            },
        );
        ui::check_as_typed(&e);
        ui::row(&rows, name, permission_help(name), &e);
    }
}

fn dim_label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_selectable(true);
    l.set_wrap(true);
    l.set_xalign(1.0);
    l
}

// ----- forums --------------------------------------------------------

fn forum_items(state: &Shared) -> Vec<Item> {
    ui::read(state, areas::forums)
        .unwrap_or_default()
        .into_iter()
        .map(|c| Item {
            id: c.id,
            name: c.title,
            about: c.name,
        })
        .collect()
}

fn forums_view(state: &Shared) -> Split {
    let split = Split::new(
        250,
        "Forums",
        "A forum holds topics and file libraries, in the order members see them. Choose one on the left.",
    );
    split.fill(forum_items(state), None, false);
    {
        let (state, s) = (state.clone(), split.clone());
        split.on_select(move |id| show_forum(&state, &s, id));
    }
    let name = ui::entry("", "short name, such as games", 18);
    let title = ui::entry("", "title, such as Games", 18);
    let make_it = form(
        &split,
        &[name.upcast_ref(), title.upcast_ref()],
        "Make the forum",
        "A new forum with this short name and title",
    );
    {
        let (state, split) = (state.clone(), split.clone());
        make_it.connect_clicked(move |_| {
            let (n, t) = (name.text().to_string(), title.text().to_string());
            if let Some(id) = make(&state, |b| areas::create_forum(b, &n, &t)) {
                name.set_text("");
                title.set_text("");
                let (state, split) = (state.clone(), split.clone());
                gtk::glib::idle_add_local_once(move || {
                    split.fill(forum_items(&state), Some(id), false);
                });
            }
        });
    }
    split
}

fn show_forum(state: &Shared, split: &Split, id: i64) {
    let Some(c) = ui::read(state, |b| areas::forum(b, id)) else {
        return;
    };
    let (_, content) = ui::page(
        &c.title,
        &format!(
            "Short name {}. Screens open it with OpenForums(forum: \"{}\").",
            c.name, c.name
        ),
    );
    let relabel = {
        let (state, split) = (state.clone(), split.clone());
        move || {
            split.fill(forum_items(&state), Some(id), true);
        }
    };

    let about = ui::section(&content, "About");
    let title = ui::saving_entry_then(
        state,
        &c.title,
        "title",
        28,
        move |b, t| {
            let c = areas::forum(b, id)?;
            areas::set_forum(b, id, t, &c.description)
        },
        move |b| areas::forum(b, id).ok().map(|c| c.title),
        relabel.clone(),
    );
    ui::row(&about, "Title", "What members see.", &title);
    let description = ui::saving_entry(
        state,
        &c.description,
        "none",
        36,
        move |b, d| {
            let c = areas::forum(b, id)?;
            areas::set_forum(b, id, &c.title, d)
        },
        move |b| areas::forum(b, id).ok().map(|c| c.description),
    );
    ui::row(&about, "Description", "A line under the title.", &description);
    let order = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for (icon, label, tip, up) in [
        (
            "go-up-symbolic",
            "Move up",
            "Earlier in the list members see",
            true,
        ),
        (
            "go-down-symbolic",
            "Move down",
            "Later in the list members see",
            false,
        ),
    ] {
        let button = thea_icons::tool(icon, label, tip);
        let (state, relabel) = (state.clone(), relabel.clone());
        button.connect_clicked(move |_| {
            if ui::change(&state, |b| areas::move_forum(b, id, up)) {
                relabel();
            }
        });
        order.append(&button);
    }
    ui::row(&about, "Order", "Where it comes in the list members see.", &order);

    permission_rows(state, &content, "Who may, in this forum", Scope::Forum(id));

    let libs: Vec<_> = ui::read(state, areas::libraries)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.library.forum_id == id)
        .collect();
    let rows = ui::section(&content, "Its libraries");
    if libs.is_empty() {
        ui::row(
            &rows,
            "None",
            "Make one on the Libraries tab.",
            &gtk::Label::new(None),
        );
    }
    for i in libs {
        let what = format!(
            "{}, {}",
            thea_server::words::count(i.files, "file", "files"),
            i.bytes
        );
        ui::row(&rows, &i.library.title, &i.library.name, &dim_label(&what));
    }
    let gone = ui::section(&content, "Remove");
    let remove = {
        let (state, split) = (state.clone(), split.clone());
        ui::remove_button(
            &state.clone(),
            &format!("the forum {}", c.name),
            move |b| areas::forum_question(b, id),
            move |b| areas::remove_forum(b, id),
            move || {
                split.fill(forum_items(&state), None, false);
                split
                    .detail
                    .set_child(Some(&ui::placeholder("Forums", "Choose one on the left.")));
            },
        )
    };
    ui::row(
        &gone,
        "Remove the forum",
        "Asks first. Its topics go with it; its libraries must be moved or removed before.",
        &remove,
    );
    split.detail.set_child(Some(&content));
}

// ----- libraries ----------------------------------------------------------

fn library_items(state: &Shared) -> Vec<Item> {
    ui::read(state, areas::libraries)
        .unwrap_or_default()
        .into_iter()
        .map(|i| {
            let files = thea_server::words::count(i.files, "file", "files");
            let mut about = format!("{} · {} · {files}", i.library.name, i.forum);
            if i.waiting > 0 {
                about += &format!(" · {} waiting", i.waiting);
            }
            Item {
                id: i.library.id,
                name: i.library.title,
                about,
            }
        })
        .collect()
}

fn libraries_view(state: &Shared) -> Split {
    let split = Split::new(
        270,
        "Libraries",
        "A library is a folder of files members can list and download, and perhaps upload to. Choose one on the left.",
    );
    split.fill(library_items(state), None, false);
    {
        let (state, s) = (state.clone(), split.clone());
        split.on_select(move |id| show_library(&state, &s, id));
    }
    let name = ui::entry("", "short name, such as art", 18);
    let title = ui::entry("", "title, such as Pictures", 18);
    // The forums, read again each time the form shows: one made on
    // the Forums tab is there at once.
    let confs: std::rc::Rc<std::cell::RefCell<Vec<thea_store::forums::Forum>>> = std::rc::Rc::default();
    let forum = gtk::DropDown::from_strings(&[]);
    forum.set_tooltip_text(Some("The forum it is in"));
    {
        let (state, confs) = (state.clone(), confs.clone());
        forum.connect_map(move |d| {
            let list = ui::read(&state, areas::forums).unwrap_or_default();
            let titles: Vec<&str> = list.iter().map(|c| c.title.as_str()).collect();
            let keep = d.selected();
            d.set_model(Some(&gtk::StringList::new(&titles)));
            if (keep as usize) < titles.len() {
                d.set_selected(keep);
            }
            *confs.borrow_mut() = list;
        });
    }
    let uploads = gtk::CheckButton::with_label("members may upload");
    let make_it = form(
        &split,
        &[
            name.upcast_ref(),
            title.upcast_ref(),
            forum.upcast_ref(),
            uploads.upcast_ref(),
        ],
        "Make the library",
        "A new library with this short name and title, in the forum chosen",
    );
    {
        let (state, split) = (state.clone(), split.clone());
        make_it.connect_clicked(move |_| {
            let Some(conf) = confs.borrow().get(forum.selected() as usize).map(|c| c.id) else {
                state.borrow().say(Err("make a forum first".into()));
                return;
            };
            let (n, t) = (name.text().to_string(), title.text().to_string());
            let up = uploads.is_active();
            if let Some(id) = make(&state, |b| areas::create_library(b, conf, &n, &t, up)) {
                name.set_text("");
                title.set_text("");
                uploads.set_active(false);
                let (state, split) = (state.clone(), split.clone());
                gtk::glib::idle_add_local_once(move || {
                    split.fill(library_items(&state), Some(id), false);
                });
            }
        });
    }
    split
}

fn show_library(state: &Shared, split: &Split, id: i64) {
    let Some(i) = ui::read(state, |b| areas::library(b, id)) else {
        return;
    };
    let l = &i.library;
    let mut intro = format!(
        "Short name {}, in {}. {}, {}",
        l.name,
        i.forum,
        thea_server::words::count(i.files, "file", "files"),
        i.bytes
    );
    if i.waiting > 0 {
        intro += &format!(", {} waiting for approval", i.waiting);
    }
    if i.missing > 0 {
        intro += &format!(", {} missing from the folder", i.missing);
    }
    intro += ".";
    let (_, content) = ui::page(&l.title, &intro);
    let relabel = {
        let (state, split) = (state.clone(), split.clone());
        move || {
            split.fill(library_items(&state), Some(id), true);
        }
    };
    let text =
        move |b: &Board, f: fn(&areas::LibraryInfo) -> String| areas::library(b, id).ok().map(|i| f(&i));

    let about = ui::section(&content, "About");
    let title = ui::saving_entry_then(
        state,
        &l.title,
        "title",
        28,
        move |b, t| areas::set_library(b, id, LibraryChange::Title(t.into())),
        move |b| text(b, |i| i.library.title.clone()),
        relabel.clone(),
    );
    ui::row(&about, "Title", "What members see.", &title);
    let description = ui::saving_entry(
        state,
        &l.description,
        "none",
        36,
        move |b, d| areas::set_library(b, id, LibraryChange::Description(d.into())),
        move |b| text(b, |i| i.library.description.clone()),
    );
    ui::row(&about, "Description", "A line under the title.", &description);
    let folder = ui::saving_entry(
        state,
        &l.path,
        "folder",
        28,
        move |b, f| areas::set_library(b, id, LibraryChange::Folder(f.into())),
        move |b| text(b, |i| i.library.path.clone()),
    );
    ui::row(
        &about,
        "Folder",
        &format!(
            "Now {}. A relative folder is under the board's. Scan after changing it.",
            i.folder.display()
        ),
        &folder,
    );
    let forums = ui::read(state, areas::forums).unwrap_or_default();
    let titles: Vec<&str> = forums.iter().map(|c| c.title.as_str()).collect();
    let forum = gtk::DropDown::from_strings(&titles);
    if let Some(n) = forums.iter().position(|c| c.id == l.forum_id) {
        forum.set_selected(n as u32);
    }
    {
        let (state, split) = (state.clone(), split.clone());
        let ids: Vec<i64> = forums.iter().map(|c| c.id).collect();
        let now = std::cell::Cell::new(l.forum_id);
        forum.connect_selected_notify(move |d| {
            let Some(&f) = ids.get(d.selected() as usize) else {
                return;
            };
            if f != now.get() && ui::change(&state, |b| areas::set_library(b, id, LibraryChange::Forum(f))) {
                now.set(f);
                // The page again, saying where it is now; after the
                // dropdown is done with this change.
                let (state, split) = (state.clone(), split.clone());
                gtk::glib::idle_add_local_once(move || {
                    split.fill(library_items(&state), Some(id), false);
                });
            }
        });
    }
    ui::row(
        &about,
        "Forum",
        "The forum it is in. Moving it keeps its files, counts, ratings and permissions; those it leaves unset follow the new forum.",
        &forum,
    );

    let visitors = ui::section(&content, "Members");
    let uploads = ui::saving_switch(
        state,
        l.writable,
        move |b, on| areas::set_library(b, id, LibraryChange::Uploads(on)),
        None,
    );
    ui::row(
        &visitors,
        "Uploads",
        "Members may add files (if the upload permission lets them).",
        &uploads,
    );
    let moderated = ui::saving_switch(
        state,
        l.moderated,
        move |b, on| areas::set_library(b, id, LibraryChange::Moderated(on)),
        None,
    );
    ui::row(
        &visitors,
        "Uploads wait for approval",
        "Off: members' uploads are approved at once.",
        &moderated,
    );
    let views = [View::Details, View::Thumbnails];
    let view = gtk::DropDown::from_strings(&["a list", "a gallery"]);
    view.set_selected(u32::from(l.view == View::Thumbnails));
    {
        let state = state.clone();
        view.connect_selected_notify(move |d| {
            if let Some(v) = views.get(d.selected() as usize) {
                ui::change(&state, |b| areas::set_library(b, id, LibraryChange::View(*v)));
            }
        });
    }
    ui::row(
        &visitors,
        "Shown as",
        "How it looks at first; members can switch.",
        &view,
    );
    let price = ui::saving_entry(
        state,
        &l.price.to_string(),
        "0",
        8,
        move |b, t| {
            let n = whole(t)?;
            areas::set_library(b, id, LibraryChange::Price(n))
        },
        move |b| text(b, |i| i.library.price.to_string()),
    );
    ui::row(
        &visitors,
        "Price",
        "Credits per download, for files without their own price. 0 is free.",
        &price,
    );

    let acts = ui::section(&content, "Folder and library");
    let scan = thea_icons::tool(
        "thea-scan-symbolic",
        "Scan",
        "Read new and changed files in the folder, and note missing ones",
    );
    {
        let (state, split) = (state.clone(), split.clone());
        scan.connect_clicked(move |button| scan_in_background(&state, &split, id, button));
    }
    ui::row(
        &acts,
        "Scan the folder",
        "Reads new and changed files, and notes missing ones. A big folder takes a while; the window stays usable.",
        &scan,
    );
    let remove = {
        let (state, split) = (state.clone(), split.clone());
        ui::remove_button(
            &state.clone(),
            &format!("the library {}", l.name),
            move |b| areas::library_question(b, id),
            move |b| areas::remove_library(b, id),
            move || {
                split.fill(library_items(&state), None, false);
                split
                    .detail
                    .set_child(Some(&ui::placeholder("Libraries", "Choose one on the left.")));
            },
        )
    };
    ui::row(
        &acts,
        "Remove the library",
        "Asks first. The folder stays.",
        &remove,
    );

    permission_rows(
        state,
        &content,
        "Who may, in this library",
        Scope::Library {
            id,
            forum: l.forum_id,
        },
    );

    let rows = ui::section(&content, "Files");
    let files = ui::read(state, |b| areas::files(b, id)).unwrap_or_default();
    if files.is_empty() {
        ui::row(
            &rows,
            "None yet",
            "Put files in the folder and press Scan.",
            &gtk::Label::new(None),
        );
    }
    for f in files {
        let open = thea_icons::tool(
            "go-next-symbolic",
            "Open…",
            "Its title, description, price and uploader",
        );
        {
            let (state, split) = (state.clone(), split.clone());
            open.connect_clicked(move |_| show_file(&state, &split, f.id, id));
        }
        let name = if f.title.is_empty() {
            f.name.clone()
        } else {
            format!("{} — {}", f.name, f.title)
        };
        ui::row(&rows, &name, &areas::file_line(&f), &open);
    }
    split.detail.set_child(Some(&content));
}

/// Scrolls a newly shown pane to its top, once it is laid out.
fn to_top(pane: &gtk::ScrolledWindow) {
    let pane = pane.clone();
    gtk::glib::idle_add_local_once(move || pane.vadjustment().set_value(0.0));
}

fn whole(text: &str) -> Result<i64, String> {
    text.trim()
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0)
        .ok_or_else(|| format!("{:?} is not a whole number of credits", text.trim()))
}

/// Scans a library's folder on another thread, with its own connection
/// to the database, then shows the library again.
fn scan_in_background(state: &Shared, split: &Split, id: i64, button: &gtk::Button) {
    let job = state.borrow().board.as_ref().and_then(|b| {
        let config = b.config().ok()?;
        let library = areas::library(b, id).ok()?.library;
        Some((config.path(&config.paths.database), config, library))
    });
    let Some((db, config, library)) = job else {
        return;
    };
    button.set_sensitive(false);
    state.borrow().say(Ok(format!("Scanning {}…", library.name)));
    let (state, split) = (state.clone(), split.clone());
    gtk::glib::spawn_future_local(async move {
        let r = gtk::gio::spawn_blocking(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            rt.block_on(async {
                let store = thea_store::Store::open(&db).await.map_err(|e| e.to_string())?;
                areas::scan(&store, &config, &library).await
            })
        })
        .await
        .unwrap_or_else(|_| Err("the scan stopped unexpectedly".into()));
        let ok = r.is_ok();
        state.borrow().say(r);
        if ok {
            split.fill(library_items(&state), Some(id), true);
        }
        show_library(&state, &split, id);
    });
}

fn show_file(state: &Shared, split: &Split, id: i64, library: i64) {
    let Some(f) = ui::read(state, |b| areas::file(b, id)) else {
        return;
    };
    let (_, content) = ui::page(&f.name, &areas::file_line(&f));
    let back = thea_icons::tool(
        "go-previous-symbolic",
        "Back to the library",
        "The library's page again (Alt+Left)",
    );
    {
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Managed);
        let back = back.clone();
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Alt>Left"),
            Some(gtk::CallbackAction::new(move |_, _| {
                back.emit_clicked();
                gtk::glib::Propagation::Stop
            })),
        ));
        content.add_controller(keys);
    }
    back.set_halign(gtk::Align::Start);
    {
        let (state, split) = (state.clone(), split.clone());
        back.connect_clicked(move |_| {
            show_library(&state, &split, library);
            to_top(&split.detail);
        });
    }
    content.insert_child_after(&back, None::<&gtk::Widget>);
    let back_to_library = {
        let (state, split) = (state.clone(), split.clone());
        move || {
            split.fill(library_items(&state), Some(library), true);
            show_library(&state, &split, library);
        }
    };

    let facts = ui::section(&content, "File");
    let uploaded = dim_label(&uploaded_words(&f));
    ui::row(&facts, "Uploaded by", "", &uploaded);
    ui::row(&facts, "Downloads", "", &dim_label(&f.download_count.to_string()));
    let status = match (f.status, f.missing) {
        (FileStatus::Pending, _) => "waiting for approval",
        (_, true) => "missing from the folder",
        _ => "approved",
    };
    ui::row(&facts, "Status", "", &dim_label(status));

    let words = ui::section(&content, "Title and description");
    let title = ui::saving_entry(
        state,
        &f.title,
        "none",
        32,
        move |b, t| areas::set_file_title(b, id, t),
        move |b| areas::file(b, id).ok().map(|f| f.title),
    );
    ui::row(&words, "Title", "", &title);
    let buffer = gtk::TextBuffer::new(None);
    buffer.set_text(&areas::description_text(&f));
    let view = gtk::TextView::with_buffer(&buffer);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_top_margin(6);
    view.set_bottom_margin(6);
    view.set_left_margin(8);
    view.set_right_margin(8);
    let frame = gtk::ScrolledWindow::builder()
        .min_content_height(110)
        .min_content_width(320)
        .child(&view)
        .build();
    frame.add_css_class("frame");
    let save = thea_icons::tool(
        "document-save-symbolic",
        "Save the description",
        "Keep the description as written here",
    );
    save.set_halign(gtk::Align::Start);
    {
        let state = state.clone();
        save.connect_clicked(move |_| {
            let md = buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), false)
                .to_string();
            ui::change(&state, |b| {
                let f = areas::file(b, id)?;
                areas::set_file_text(b, id, &f.title, &md)
            });
        });
    }
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.append(&frame);
    column.append(&save);
    ui::row(
        &words,
        "Description",
        "Markdown: **bold**, *italic*, lists. Formatting it had already shows here as plain text, and saving replaces it.",
        &column,
    );

    let money = ui::section(&content, "Price and uploader");
    let price = ui::saving_entry(
        state,
        &f.price.to_string(),
        "0",
        8,
        move |b, t| areas::set_file_price(b, id, whole(t)?),
        move |b| areas::file(b, id).ok().map(|f| f.price.to_string()),
    );
    ui::row(
        &money,
        "Price",
        "Credits per download; 0 takes the library's price.",
        &price,
    );
    let uploader = {
        let state2 = state.clone();
        ui::saving_entry_then(
            state,
            f.uploader.as_deref().unwrap_or(""),
            "nobody",
            16,
            move |b, h| areas::set_uploader(b, id, h),
            move |b| areas::file(b, id).ok().map(|f| f.uploader.unwrap_or_default()),
            move || {
                if let Some(f) = ui::read(&state2, |b| areas::file(b, id)) {
                    uploaded.set_text(&uploaded_words(&f));
                }
            },
        )
    };
    ui::row(
        &money,
        "Counts as uploaded by",
        "A member's username, for ratios and the uploader's share; empty for nobody. They never pay for it.",
        &uploader,
    );

    let acts = ui::section(&content, "Approve or remove");
    if f.status == FileStatus::Pending {
        approve_rows(state, &acts, id, &f.name, back_to_library.clone());
    }
    let remove = thea_icons::tool(
        "user-trash-symbolic",
        "Remove…",
        "Delete the file from the folder too. Asks first.",
    );
    remove.add_css_class("destructive-action");
    {
        let state = state.clone();
        let name = f.name.clone();
        remove.connect_clicked(move |_| {
            let (state2, back) = (state.clone(), back_to_library.clone());
            ui::confirm(
                &state,
                &format!("Remove {name}?"),
                "The file is deleted from the library's folder and the board forgets it. This cannot be undone.",
                "Remove",
                move |yes| {
                    if yes && ui::change(&state2, |b| areas::remove_file(b, id)) {
                        back();
                    }
                },
            );
        });
    }
    ui::row(
        &acts,
        "Remove the file",
        "Deletes it from the folder too. Asks first.",
        &remove,
    );
    split.detail.set_child(Some(&content));
}

/// Approve (with an optional bonus) and reject, for an upload waiting.
fn approve_rows(state: &Shared, rows: &gtk::Box, id: i64, name: &str, then: impl Fn() + Clone + 'static) {
    let bonus = gtk::SpinButton::with_range(0.0, 10_000.0, 1.0);
    bonus.set_tooltip_text(Some("A bonus of download MB for the uploader"));
    let approve = thea_icons::tool(
        "object-select-symbolic",
        "Approve",
        "Members can see it; the uploader hears by mail, with the bonus",
    );
    approve.add_css_class("suggested-action");
    {
        let (state, bonus, then) = (state.clone(), bonus.clone(), then.clone());
        approve.connect_clicked(move |_| {
            let mib = u32::try_from(bonus.value_as_int()).unwrap_or(0);
            if ui::change(&state, |b| areas::approve(b, id, mib)) {
                let then = then.clone();
                gtk::glib::idle_add_local_once(then);
            }
        });
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&gtk::Label::new(Some("bonus MiB")));
    line.append(&bonus);
    line.append(&approve);
    ui::row(
        rows,
        "Approve",
        "Members can see it; the uploader hears by mail.",
        &line,
    );

    let reason = ui::entry("", "why (they are told)", 22);
    let reject = thea_icons::tool(
        "action-unavailable-symbolic",
        "Reject…",
        "Delete it and tell the uploader why. Asks first.",
    );
    reject.add_css_class("destructive-action");
    {
        let (state, reason) = (state.clone(), reason.clone());
        // The question names the file (the guide test's C6).
        let question = format!("Reject {name}?");
        reject.connect_clicked(move |_| {
            let why = reason.text().to_string();
            let (state2, then) = (state.clone(), then.clone());
            ui::confirm(
                &state,
                &question,
                "The file is deleted and the uploader is told why by mail. This cannot be undone.",
                "Reject",
                move |yes| {
                    if yes && ui::change(&state2, |b| areas::reject(b, id, &why)) {
                        then();
                    }
                },
            );
        });
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&reason);
    line.append(&reject);
    ui::row(rows, "Reject", "Deletes it. Asks first.", &line);
}

// ----- waiting files ------------------------------------------------------

/// (Re)builds the Waiting files view in `holder`.
fn fill_waiting(state: &Shared, holder: &gtk::Box) {
    while let Some(c) = holder.first_child() {
        holder.remove(&c);
    }
    let (scroll, content) = ui::page(
        "Waiting files",
        "Uploads to libraries whose uploads wait for approval. Look-alikes are files already on the board with nearly the same picture.",
    );
    scroll.set_vexpand(true);
    holder.append(&scroll);
    let list = ui::read(state, areas::waiting).unwrap_or_default();
    if list.is_empty() {
        let rows = ui::section(&content, "Nothing is waiting");
        ui::row(&rows, "All caught up", "", &gtk::Label::new(None));
    }
    for w in list {
        let f = &w.file;
        let rows = ui::section(&content, &format!("{} in {}", f.name, w.library));
        let by = f.uploader.clone().unwrap_or_else(|| "a closed account".into());
        let mut about = format!("{}, from {by}", areas::file_line(f));
        if !f.title.is_empty() {
            about = format!("{}. {about}", f.title);
        }
        ui::row(&rows, "The file", &about, &gtk::Label::new(None));
        if !w.looks_like.is_empty() {
            ui::row(
                &rows,
                "Looks like",
                &w.looks_like.join(", "),
                &gtk::Label::new(None),
            );
        }
        let (state2, holder2) = (state.clone(), holder.clone());
        approve_rows(state, &rows, f.id, &f.name, move || {
            fill_waiting(&state2, &holder2);
            // The next file's Approve is now under the pointer (C3).
            ui::pause_clicks(&holder2);
        });
    }
}

// ----- chat rooms ---------------------------------------------------------

fn room_items(state: &Shared) -> Vec<Item> {
    ui::read(state, areas::rooms)
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            let who = r.access.map_or("every member".to_string(), |a| format!("if {a}"));
            Item {
                id: r.id,
                name: r.title,
                about: format!("{} · {who}", r.name),
            }
        })
        .collect()
}

fn rooms_view(state: &Shared) -> gtk::Widget {
    let split = Split::new(
        250,
        "Chat rooms",
        "Rooms where members talk live. Choose one on the left.",
    );
    split.fill(room_items(state), None, false);
    {
        let (state, s) = (state.clone(), split.clone());
        split.on_select(move |id| show_room(&state, &s, id));
    }
    let name = ui::entry("", "short name, such as lobby", 18);
    let title = ui::entry("", "title, such as The Lobby", 18);
    let make_it = form(
        &split,
        &[name.upcast_ref(), title.upcast_ref()],
        "Make the room",
        "A new chat room with this short name and title",
    );
    {
        let (state, split) = (state.clone(), split.clone());
        make_it.connect_clicked(move |_| {
            let (n, t) = (name.text().to_string(), title.text().to_string());
            if let Some(id) = make(&state, |b| areas::create_room(b, &n, &t)) {
                name.set_text("");
                title.set_text("");
                let (state, split) = (state.clone(), split.clone());
                gtk::glib::idle_add_local_once(move || {
                    split.fill(room_items(&state), Some(id), false);
                });
            }
        });
    }
    split.body.clone().upcast()
}

fn show_room(state: &Shared, split: &Split, id: i64) {
    let Some(r) = ui::read(state, |b| areas::room(b, id)) else {
        return;
    };
    let (_, content) = ui::page(
        &r.title,
        &format!(
            "Short name {}. Screens open it with Chat(\"{}\").",
            r.name, r.name
        ),
    );
    let rows = ui::section(&content, "The room");
    let topic = ui::saving_entry(
        state,
        &r.topic,
        "none",
        32,
        move |b, t| areas::set_room_topic(b, id, t),
        move |b| areas::room(b, id).ok().map(|r| r.topic),
    );
    ui::row(&rows, "Topic", "Shown to members as they come in.", &topic);
    let relabel = {
        let (state, split) = (state.clone(), split.clone());
        move || {
            split.fill(room_items(&state), Some(id), true);
        }
    };
    let access = ui::saving_entry_then(
        state,
        r.access.as_deref().unwrap_or(""),
        "every member",
        28,
        move |b, t| areas::set_room_access(b, id, t),
        move |b| areas::room(b, id).ok().map(|r| r.access.unwrap_or_default()),
        relabel,
    );
    ui::check_as_typed(&access);
    ui::row(
        &rows,
        "Who may come in",
        "A condition, such as \"vip\" in user.flags; empty for every member.",
        &access,
    );
    let log = ui::saving_switch(
        state,
        r.keep_log,
        move |b, on| areas::set_room_log(b, id, on),
        Some((
            "Stop keeping a log?",
            "The lines kept so far are deleted. This cannot be undone.",
        )),
    );
    ui::row(
        &rows,
        "Keep a log",
        "Keeps what is said, for members who come in later. Turning it off deletes the log.",
        &log,
    );
    let remove = {
        let (state, split) = (state.clone(), split.clone());
        ui::remove_button(
            &state.clone(),
            &format!("the chat room {}", r.name),
            move |b| areas::room_question(b, id),
            move |b| areas::remove_room(b, id),
            move || {
                split.fill(room_items(&state), None, false);
                split
                    .detail
                    .set_child(Some(&ui::placeholder("Chat rooms", "Choose one on the left.")));
            },
        )
    };
    ui::row(&rows, "Remove the room", "Asks first.", &remove);
    split.detail.set_child(Some(&content));
}

/// Who a file counts as uploaded by, for its page.
fn uploaded_words(f: &thea_store::files::FileRow) -> String {
    f.uploader.clone().unwrap_or_else(|| {
        if f.uploaded_by.is_some() {
            "a closed account".into()
        } else {
            "the admin (found in the folder)".into()
        }
    })
}
