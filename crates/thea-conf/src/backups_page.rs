//! The Backups page (Q9): back the board up now, into one file, and
//! restore it from one; and what the scheduled backup does.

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
    let choose = thea_icons::tool("folder-open-symbolic", "Choose…", "Choose the backups folder");
    let where_ = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    where_.append(&typed);
    where_.append(&choose);
    ui::row(
        &rows,
        "Folder",
        "Where Back up now puts a backup, and the folder listed below. Keep copies somewhere other than this computer too.",
        &where_,
    );
    let with_files = gtk::CheckButton::with_label("Library files too");
    ui::row(
        &rows,
        "Library files",
        "The files in libraries inside the board folder. They can make a backup large; libraries elsewhere are never included.",
        &with_files,
    );
    let go = thea_icons::tool(
        "thea-backup-symbolic",
        "Back up now",
        "Make a backup of the whole board in the folder above",
    );
    go.add_css_class("suggested-action");
    ui::row(
        &rows,
        "Back up now",
        "Makes a backup in the folder above, now. It works while the board runs.",
        &go,
    );

    let Some(sched) = ui::read(state, backups::scheduled) else {
        return scroll.upcast();
    };
    let rows = ui::section(&content, "Scheduled backups");
    let when = gtk::Label::new(Some(&sched.when));
    when.set_xalign(0.0);
    when.set_wrap(true);
    ui::row(
        &rows,
        "When",
        "Change the time, or turn scheduled backups off, on the Scheduled jobs page (the job Back up the board).",
        &when,
    );
    let last = gtk::Label::new(Some(&sched.last));
    last.set_xalign(0.0);
    last.set_wrap(true);
    ui::row(&rows, "Last run", "", &last);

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
        let (state, typed, list, running, when, last, heading) = (
            state.clone(),
            typed.clone(),
            list.clone(),
            running.clone(),
            when.clone(),
            last.clone(),
            heading.clone(),
        );
        Rc::new(move || {
            let Some((dir, up, sched)) = ui::read(&state, |b| {
                Ok((
                    backups::folder(b, &typed.text()),
                    backups::running(b),
                    backups::scheduled(b)?,
                ))
            }) else {
                return;
            };
            when.set_text(&sched.when);
            last.set_text(&sched.last);
            running.set_visible(up);
            let mut dirs = vec![dir];
            if sched.dir != dirs[0] {
                dirs.push(sched.dir);
            }
            heading.set_text(if dirs.len() > 1 {
                "Backups in the folders"
            } else {
                "Backups in the folder"
            });
            fill(&state, &list, &dirs, up);
        })
    };
    {
        let keep = ui::saving_entry_then(
            state,
            &sched.keep.to_string(),
            "7",
            5,
            backups::set_keep,
            |b| backups::scheduled(b).ok().map(|s| s.keep.to_string()),
            || {},
        );
        keep.set_halign(gtk::Align::Start);
        ui::row(
            &rows,
            "Keep",
            "How many scheduled backups are kept: after each run the oldest past this number are deleted. Backups made with Back up now are never deleted.",
            &keep,
        );
        let files = gtk::CheckButton::with_label("Library files too");
        files.set_active(sched.library_files);
        {
            let state = state.clone();
            files.connect_toggled(move |c| {
                let on = c.is_active();
                ui::change(&state, |b| backups::set_library_files(b, on));
            });
        }
        ui::row(
            &rows,
            "Library files",
            "As for Back up now: only libraries inside the board folder, and they can make each backup large.",
            &files,
        );
        let refresh = refresh.clone();
        let folder = ui::saving_entry_then(
            state,
            &sched.folder,
            "the board's backups folder",
            40,
            backups::set_folder,
            |b| backups::scheduled(b).ok().map(|s| s.folder),
            move || refresh(),
        );
        folder.set_halign(gtk::Align::Start);
        ui::row(
            &rows,
            "Folder",
            "Where scheduled backups go; a folder named without a / is in the board folder. A folder on another disk keeps them if this one fails.",
            &folder,
        );
    }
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

/// Lists the backups in `dirs`: the folder typed above, then the scheduled
/// backups' folder when that is another.
fn fill(state: &Shared, list: &gtk::ListBox, dirs: &[PathBuf], running: bool) {
    list.remove_all();
    for dir in dirs {
        if dirs.len() > 1 {
            let heading = gtk::Label::new(Some(&format!("In {}", dir.display())));
            heading.add_css_class("caption-heading");
            heading.set_xalign(0.0);
            heading.set_margin_top(8);
            heading.set_margin_start(10);
            list.append(&heading);
        }
        fill_one(state, list, dir, running);
    }
}

fn fill_one(state: &Shared, list: &gtk::ListBox, dir: &std::path::Path, running: bool) {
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
        let restore = thea_icons::tool(
            "document-revert-symbolic",
            "Restore…",
            if running {
                "Stop the board first."
            } else {
                "Put the board back as it was in this backup. Asks first."
            },
        );
        restore.set_valign(gtk::Align::Center);
        restore.set_sensitive(b.restorable && !running);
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
