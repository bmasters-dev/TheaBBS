//! Slot windows (terminal.md §1, protocol.md §6): each slot is its own
//! desktop window (D-28), drawn by the terminal from typed data.

use crate::chat::ChatWin;
use crate::editor::Env;
use crate::files::FilesWin;
use crate::forums::ForumWin;
use crate::gtk_ui::{Here, act, column, label, pad, row, set_text, tool};
use crate::keys::Keys;
use crate::mail::MailWin;
use crate::private::PrivateWin;
use crate::reader::Reader;
use gtk::prelude::*;
use gtk4 as gtk;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thea_proto::msg::{OnlineVisitor, SlotKind};

/// One open slot.
#[derive(Debug)]
pub struct SlotWin {
    pub kind: SlotKind,
    pub title: String,
    /// Bring the window to the front on the next frame.
    pub focus: bool,
    /// For `WhosOnline`.
    pub who: Vec<OnlineVisitor>,
    /// When `who` came: "On for" counts on from there (B5).
    pub who_at: std::time::Instant,
    /// For `Document`, once its text has come.
    pub reader: Option<Reader>,
    /// For `Document`: the text could not be shown, and why.
    pub broken: Option<String>,
    /// For `Forums`.
    pub forum: Option<ForumWin>,
    /// For `Libraries`.
    pub files: Option<FilesWin>,
    /// For `Chat`.
    pub chat: Option<ChatWin>,
    /// For `Mail`.
    pub mail: Option<MailWin>,
    /// For `Private`.
    pub private: Option<PrivateWin>,
    /// For `Search`.
    pub search: Option<crate::search::SearchWin>,
    pub profile: Option<crate::profile::ProfileWin>,
    /// For `Admin`.
    pub admin: Option<crate::admin::AdminWin>,
    /// For `AddOn`: the screen it shows, once drawn.
    pub addon: Option<(thea_proto::msg::ScreenHash, thea_screen::resolve::ResolvedScreen)>,
    /// For `AddOn`: the pictures it shows, as they come (interface 1.1).
    pub pictures: BTreeMap<thea_screen::resolve::AssetHash, std::sync::Arc<Vec<u8>>>,
    /// For `WhosOnline`: the connection to page, once a Page button is pressed,
    /// and the note to send with it.
    pub page: Option<u32>,
    pub note: String,
    /// For `AddOn`, protocol 1.5: shown in the box for this add-on on the
    /// main screen (D-119) rather than in a window of its own.
    pub place: Option<String>,
    /// That box's contents, once shown there.
    boxed: Option<Boxed>,
    /// Its desktop window, once shown.
    frame: Option<Frame>,
}

/// An add-on's window shown in its box on the main screen (D-119): its
/// view, with a button that takes it out into a window of its own.
struct Boxed {
    holder: gtk::Overlay,
    view: AddOnView,
}

impl std::fmt::Debug for Boxed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Boxed").field("view", &self.view).finish()
    }
}

impl Boxed {
    fn new(channel: u32, title: &str) -> Option<Boxed> {
        let view = AddOnView::new(channel)?;
        let holder = gtk::Overlay::builder()
            .child(&view.area.widget)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .overflow(gtk::Overflow::Hidden)
            .build();
        let out = gtk::Button::builder()
            .icon_name("window-new-symbolic")
            .tooltip_text(format!("Open {title} in a window of its own"))
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_top(4)
            .margin_end(4)
            .focusable(false)
            .build();
        out.add_css_class("osd");
        out.add_css_class("circular");
        out.update_property(&[gtk::accessible::Property::Label(&format!(
            "Open {title} in its own window"
        ))]);
        out.connect_clicked(move |_| act(|a| a.pop_out(channel)));
        holder.add_overlay(&out);
        Some(Boxed { holder, view })
    }
}

/// A slot's desktop window and what is in it.
#[derive(Debug)]
struct Frame {
    window: gtk::Window,
    /// The window's child: the body, with notices over it (C20).
    overlay: gtk::Overlay,
    toasts: gtk::Box,
    drawn_toasts: Vec<String>,
    body: Body,
}

#[derive(Debug)]
enum Body {
    Who(WhoView),
    Search(crate::search::View),
    Profile(crate::profile::View),
    Admin(crate::admin::View),
    Document(crate::reader::ReaderView),
    Transfers(crate::transfers::View),
    Chat(crate::chat::View),
    Private(crate::private::View),
    Forums(Box<crate::forums::View>),
    Mail(Box<crate::mail::View>),
    Files(Box<crate::files::View>),
    AddOn(AddOnView),
    /// A word in place of the contents ("Opening…").
    Words(gtk::Label),
}

