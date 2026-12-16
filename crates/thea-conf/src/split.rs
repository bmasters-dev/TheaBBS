//! A list on the left and the chosen item on the right, with room under
//! the list for a "make a new one" form.

use crate::ui;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One row of the list: an id, a name and a line under it.
pub struct Item {
    pub id: i64,
    pub name: String,
    pub about: String,
}

#[derive(Clone)]
pub struct Split {
    pub body: gtk::Box,
    pub list: gtk::ListBox,
    pub detail: gtk::ScrolledWindow,
    /// Under the list.
    pub under: gtk::Box,
    ids: Rc<RefCell<Vec<i64>>>,
    quiet: Rc<Cell<bool>>,
}

impl Split {
    pub fn new(width: i32, title: &str, text: &str) -> Split {
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let under = gtk::Box::new(gtk::Orientation::Vertical, 6);
        under.set_margin_start(12);
        under.set_margin_end(12);
        under.set_margin_top(10);
        under.set_margin_bottom(12);
        let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
        left.set_width_request(width);
        // Its form's boxes stretch to its width, not the list into the pane.
        left.set_hexpand(false);
        left.append(&scroll);
        left.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        left.append(&under);
        let detail = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .hexpand(true)
            .build();
        detail.set_child(Some(&ui::placeholder(title, text)));
        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.append(&left);
        body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        body.append(&detail);
        Split {
            body,
            list,
            detail,
            under,
            ids: Rc::default(),
            quiet: Rc::default(),
        }
    }

    /// Runs `show` with the id of the row chosen.
    pub fn on_select(&self, show: impl Fn(i64) + 'static) {
        let (ids, quiet) = (self.ids.clone(), self.quiet.clone());
        self.list.connect_row_selected(move |_, row| {
            if quiet.get() {
                return;
            }
            if let Some(id) = row
                .and_then(|r| usize::try_from(r.index()).ok())
                .and_then(|i| ids.borrow().get(i).copied())
            {
                show(id);
            }
        });
    }

    /// The id of the row selected, if any.
    pub fn selected(&self) -> Option<i64> {
        let i = usize::try_from(self.list.selected_row()?.index()).ok()?;
        self.ids.borrow().get(i).copied()
    }

    /// Fills the list, selecting `keep` if it is there; whether it was.
    /// Selecting it shows it again, unless `quiet` (when only the list's
    /// words changed and the item's pane is fine as it is).
    pub fn fill(&self, items: Vec<Item>, keep: Option<i64>, quiet: bool) -> bool {
        self.quiet.set(true);
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
        }
        self.ids.borrow_mut().clear();
        for i in items {
            let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
            row.set_margin_start(12);
            row.set_margin_end(12);
            row.set_margin_top(8);
            row.set_margin_bottom(8);
            let name = gtk::Label::new(Some(&i.name));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            row.append(&name);
            if !i.about.is_empty() {
                let small = gtk::Label::new(Some(&i.about));
                small.set_xalign(0.0);
                small.set_ellipsize(gtk::pango::EllipsizeMode::End);
                small.add_css_class("dim-label");
                small.add_css_class("caption");
                row.append(&small);
            }
            self.list.append(&row);
            self.ids.borrow_mut().push(i.id);
        }
        self.quiet.set(quiet);
        let at = keep.and_then(|k| self.ids.borrow().iter().position(|&i| i == k));
        let row = at
            .and_then(|i| i32::try_from(i).ok())
            .and_then(|i| self.list.row_at_index(i));
        self.list.select_row(row.as_ref());
        self.quiet.set(false);
        if !quiet && let Some(r) = &row {
            r.grab_focus();
        }
        row.is_some()
    }
}
