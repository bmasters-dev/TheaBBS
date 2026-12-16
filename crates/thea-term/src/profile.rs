//! The About you window (accounts.md §2): the member's picture, where
//! they are, a line about them, and the profile fields the admin defined,
//! each with the control its kind needs. Saved all at once; the picture
//! goes on its own.

use crate::gallery;
use crate::gtk_ui::{Here, column, label, pad, row, text_of, tool};
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, imageops::FilterType};
use std::io::Cursor;
use thea_proto::profile::{FieldForm, FieldKind, MAX_PICTURE, ProfileAsk, ProfileNews};

/// The biggest file the terminal will look at for a picture.
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// How the picture is shown here, in pixels.
const SHOWN: i32 = 160;

#[derive(Debug, Default)]
pub struct ProfileWin {
    location: String,
    about: String,
    fields: Vec<FieldForm>,
    picture: Option<Vec<u8>>,
    hidden: bool,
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
                picture,
                hidden,
            } => {
                self.location = location;
                self.about = about;
                self.fields = fields;
                self.picture = picture;
                self.hidden = hidden;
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

    fn send_picture(&mut self, bytes: Vec<u8>) {
        self.saving = true;
        self.notice = Some(("Sending the picture\u{2026}".into(), false));
        self.outbox.push(ProfileAsk::Picture(bytes));
    }

    fn remove_picture(&mut self) {
        self.saving = true;
        self.notice = None;
        self.outbox.push(ProfileAsk::RemovePicture);
    }
}

/// What to send for the picture in this file: as it is if it is small
/// enough, otherwise made smaller (the board makes its own square one of
/// it either way). Turned the way the camera says, as making it smaller
/// drops that note.
pub fn shrink(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let unreadable =
        || "That is not a picture the terminal can read (PNG, JPEG, GIF, WebP or BMP).".to_string();
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    if reader.format().is_none() {
        return Err(unreadable());
    }
    if bytes.len() <= MAX_PICTURE {
        return Ok(bytes.to_vec());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(1024 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| unreadable())?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|_| unreadable())?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    for side in [1024, 512, 256] {
        let small = if img.width() > side || img.height() > side {
            img.resize(side, side, FilterType::Triangle)
        } else {
            img.clone()
        };
        let mut out = Cursor::new(Vec::new());
        let done = if small.color().has_alpha() {
            small.write_to(&mut out, image::ImageFormat::Png)
        } else {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&small.to_rgb8())
        };
        done.map_err(|e| format!("The terminal could not make the picture smaller: {e}"))?;
        if out.get_ref().len() <= MAX_PICTURE {
            return Ok(out.into_inner());
        }
    }
    Err("That picture stays too big even made smaller.".into())
}