impl Drop for SlotWin {
    fn drop(&mut self) {
        if let Some(f) = self.frame.take() {
            f.window.destroy();
        }
        if let Some(b) = self.boxed.take()
            && let Some(parent) = b.holder.parent().and_downcast::<gtk::Overlay>()
        {
            parent.remove_overlay(&b.holder);
        }
    }
}

impl SlotWin {
    /// Its desktop window, once shown.
    pub fn window(&self) -> Option<gtk::Window> {
        self.frame.as_ref().map(|f| f.window.clone())
    }

    pub fn new(kind: SlotKind, title: String) -> SlotWin {
        SlotWin {
            kind,
            title,
            focus: false,
            who: Vec::new(),
            who_at: std::time::Instant::now(),
            reader: None,
            broken: None,
            forum: None,
            files: None,
            chat: None,
            mail: None,
            private: None,
            search: None,
            profile: None,
            admin: None,
            addon: None,
            pictures: BTreeMap::new(),
            page: None,
            note: String::new(),
            place: None,
            boxed: None,
            frame: None,
        }
    }

    /// For an add-on shown in a box on the main screen: the add-on's name
    /// and the box's contents, to lay over the screen there.
    pub fn boxed(&self) -> Option<(&str, &gtk::Widget)> {
        let name = self.place.as_deref()?;
        Some((name, self.boxed.as_ref()?.holder.upcast_ref()))
    }

    /// Brings a boxed add-on up to date (D-119), in place of a window: a
    /// window it had closes, and a box it had goes when it is taken out.
    /// Whether it is boxed.
    fn show_boxed(&mut self, channel: u32) -> bool {
        if self.place.is_none() || self.kind != SlotKind::AddOn {
            if let Some(b) = self.boxed.take()
                && let Some(parent) = b.holder.parent().and_downcast::<gtk::Overlay>()
            {
                parent.remove_overlay(&b.holder);
            }
            return false;
        }
        if let Some(f) = self.frame.take() {
            f.window.destroy();
        }
        if self.boxed.is_none() {
            self.boxed = Boxed::new(channel, &self.title);
        }
        if let (Some(b), Some((hash, screen))) = (&mut self.boxed, &self.addon) {
            b.view.refresh(*hash, screen, &self.pictures);
        }
        if std::mem::take(&mut self.focus)
            && let Some(b) = &self.boxed
        {
            b.view.area.widget.grab_focus();
        }
        true
    }

