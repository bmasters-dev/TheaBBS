//! The Backups page (Q9): back the board up now, into one file, and
//! restore it from one. Nightly backups come with the scheduler (M8).

use crate::{Shared, open_board, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::path::PathBuf;
use std::rc::Rc;
use thea_conf::backups;
use thea_server::activity::Kind;

pub fn build(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Backups",
        "One file holds the whole board: its settings, database, screens, documents, certificates and mail attachments. Backing up works while the board runs; restoring needs it stopped. The two-step key (keys/secret.key) is never in a backup: keep a copy of it somewhere apart.",
    );
    let Some(start) = ui::read(state, |b| Ok(backups::default_folder(b))) else {
        return scroll.upcast();
    };

    let rows = ui::section(&content, "Back up now");
    let typed = ui::entry(&start.display().to_string(), "the board's backups folder", 40);
    let choose = gtk::Button::with_label("Choose…");
    let where_ = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    where_.append(&typed);
    where_.append(&choose);
    ui::row(
        &rows,
        "Folder",
        "Where backups go, and the folder listed below. Keep copies somewhere other than this computer too.",
        &where_,
    );
    let with_files = gtk::CheckButton::with_label("Library files too");
    ui::row(
        &rows,
        "Library files",
        "The files in libraries inside the board folder. They can make a backup large; libraries elsewhere are never included.",
        &with_files,
    );
    let go = gtk::Button::with_label("Back up now");
    go.add_css_class("suggested-action");
    go.set_halign(gtk::Align::Start);
    content.append(&go);

    let heading = gtk::Label::new(Some("Backups in the folder"));
    heading.add_css_class("heading");
    heading.set_xalign(0.0);
    content.append(&heading);
    let running = gtk::Label::new(Some(
        "The board is running: stop it (TheaBBS.sh, or Ctrl+C where it runs) to restore.",
    ));
    running.set_xalign(0.0);
    running.set_wrap(true);
    running.add_css_class("warning");
    content.append(&running);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    content.append(&list);

    let refresh: Rc<dyn Fn()> = {
        let (state, typed, list, running) = (state.clone(), typed.clone(), list.clone(), running.clone());
        Rc::new(move || {
            let Some((dir, up)) = ui::read(&state, |b| {
                Ok((backups::folder(b, &typed.text()), backups::running(b)))
            }) else {
                return;
            };
            running.set_visible(up);
            fill(&state, &list, &dir, up);
        })
    };
    refresh();
    {
        let refresh = refresh.clone();
        scroll.connect_map(move |_| refresh());
    }
    {
        let refresh = refresh.clone();
        ui::on_commit(&typed, move |_| refresh());
    }
    {
        // A folder chooser: never opened by the tests.
        let (state, typed, refresh) = (state.clone(), typed.clone(), refresh.clone());
        choose.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::builder()
                .title("Where backups go")
                .modal(true)
                .build();
            let window = state.borrow().window.clone();
            let (typed, refresh) = (typed.clone(), refresh.clone());
            dialog.select_folder(Some(&window), None::<&gtk::gio::Cancellable>, move |picked| {
                if let Ok(Some(dir)) = picked.map(|f| f.path()) {
                    typed.set_text(&dir.display().to_string());
                    refresh();
                }
            });
        });
    }
    {
        let (state, typed, with_files, refresh) =
            (state.clone(), typed.clone(), with_files.clone(), refresh.clone());
        go.connect_clicked(move |button| {
            let files = with_files.is_active();
            let Some(job) = ui::read(&state, |b| {
                backups::Job::new(b, backups::folder(b, &typed.text()), files)
            }) else {
                return;
            };
            button.set_sensitive(false);
            state.borrow().say(Ok("Backing up…".into()));
            let (state, button, refresh) = (state.clone(), button.clone(), refresh.clone());
            gtk::glib::spawn_future_local(async move {
                let r = gtk::gio::spawn_blocking(move || job.run())
                    .await
                    .unwrap_or_else(|_| Err("the backup stopped unexpectedly".into()));
                button.set_sensitive(true);
                if let Ok((file, _)) = &r
                    && let Some(b) = state.borrow().board.as_ref()
                {
                    b.note(
                        Kind::Setting,
                        None,
                        format!("backed up the board to {}", file.display()),
                    );
                }
                state.borrow().say(r.map(|(_, text)| text));
                refresh();
            });
        });
    }
    scroll.upcast()
}

fn fill(state: &Shared, list: &gtk::ListBox, dir: &std::path::Path, running: bool) {
    list.remove_all();
    let found = backups::list(dir);
    if found.is_empty() {
        let none = gtk::Label::new(Some("No backups here yet."));
        none.add_css_class("dim-label");
        none.set_margin_top(8);
        none.set_margin_bottom(8);
        list.append(&none);
        return;
    }
    for b in found {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_margin_top(6);
        row.set_margin_bottom(6);
        row.set_margin_start(10);
        row.set_margin_end(10);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
        words.set_hexpand(true);
        let name = gtk::Label::new(Some(&b.name));
        name.set_xalign(0.0);
        let about = gtk::Label::new(Some(&b.about));
        about.set_xalign(0.0);
        about.set_wrap(true);
        about.add_css_class("dim-label");
        words.append(&name);
        words.append(&about);
        row.append(&words);
        let restore = gtk::Button::with_label("Restore…");
        restore.set_valign(gtk::Align::Center);
        restore.set_sensitive(b.restorable && !running);
        if running {
            restore.set_tooltip_text(Some("Stop the board first."));
        }
        {
            let (state, file, made) = (state.clone(), b.file.clone(), b.about.clone());
            restore.connect_clicked(move |_| ask_restore(&state, file.clone(), &made));
        }
        row.append(&restore);
        list.append(&row);
    }
}

fn ask_restore(state: &Shared, file: PathBuf, about: &str) {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let detail = format!(
        "{about}.\n\nThe board's settings, database, screens and documents go back to how they were then: members, posts, mail and changes since are lost. What is there now is moved to a before-restore folder in the board folder, not deleted."
    );
    let state2 = state.clone();
    ui::confirm(
        state,
        &format!("Restore the board from {name}?"),
        &detail,
        "Restore",
        move |yes| {
            if yes {
                restore(&state2, file);
            }
        },
    );
}

fn restore(state: &Shared, file: PathBuf) {
    let Some(board) = state.borrow_mut().board.take() else {
        return;
    };
    let dir = board.dir.clone();
    board.close();
    let window = state.borrow().window.clone();
    window.set_sensitive(false);
    state.borrow().say(Ok("Restoring…".into()));
    let state = state.clone();
    gtk::glib::spawn_future_local(async move {
        let (f, d) = (file.clone(), dir.clone());
        let r = gtk::gio::spawn_blocking(move || backups::restore(&f, &d))
            .await
            .unwrap_or_else(|_| Err("the restore stopped unexpectedly".into()));
        window.set_sensitive(true);
        // Open again, restored or not: a refused restore changed nothing.
        open_board(&state, &dir);
        if r.is_ok()
            && let Some(b) = state.borrow().board.as_ref()
        {
            b.note(
                Kind::Setting,
                None,
                format!("restored the board from {}", file.display()),
            );
        }
        state.borrow().say(r);
    });
}