/// Asks for a picture file, then sends it.
fn choose_picture(here: Here<ProfileWin>, parent: Option<gtk::Window>) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Pictures"));
    for m in ["image/png", "image/jpeg", "image/gif", "image/webp", "image/bmp"] {
        filter.add_mime_type(m);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title("Choose your picture")
        .modal(true)
        .filters(&filters)
        .build();
    dialog.open(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
        let file = match r {
            Ok(file) => file,
            Err(e) if e.matches(gtk::DialogError::Dismissed) => return,
            Err(e) => {
                let why = format!("The file chooser did not open: {e}.");
                return here.run(|s| s.notice = Some((why, true)));
            }
        };
        let Some(path) = file.path() else { return };
        glib::spawn_future_local(async move {
            let made = gio::spawn_blocking(move || {
                let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if size > MAX_FILE {
                    return Err(format!("That file is too big: at most {} MB.", MAX_FILE >> 20));
                }
                shrink(&std::fs::read(&path).map_err(|e| e.to_string())?)
            })
            .await;
            match made {
                Ok(Ok(bytes)) => here.run(|s| s.send_picture(bytes)),
                Ok(Err(why)) => here.run(|s| s.notice = Some((why, true))),
                Err(_) => {
                    here.run(|s| s.notice = Some(("The terminal could not read that picture.".into(), true)))
                }
            }
        });
    });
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
    picture: gtk::Image,
    no_picture: gtk::Label,
    remove: gtk::Button,
    hidden: gtk::Label,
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
            "What other members see when they find you in Search. Fields marked \u{201c}admin only\u{201d} are seen by you and the admin alone.",
            &["dim-label"],
        ));
        let hidden = label(
            "Members reported your profile, so other members do not see it until the admin has looked at it.",
            &["error"],
        );
        hidden.set_visible(false);
        root.append(&hidden);
        let top = row(14);
        let frame = gtk::Overlay::new();
        let picture = gtk::Image::builder().pixel_size(SHOWN).build();
        frame.set_child(Some(&picture));
        let no_picture = label("No picture", &["dim-label"]);
        frame.add_overlay(&no_picture);
        frame.set_halign(gtk::Align::Start);
        frame.add_css_class("card");
        top.append(&frame);
        let side = column(8);
        side.set_valign(gtk::Align::Center);
        side.append(&label(
            "Your picture: any photo or drawing. The board makes a square of its middle and keeps nothing else of the file.",
            &["dim-label"],
        ));
        let choose = tool(
            "insert-image-symbolic",
            "Choose a picture\u{2026}",
            "Any photo or drawing from this computer",
            || {},
        );
        {
            let here = here.clone();
            choose.connect_clicked(move |b| {
                choose_picture(here.clone(), b.root().and_downcast::<gtk::Window>());
            });
        }
        let remove = tool("thea-remove-picture-symbolic", "Remove the picture", "", || {});
        {
            let here = here.clone();
            remove.connect_clicked(move |_| here.run(ProfileWin::remove_picture));
        }
        let both = row(8);
        both.append(&choose);
        both.append(&remove);
        side.append(&both);
        top.append(&side);
        root.append(&top);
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
        let save = thea_icons::tool("document-save-symbolic", "Save", "Save your profile");
        save.add_css_class("suggested-action");
        save.set_halign(gtk::Align::End);
        root.append(&save);
        let v = View {
            here,
            picture,
            no_picture,
            remove,
            hidden,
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
        self.remove.set_sensitive(!s.saving && s.picture.is_some());
        if self.drawn == Some(s.form) {
            return;
        }
        self.drawn = Some(s.form);
        self.rebuild(s);
    }

    /// Lays the form out again from what the board sent.
    fn rebuild(&self, s: &ProfileWin) {
        let texture = s.picture.as_deref().and_then(gallery::texture);
        self.no_picture.set_visible(texture.is_none());
        self.picture.set_paintable(texture.as_ref());
        self.picture.set_size_request(SHOWN, SHOWN);
        self.hidden.set_visible(s.hidden);
        while let Some(c) = self.grid.first_child() {
            self.grid.remove(&c);
        }
        let mut y = 0;
        let mut put = |name: &str, help: &str, admin_only: bool, w: &gtk::Widget| {
            let names = column(2);
            let n = label(name, &[]);
            n.set_xalign(1.0);
            names.append(&n);
            if admin_only {
                let only = label("admin only", &["dim-label", "caption"]);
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
            put(&f.label, &f.help, f.admin_only, &widget);
            controls.push((f.key.clone(), control));
        }
        if s.fields.is_empty() {
            let none = row(0);
            none.append(&label(
                "The admin has not added any other fields.",
                &["dim-label"],
            ));
            self.grid.attach(&none, 1, y, 1, 1);
        }
        *self.controls.borrow_mut() = controls;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage};

    #[test]
    fn a_big_photo_is_made_small_enough_to_send() {
        // Noise does not compress: a big photo-like picture.
        let mut n: u32 = 1;
        let img = RgbImage::from_fn(2000, 1500, |_, _| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            Rgb([(n >> 16) as u8, (n >> 8) as u8, n as u8])
        });
        let mut png = Cursor::new(Vec::new());
        img.write_to(&mut png, ImageFormat::Png).expect("png");
        let png = png.into_inner();
        assert!(png.len() > MAX_PICTURE);
        let sent = shrink(&png).expect("made smaller");
        assert!(sent.len() <= MAX_PICTURE);
        let back = image::load_from_memory(&sent).expect("readable");
        assert!(back.width() <= 1024 && back.width() * 3 == back.height() * 4 || back.width() <= 512);
        // Small pictures go as they are; what is not one is refused.
        assert_eq!(shrink(&sent).expect("as is"), sent);
        assert!(shrink(b"not a picture at all").is_err());
    }
}