    /// Shows the window (opening it the first time at `size`) and brings
    /// it up to date; its size now, to remember.
    pub fn show(
        &mut self,
        channel: u32,
        title: &str,
        size: [f32; 2],
        env: &mut Env,
        keys: Option<&mut Keys>,
        transfers: Option<&mut crate::transfers::Transfers>,
    ) -> Option<[f32; 2]> {
        let mut keys = keys;
        if let Some(p) = &mut self.private {
            p.tick(env, keys.as_deref_mut());
        }
        if self.show_boxed(channel) {
            return None;
        }
        let frame = self.frame.get_or_insert_with(|| Frame::new(channel, size));
        if frame.window.title().as_deref() != Some(title) {
            frame.window.set_title(Some(title));
        }
        if std::mem::take(&mut self.focus) {
            frame.window.present();
        }
        match self.kind {
            SlotKind::WhosOnline => {
                if !matches!(frame.body, Body::Who(_)) {
                    let (view, root) = WhoView::new(crate::App::slot_here(channel));
                    frame.overlay.set_child(Some(&root));
                    frame.body = Body::Who(view);
                }
                if let Body::Who(v) = &mut frame.body {
                    v.refresh(&self.who, self.who_at, &self.note);
                }
            }
            SlotKind::Search => {
                if let Some(s) = &mut self.search {
                    if !matches!(frame.body, Body::Search(_)) {
                        let here = crate::App::slot_part(channel, |w| w.search.as_mut());
                        let (view, root) = crate::search::View::new(here);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Search(view);
                    }
                    if let Body::Search(v) = &mut frame.body {
                        v.refresh(s);
                    }
                }
            }
            SlotKind::Profile => {
                if let Some(s) = &mut self.profile {
                    if !matches!(frame.body, Body::Profile(_)) {
                        let here = crate::App::slot_part(channel, |w| w.profile.as_mut());
                        let (view, root) = crate::profile::View::new(here);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Profile(view);
                    }
                    if let Body::Profile(v) = &mut frame.body {
                        v.refresh(s);
                    }
                }
            }
            SlotKind::Transfers => match transfers {
                Some(t) => {
                    if !matches!(frame.body, Body::Transfers(_)) {
                        let here = crate::gtk_ui::Here::new(|a: &mut crate::App| {
                            a.online.as_mut()?.transfers.as_mut()
                        });
                        let (view, root) = crate::transfers::View::new(here);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Transfers(view);
                    }
                    if let Body::Transfers(v) = &mut frame.body {
                        v.refresh(t);
                    }
                }
                None => frame.words("Sign in to transfer files."),
            },
            SlotKind::Chat => match &mut self.chat {
                Some(c) => {
                    if !matches!(frame.body, Body::Chat(_)) {
                        let here = crate::App::slot_part(channel, |w| w.chat.as_mut());
                        let (view, root) = crate::chat::View::new(here, channel);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Chat(view);
                    }
                    if let Body::Chat(v) = &mut frame.body {
                        v.refresh(c, env);
                    }
                }
                None => frame.words("Opening\u{2026}"),
            },
            SlotKind::Private => match &mut self.private {
                Some(p) => {
                    if !matches!(frame.body, Body::Private(_)) {
                        let here = crate::App::slot_part(channel, |w| w.private.as_mut());
                        let (view, root) = crate::private::View::new(here);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Private(view);
                    }
                    if let Body::Private(v) = &mut frame.body {
                        v.refresh(p, env, keys.as_deref());
                    }
                }
                None => frame.words("Opening\u{2026}"),
            },
            SlotKind::Mail => match &mut self.mail {
                Some(m) => {
                    m.tick(env, keys, transfers);
                    if !matches!(frame.body, Body::Mail(_)) {
                        let here = crate::App::slot_part(channel, |w| w.mail.as_mut());
                        let (view, root) = crate::mail::View::new(here);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Mail(Box::new(view));
                    }
                    if let Body::Mail(v) = &mut frame.body {
                        v.refresh(m, env);
                    }
                }
                None => frame.words("Opening\u{2026}"),
            },
            SlotKind::Libraries => match &mut self.files {
                Some(f) => {
                    f.tick(env);
                    if !matches!(frame.body, Body::Files(_)) {
                        let here = crate::App::slot_part(channel, |w| w.files.as_mut());
                        let (view, root) = crate::files::View::new(here);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Files(Box::new(view));
                    }
                    if let Body::Files(v) = &mut frame.body {
                        v.refresh(f, env);
                    }
                }
                None => frame.words("Opening\u{2026}"),
            },
            SlotKind::Forums => match &mut self.forum {
                Some(f) => {
                    if !matches!(frame.body, Body::Forums(_)) {
                        let here = crate::App::slot_part(channel, |w| w.forum.as_mut());
                        let (view, root) = crate::forums::View::new(here);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Forums(Box::new(view));
                    }
                    if let Body::Forums(v) = &mut frame.body {
                        v.refresh(f, env);
                    }
                }
                None => frame.words("Opening\u{2026}"),
            },
            SlotKind::Document => match (&self.reader, &self.broken) {
                (Some(r), _) => {
                    if !matches!(frame.body, Body::Document(_)) {
                        let (view, root) = crate::reader::ReaderView::new(channel);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Document(view);
                    }
                    if let Body::Document(v) = &mut frame.body {
                        v.refresh(r, env.renderer, env.assets);
                    }
                }
                (None, Some(why)) => frame.words(&format!("This document cannot be shown: {why}")),
                (None, None) => frame.words("Opening…"),
            },
            SlotKind::Admin => match self.admin.as_mut().and_then(|s| s.page().map(|p| (s, p))) {
                Some((s, page)) => {
                    if !matches!(frame.body, Body::Admin(_)) {
                        let here = crate::App::slot_part(channel, |w| w.admin.as_mut());
                        let (view, root) = crate::admin::View::new(here, page);
                        frame.overlay.set_child(Some(&root));
                        frame.body = Body::Admin(view);
                    }
                    if let Body::Admin(v) = &mut frame.body {
                        v.refresh(s);
                    }
                }
                None => frame.words("Opening\u{2026}"),
            },
            SlotKind::AddOn => match &self.addon {
                Some((hash, screen)) => {
                    if !matches!(frame.body, Body::AddOn(_)) {
                        match AddOnView::new(channel) {
                            Some(v) => {
                                frame.overlay.set_child(Some(&v.area.widget));
                                frame.body = Body::AddOn(v);
                            }
                            None => {
                                frame.words("This window cannot be drawn: the terminal's fonts are missing.")
                            }
                        }
                    }
                    if let Body::AddOn(v) = &mut frame.body {
                        v.refresh(*hash, screen, &self.pictures);
                    }
                }
                None => frame.words("Opening\u{2026}"),
            },
            _ => frame.words("This window is not in this terminal yet."),
        }
        let (w, h) = frame.window.default_size();
        (w > 0 && h > 0).then_some([w as f32, h as f32])
    }

