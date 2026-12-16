//! The Documents and screens page: every screen checked as thea-view
//! checks it, every document checked, and Markdown files imported as
//! documents.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_conf::documents as docs;

pub fn build(state: &Shared) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    fill(state, &holder);
    // Screens and documents change on disk: read them again on each visit.
    {
        let state = state.clone();
        holder.connect_map(move |h| fill(&state, h));
    }
    holder.upcast()
}

/// A short list of problems for a row's help: the first few, then a count.
fn problems_text(problems: &[String]) -> String {
    const SHOWN: usize = 4;
    let mut lines: Vec<String> = problems.iter().take(SHOWN).cloned().collect();
    if problems.len() > SHOWN {
        lines.push(format!(
            "and {} more (thea-view lists them all)",
            problems.len() - SHOWN
        ));
    }
    lines.join("\n")
}

fn verdict(problems: usize) -> gtk::Label {
    let l = gtk::Label::new(Some(&match problems {
        0 => "checks clean".to_string(),
        1 => "1 problem".to_string(),
        n => format!("{n} problems"),
    }));
    if problems > 0 {
        l.add_css_class("error");
    } else {
        l.add_css_class("dim-label");
    }
    l
}

/// (Re)builds the page in `holder`.
fn fill(state: &Shared, holder: &gtk::Box) {
    while let Some(c) = holder.first_child() {
        holder.remove(&c);
    }
    let (scroll, content) = ui::page(
        "Documents and screens",
        "Screens are what members see; documents are the pages of text screens open with Document(name: ...). Both are files in the board's folders, read again each time you come here.",
    );
    scroll.set_vexpand(true);
    holder.append(&scroll);

    // ----- screens -----
    let screens_dir = ui::read(state, docs::screens_dir);
    let rows = ui::section(&content, "Screens");
    let open = thea_icons::tool(
        "thea-view-symbolic",
        "Open thea-view",
        "Look through the screens as members see them",
    );
    {
        let (state, dir) = (state.clone(), screens_dir.clone());
        open.connect_clicked(move |_| {
            let Some(dir) = &dir else { return };
            let r = std::process::Command::new(docs::viewer())
                .arg(dir)
                .spawn()
                .map(|mut child| {
                    // Waited for, so it leaves nothing behind when closed.
                    std::thread::spawn(move || child.wait());
                    "thea-view is opening the screens.".to_string()
                })
                .map_err(|e| format!("thea-view: {e}"));
            state.borrow().say(r);
        });
    }
    let build = thea_icons::tool(
        "applications-graphics-symbolic",
        "Screen builder",
        "Make and change screens in a window, as members will see them",
    );
    build.add_css_class("suggested-action");
    {
        let state = state.clone();
        build.connect_clicked(move |_| open_builder(&state, None));
    }
    let both = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    both.append(&build);
    both.append(&open);
    ui::row(
        &rows,
        "The screens folder",
        &screens_dir
            .as_ref()
            .map_or(String::new(), |d| d.display().to_string()),
        &both,
    );
    let screens = ui::read(state, docs::screens).unwrap_or_default();
    if screens.is_empty() {
        ui::row(&rows, "No screens", "", &gtk::Label::new(None));
    }
    for s in &screens {
        let right = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        right.append(&verdict(s.problems.len()));
        let (icon, label, tip) = if s.packed {
            (
                "folder-symbolic",
                "Make a folder",
                "Unpack it into a folder, to edit screen.ron and its pictures by hand",
            )
        } else {
            (
                "package-x-generic-symbolic",
                "Make one file",
                "Pack it into one file, as the screen builder keeps screens",
            )
        };
        let button = thea_icons::tool(icon, label, tip);
        {
            let (state, holder, name, packed) = (state.clone(), holder.clone(), s.name.clone(), s.packed);
            button.connect_clicked(move |_| {
                let r = state.borrow().board.as_ref().map_or_else(
                    || Err("No board open.".into()),
                    |b| docs::set_packed(b, &name, !packed),
                );
                fill(&state, &holder);
                state.borrow().say(r);
            });
        }
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.append(&button);
        let edit = thea_icons::tool("document-edit-symbolic", "Edit", "Open it in the screen builder");
        {
            let (state, name) = (state.clone(), s.name.clone());
            edit.connect_clicked(move |_| open_builder(&state, Some(&name)));
        }
        buttons.append(&edit);
        right.append(&buttons);
        ui::row(&rows, &s.name, &problems_text(&s.problems), &right);
    }

    // ----- documents -----
    let documents_dir = ui::read(state, docs::documents_dir);
    let rows = ui::section(&content, "Documents");
    ui::row(
        &rows,
        "The documents folder",
        &documents_dir
            .as_ref()
            .map_or(String::new(), |d| d.display().to_string()),
        &gtk::Label::new(None),
    );
    let list = ui::read(state, docs::documents).unwrap_or_default();
    if list.is_empty() {
        ui::row(
            &rows,
            "No documents yet",
            "Import one below.",
            &gtk::Label::new(None),
        );
    }
    for d in &list {
        let problems: Vec<String> = d.problem.iter().cloned().collect();
        ui::row(
            &rows,
            &d.name,
            &problems_text(&problems),
            &verdict(problems.len()),
        );
    }

    // ----- import -----
    let rows = ui::section(&content, "Import a document from Markdown");
    let file = ui::entry("", "/path/to/file.md", 30);
    let choose = thea_icons::tool(
        "document-open-symbolic",
        "Choose…",
        "Choose a Markdown file to import",
    );
    let name = ui::entry("", "such as rules or news/today", 20);
    {
        // The name follows the file's, unless another one was typed.
        let name = name.clone();
        let filled = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        file.connect_changed(move |f| {
            let stem = std::path::Path::new(f.text().as_str())
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.text().is_empty() || *name.text() == *filled.borrow() {
                name.set_text(&stem);
                *filled.borrow_mut() = stem;
            }
        });
    }
    {
        let (state, file) = (state.clone(), file.clone());
        choose.connect_clicked(move |_| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Markdown"));
            filter.add_suffix("md");
            filter.add_suffix("markdown");
            filter.add_suffix("txt");
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let dialog = gtk::FileDialog::builder()
                .title("A Markdown file to import")
                .filters(&filters)
                .modal(true)
                .build();
            let window = state.borrow().window.clone();
            let file = file.clone();
            dialog.open(Some(&window), None::<&gtk::gio::Cancellable>, move |r| {
                if let Ok(Some(p)) = r.map(|f| f.path()) {
                    file.set_text(&p.to_string_lossy());
                }
            });
        });
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&file);
    line.append(&choose);
    ui::row(
        &rows,
        "Markdown file",
        "Headings, **bold**, lists, links, and pictures from the documents folder's pictures.",
        &line,
    );
    let replace = gtk::CheckButton::with_label("write over one already there");
    let import = thea_icons::tool(
        "thea-import-symbolic",
        "Import",
        "Make the document from the Markdown file, under the name given",
    );
    import.add_css_class("suggested-action");
    {
        let (state, holder) = (state.clone(), holder.clone());
        let (file, name, replace) = (file.clone(), name.clone(), replace.clone());
        import.connect_clicked(move |_| {
            let path = std::path::PathBuf::from(file.text().trim());
            let n = name.text().to_string();
            let over = replace.is_active();
            if ui::change(&state, |b| docs::import(b, &path, &n, over)) {
                let (state, holder) = (state.clone(), holder.clone());
                // Keep the status: rebuilding does not touch it. Nor the
                // place on the page (C24).
                gtk::glib::idle_add_local_once(move || {
                    let scrolled = |h: &gtk::Box| h.first_child().and_downcast::<gtk::ScrolledWindow>();
                    let at = scrolled(&holder).map(|s| s.vadjustment().value());
                    fill(&state, &holder);
                    if let (Some(at), Some(s)) = (at, scrolled(&holder)) {
                        // Once the new page has its height.
                        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
                            s.vadjustment().set_value(at);
                        });
                    }
                });
            }
        });
    }
    // The name, then the form's own choice and its button, on one line.
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&name);
    line.append(&replace);
    line.append(&import);
    ui::row(
        &rows,
        "Document name",
        "What screens open it by. Letters, digits, _ and -, with / for a folder.",
        &line,
    );
}

/// Opens the screen builder on this board, at `screen` if one is named.
fn open_builder(state: &Shared, screen: Option<&str>) {
    let Some(dir) = state.borrow().board.as_ref().map(|b| b.dir.clone()) else {
        return;
    };
    let mut cmd = std::process::Command::new(docs::builder());
    cmd.arg(&dir);
    if let Some(s) = screen {
        cmd.arg(s);
    }
    let r = cmd
        .spawn()
        .map(|mut child| {
            // Waited for, so it leaves nothing behind when closed.
            std::thread::spawn(move || child.wait());
            match screen {
                Some(s) => format!("The screen builder is opening {s}."),
                None => "The screen builder is opening.".to_string(),
            }
        })
        .map_err(|e| format!("thea-build: {e}"));
    state.borrow().say(r);
}
