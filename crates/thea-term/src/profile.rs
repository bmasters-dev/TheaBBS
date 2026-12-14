//! The About you window (accounts.md §2a): where the member is, a line
//! about them, and the profile fields the sysop defined, each with the
//! control its kind needs. Saved all at once.

use crate::gtk_ui::{Here, column, label, pad, row, text_of};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_proto::profile::{FieldForm, FieldKind, ProfileAsk, ProfileNews};

#[derive(Debug, Default)]
pub struct ProfileWin {
    location: String,
    about: String,
    fields: Vec<FieldForm>,
    /// Goes up when the board sends the form, for the window to rebuild.
    form: u64,
    /// What the last save said, and whether it was refused.
    notice: Option<(String, bool)>,
    saving: bool,
    pub outbox: Vec<ProfileAsk>,
}

impl ProfileWin {
    pub fn news(&mut self, n: ProfileNews) {
        match n {
            ProfileNews::Form {
                location,
                about,
                fields,
            } => {
                self.location = location;
                self.about = about;
                self.fields = fields;
                self.form += 1;
            }
            ProfileNews::Saved(text) => {
                self.saving = false;
                self.notice = Some((text, false));
            }
            ProfileNews::Refused(why) => {
                self.saving = false;
                self.notice = Some((why, true));
            }
        }
    }

    fn save(&mut self, location: String, about: String, values: Vec<(String, String)>) {
        self.saving = true;
        self.notice = None;
        self.outbox.push(ProfileAsk::Save {
            location,
            about,
            values,
        });
    }
}

// ----- the window (GTK4) -------------------------------------------------------

/// "Not said" first in yes/no and choice lists.
const NOT_SAID: &str = "(not said)";

/// One field's control, read back when saving.
#[derive(Debug)]
enum Control {
    Line(gtk::Entry),
    Paragraph(gtk::TextView),
    /// The list's words, "(not said)" first.
    Pick(gtk::DropDown, Vec<String>),
}

impl Control {
    fn value(&self) -> String {
        match self {
            Control::Line(e) => e.text().to_string(),
            Control::Paragraph(v) => text_of(v),
            Control::Pick(d, words) => match d.selected() {
                0 => String::new(),
                n => words.get(n as usize).cloned().unwrap_or_default(),
            },
        }
    }
}

#[derive(Debug)]
pub struct View {
    here: Here<ProfileWin>,
    grid: gtk::Grid,
    notice: gtk::Label,
    save: gtk::Button,
    location: gtk::Entry,
    about: gtk::Entry,
    controls: std::rc::Rc<std::cell::RefCell<Vec<(String, Control)>>>,
    drawn: Option<u64>,
}

fn entry(text: &str, hint: &str, max: i32) -> gtk::Entry {
    gtk::Entry::builder()
        .text(text)
        .placeholder_text(hint)
        .max_length(max)
        .hexpand(true)
        .build()
}

fn pick(words: Vec<String>, value: &str) -> Control {
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let d = gtk::DropDown::from_strings(&refs);
    d.set_halign(gtk::Align::Start);
    let at = words
        .iter()
        .position(|w| !value.is_empty() && w.eq_ignore_ascii_case(value))
        .unwrap_or(0);
    d.set_selected(at as u32);
    Control::Pick(d, words)
}