    /// Shows the notices popped up now. They show in every window, so
    /// one written in on top of the main window is seen too (the guide
    /// test's C20).
    pub fn toasts(&mut self, now: &[thea_proto::live::Notice]) {
        if let Some(f) = &mut self.frame {
            crate::window::draw_toasts(&f.toasts, now, &mut f.drawn_toasts);
        }
    }

    /// What closing this window now would throw away, if anything (#59).
    pub fn unsent(&self) -> Option<&'static str> {
        if self.mail.as_ref().is_some_and(|m| m.unsent()) {
            Some("a letter")
        } else if self.forum.as_ref().is_some_and(|f| f.unsent()) {
            Some("a forum message")
        } else if self.files.as_ref().is_some_and(|f| f.unsent()) {
            Some("an upload's description")
        } else {
            None
        }
    }
}

impl Frame {
    /// Shows a line of words in place of the contents.
    fn words(&mut self, text: &str) {
        if let Body::Words(l) = &self.body {
            if l.text() != text {
                l.set_text(text);
            }
            return;
        }
        let l = label(text, &[]);
        pad(&l, 24);
        l.set_valign(gtk::Align::Start);
        self.overlay.set_child(Some(&l));
        self.body = Body::Words(l);
    }

    fn new(channel: u32, size: [f32; 2]) -> Frame {
        let opening = label("Opening\u{2026}", &[]);
        pad(&opening, 24);
        opening.set_valign(gtk::Align::Start);
        let overlay = gtk::Overlay::builder().child(&opening).build();
        let toasts = crate::window::toast_box();
        overlay.add_overlay(&toasts);
        let window = gtk::Window::builder()
            .default_width(size[0] as i32)
            .default_height(size[1] as i32)
            .child(&overlay)
            .build();
        // The app decides: closed on the board too, or asked about first.
        window.connect_close_request(move |_| {
            act(|a| a.slot_close(channel));
            gtk::glib::Propagation::Stop
        });
        window.present();
        Frame {
            window,
            overlay,
            toasts,
            drawn_toasts: Vec::new(),
            body: Body::Words(opening),
        }
    }
}

/// An add-on's window: a screen it draws (addons.md §4), with a renderer
/// of its own.
struct AddOnView {
    area: thea_canvas::gtk_view::ScreenArea,
    drawn: Option<thea_proto::msg::ScreenHash>,
    /// How many of its pictures it has drawn with.
    pictures: usize,
}

impl std::fmt::Debug for AddOnView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AddOnView").field("drawn", &self.drawn).finish()
    }
}

impl AddOnView {
    fn new(channel: u32) -> Option<AddOnView> {
        let fonts = thea_render::fonts::Fonts::bundled().ok()?;
        let view = thea_canvas::ScreenView::new(thea_render::Renderer::new(fonts));
        let area = thea_canvas::gtk_view::ScreenArea::new(view, move |inputs| {
            act(|a| a.addon_input(channel, inputs));
        });
        Some(AddOnView {
            area,
            drawn: None,
            pictures: 0,
        })
    }

    fn refresh(
        &mut self,
        hash: thea_proto::msg::ScreenHash,
        screen: &thea_screen::resolve::ResolvedScreen,
        pictures: &BTreeMap<thea_screen::resolve::AssetHash, std::sync::Arc<Vec<u8>>>,
    ) {
        if self.drawn == Some(hash) {
            // Pictures that came since: drawn in.
            if self.pictures != pictures.len() {
                let mut view = self.area.view.borrow_mut();
                for (h, data) in pictures {
                    if !view.has_asset(h) {
                        view.add_asset(*h, data.clone());
                    }
                }
                drop(view);
                self.pictures = pictures.len();
                self.area.refresh();
            }
            return;
        }
        // The same window drawn again keeps what was typed in it.
        let first = self.drawn.is_none();
        self.area
            .view
            .borrow_mut()
            .set(screen.clone(), pictures.clone(), first);
        self.drawn = Some(hash);
        self.pictures = pictures.len();
        self.area.refresh();
        if first {
            self.area.widget.grab_focus();
        }
    }
}

/// Who's online: a note to send with a page, and the members.
#[derive(Debug)]
struct WhoView {
    here: Here<SlotWin>,
    note: gtk::Entry,
    list: gtk::Box,
    drawn: String,
}

impl WhoView {
    fn new(here: Here<SlotWin>) -> (WhoView, gtk::Widget) {
        let root = column(8);
        pad(&root, 12);
        let top = row(8);
        top.append(&label("Note with the request:", &[]));
        let note = gtk::Entry::builder()
            .placeholder_text("optional")
            .max_length(thea_proto::live::MAX_PAGE_NOTE as i32)
            .hexpand(true)
            .build();
        {
            let here = here.clone();
            note.connect_changed(move |e| {
                let t = e.text().to_string();
                here.run(|w| w.note = t);
            });
        }
        top.append(&note);
        root.append(&top);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let list = column(0);
        root.append(
            &gtk::ScrolledWindow::builder()
                .child(&list)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let v = WhoView {
            here,
            note,
            list,
            drawn: String::new(),
        };
        (v, root.upcast())
    }

    fn refresh(&mut self, visitors: &[OnlineVisitor], at: std::time::Instant, note: &str) {
        set_text(&self.note, note);
        let since = (at.elapsed().as_secs() / 60) as u32;
        let drawn = format!("{visitors:?} {since}");
        if drawn == self.drawn {
            return;
        }
        self.drawn = drawn;
        crate::gtk_ui::empty(&self.list);
        if visitors.is_empty() {
            self.list.append(&label("Nobody is on.", &[]));
            return;
        }
        let grid = gtk::Grid::builder().row_spacing(6).column_spacing(24).build();
        for (x, h) in ["Connection", "Username", "", "Doing", "On for"]
            .iter()
            .enumerate()
        {
            grid.attach(&label(h, &["heading"]), x as i32, 0, 1, 1);
        }
        for (i, c) in visitors.iter().enumerate() {
            let y = i as i32 + 1;
            grid.attach(&label(&c.connection.to_string(), &[]), 0, y, 1, 1);
            let username = if c.you {
                format!("{} (you)", c.username)
            } else {
                c.username.clone()
            };
            grid.attach(&label(&username, &[]), 1, y, 1, 1);
            // The button comes before the long "doing" text, so a
            // narrow window never pushes it out of sight.
            // Not for yourself on another computer either (T18).
            let me_elsewhere = visitors
                .iter()
                .any(|v| v.you && v.username.eq_ignore_ascii_case(&c.username));
            if !c.you && !me_elsewhere {
                let (here, connection) = (self.here.clone(), c.connection);
                let tip = if c.busy {
                    format!("{} does not want to be disturbed", c.username)
                } else {
                    format!("Ask {} to chat", c.username)
                };
                let b = tool("thea-chat-invite-symbolic", "Invite", &tip, move || {
                    here.run(|w| w.page = Some(connection))
                });
                b.set_halign(gtk::Align::Start);
                b.set_sensitive(!c.busy);
                // A grayed-out button still shows why.
                b.set_has_tooltip(true);
                grid.attach(&b, 2, y, 1, 1);
            }
            let doing = if c.busy {
                format!("{} (do not disturb)", doing(&c.doing))
            } else {
                doing(&c.doing)
            };
            grid.attach(&label(&doing, &[]), 3, y, 1, 1);
            grid.attach(
                &label(&minutes(c.minutes_on.saturating_add(since)), &[]),
                4,
                y,
                1,
                1,
            );
        }
        self.list.append(&grid);
    }
}

/// "reading mail, chatting", or "on the menus" with no window open.
pub fn doing(kinds: &[SlotKind]) -> String {
    let mut words: Vec<&str> = kinds
        .iter()
        .filter(|k| **k != SlotKind::Screen)
        .map(|k| k.doing())
        .collect();
    words.dedup();
    if words.is_empty() {
        SlotKind::Screen.doing().to_string()
    } else {
        words.join(", ")
    }
}

fn minutes(m: u32) -> String {
    match m {
        0 => "just came".into(),
        1 => "1 minute".into(),
        m if m < 60 => format!("{m} minutes"),
        m => format!("{}:{:02}", m / 60, m % 60),
    }
}

/// A sensible first size for a kind of window, in points.
pub fn default_size(kind: SlotKind) -> [f32; 2] {
    match kind {
        SlotKind::WhosOnline => [520.0, 360.0],
        SlotKind::Chat => [640.0, 480.0],
        SlotKind::Forums => [1100.0, 760.0],
        SlotKind::Admin => [900.0, 560.0],
        SlotKind::Libraries => [1200.0, 760.0],
        SlotKind::Mail => [1000.0, 720.0],
        SlotKind::Transfers => [620.0, 420.0],
        SlotKind::Search => [720.0, 640.0],
        SlotKind::Profile => [640.0, 600.0],
        SlotKind::AddOn => [720.0, 480.0],
        _ => [800.0, 600.0],
    }
}

/// Window sizes remembered per board and kind (terminal.md §1).
#[derive(Debug)]
pub struct Sizes {
    map: BTreeMap<String, [f32; 2]>,
    path: PathBuf,
    dirty: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SizesFile {
    windows: BTreeMap<String, [f32; 2]>,
}

impl Sizes {
    /// Reads the file; a missing or unreadable one starts empty, since
    /// sizes are only a convenience.
    pub fn load(path: &Path) -> Sizes {
        let map = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| ron::from_str::<SizesFile>(&t).ok())
            .map(|f| f.windows)
            .unwrap_or_default()
            .into_iter()
            // Sizes saved before the D-83 names keep working.
            .map(|(k, v)| {
                let k = match k.rsplit_once(' ') {
                    Some((board, "WhoIsOn")) => format!("{board} WhosOnline"),
                    Some((board, "Sysop")) => format!("{board} Admin"),
                    _ => k,
                };
                (k, v)
            })
            .collect();
        Sizes {
            map,
            path: path.to_path_buf(),
            dirty: false,
        }
    }