impl View {
    pub fn new(here: Here<ProfileWin>) -> (View, gtk::Widget) {
        let root = column(10);
        pad(&root, 14);
        root.append(&label(
            "What other members see when they find you in Search. Fields marked \u{201c}sysop only\u{201d} are seen by you and the sysop alone.",
            &["dim-label"],
        ));
        let grid = gtk::Grid::builder().row_spacing(10).column_spacing(14).build();
        root.append(
            &gtk::ScrolledWindow::builder()
                .child(&grid)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let notice = label("", &[]);
        notice.set_visible(false);
        root.append(&notice);
        let save = gtk::Button::with_label("Save");
        save.add_css_class("suggested-action");
        save.set_halign(gtk::Align::End);
        root.append(&save);
        let v = View {
            here,
            grid,
            notice,
            save,
            location: entry("", "a town, a state or a country", 40),
            about: entry("", "a line about you", 160),
            controls: Default::default(),
            drawn: None,
        };
        {
            let (here, location, about, controls) = (
                v.here.clone(),
                v.location.clone(),
                v.about.clone(),
                v.controls.clone(),
            );
            v.save.connect_clicked(move |_| {
                let values: Vec<(String, String)> = controls
                    .borrow()
                    .iter()
                    .map(|(k, c)| (k.clone(), c.value()))
                    .collect();
                let (l, a) = (location.text().to_string(), about.text().to_string());
                here.run(move |s| s.save(l, a, values));
            });
        }
        (v, root.upcast())
    }

    pub fn refresh(&mut self, s: &mut ProfileWin) {
        match &s.notice {
            Some((text, bad)) => {
                self.notice.set_text(text);
                self.notice.set_visible(true);
                if *bad {
                    self.notice.add_css_class("error");
                } else {
                    self.notice.remove_css_class("error");
                }
            }
            None => self.notice.set_visible(false),
        }
        self.save.set_sensitive(!s.saving);
        if self.drawn == Some(s.form) {
            return;
        }
        self.drawn = Some(s.form);
        self.rebuild(s);
    }

    /// Lays the form out again from what the board sent.
    fn rebuild(&self, s: &ProfileWin) {
        while let Some(c) = self.grid.first_child() {
            self.grid.remove(&c);
        }
        let mut y = 0;
        let mut put = |name: &str, help: &str, sysop_only: bool, w: &gtk::Widget| {
            let names = column(2);
            let n = label(name, &[]);
            n.set_xalign(1.0);
            names.append(&n);
            if sysop_only {
                let only = label("sysop only", &["dim-label", "caption"]);
                only.set_xalign(1.0);
                names.append(&only);
            }
            names.set_valign(gtk::Align::Start);
            self.grid.attach(&names, 0, y, 1, 1);
            let right = column(2);
            right.append(w);
            if !help.is_empty() {
                right.append(&label(help, &["dim-label", "caption"]));
            }
            self.grid.attach(&right, 1, y, 1, 1);
            y += 1;
        };
        self.location.set_text(&s.location);
        self.about.set_text(&s.about);
        put("Where you are", "", false, &self.location.clone().upcast());
        put("About you", "", false, &self.about.clone().upcast());
        let mut controls = Vec::new();
        for f in &s.fields {
            let control = match &f.kind {
                FieldKind::Text => Control::Line(entry(&f.value, "", 100)),
                FieldKind::Number => {
                    let e = entry(&f.value, "a number", 20);
                    e.set_input_purpose(gtk::InputPurpose::Number);
                    e.set_hexpand(false);
                    e.set_width_chars(12);
                    Control::Line(e)
                }
                FieldKind::Date => {
                    let e = entry(&f.value, "year-month-day, like 1984-03-14", 10);
                    e.set_hexpand(false);
                    e.set_width_chars(14);
                    Control::Line(e)
                }
                FieldKind::Paragraph => {
                    let v = gtk::TextView::builder()
                        .wrap_mode(gtk::WrapMode::WordChar)
                        .accepts_tab(false)
                        .left_margin(6)
                        .right_margin(6)
                        .top_margin(4)
                        .bottom_margin(4)
                        .build();
                    v.buffer().set_text(&f.value);
                    Control::Paragraph(v)
                }
                FieldKind::YesNo => pick(vec![NOT_SAID.into(), "Yes".into(), "No".into()], &f.value),
                FieldKind::Choice(choices) => {
                    let mut words = vec![NOT_SAID.to_string()];
                    words.extend(choices.iter().cloned());
                    pick(words, &f.value)
                }
            };
            let widget: gtk::Widget = match &control {
                Control::Line(e) => e.clone().upcast(),
                Control::Paragraph(v) => gtk::ScrolledWindow::builder()
                    .child(v)
                    .min_content_height(90)
                    .hexpand(true)
                    .has_frame(true)
                    .build()
                    .upcast(),
                Control::Pick(d, _) => d.clone().upcast(),
            };
            put(&f.label, &f.help, f.sysop_only, &widget);
            controls.push((f.key.clone(), control));
        }
        if s.fields.is_empty() {
            let none = row(0);
            none.append(&label(
                "The sysop has not added any other fields.",
                &["dim-label"],
            ));
            self.grid.attach(&none, 1, y, 1, 1);
        }
        *self.controls.borrow_mut() = controls;
    }
}