    fn key(board: &str, kind: SlotKind) -> String {
        format!("{board} {kind:?}")
    }

    pub fn get(&self, board: &str, kind: SlotKind) -> [f32; 2] {
        self.map
            .get(&Sizes::key(board, kind))
            .copied()
            .unwrap_or_else(|| default_size(kind))
    }

    pub fn set(&mut self, board: &str, kind: SlotKind, size: [f32; 2]) {
        let size = [size[0].round(), size[1].round()];
        if size[0] < 100.0 || size[1] < 60.0 {
            return;
        }
        let old = self.map.insert(Sizes::key(board, kind), size);
        if old != Some(size) {
            self.dirty = true;
        }
    }

    /// Writes the file if anything changed.
    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let file = SizesFile {
            windows: self.map.clone(),
        };
        if let Ok(text) = ron::ser::to_string_pretty(&file, ron::ser::PrettyConfig::default()) {
            if let Some(dir) = self.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&self.path, text);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn doing_words() {
        assert_eq!(doing(&[SlotKind::Screen]), "on the menus");
        assert_eq!(
            doing(&[SlotKind::Screen, SlotKind::Mail, SlotKind::Chat]),
            "reading mail, chatting"
        );
        assert_eq!(minutes(75), "1:15");
    }

    #[test]
    fn sizes_are_kept_per_board_and_kind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("windows.ron");
        let mut s = Sizes::load(&path);
        assert_eq!(
            s.get("castle:28800", SlotKind::WhosOnline),
            default_size(SlotKind::WhosOnline)
        );
        s.set("castle:28800", SlotKind::WhosOnline, [600.4, 400.0]);
        s.set("castle:28800", SlotKind::Chat, [10.0, 10.0]); // too small: ignored
        s.save();
        let s = Sizes::load(&path);
        assert_eq!(s.get("castle:28800", SlotKind::WhosOnline), [600.0, 400.0]);
        assert_eq!(
            s.get("other:28800", SlotKind::WhosOnline),
            default_size(SlotKind::WhosOnline)
        );
        assert_eq!(
            s.get("castle:28800", SlotKind::Chat),
            default_size(SlotKind::Chat)
        );
    }
}
