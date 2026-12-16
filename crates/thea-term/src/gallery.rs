//! Galleries and the picture viewer in the Files window (D-54, D-55,
//! plan-m5.md 5.5).
//!
//! The gallery is a GTK grid view: only the tiles on show (and a few
//! ahead) exist, and only they ask the board for their thumbnails. The
//! viewer shows a picture's large copy as big as the window allows: F11
//! full screen and back, ← → for the previous and next, Esc back to the
//! gallery.

use crate::player::Player;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use thea_proto::files::{FileAsk, FileInfo, MediaKind};
use thea_screen::AssetHash;

/// Thumbnail sizes the slider gives, in pixels (D-54).
pub const MIN_SIZE: f32 = 64.0;
pub const MAX_SIZE: f32 = 320.0;
const START_SIZE: f32 = 160.0;
/// Pictures kept decoded; past this, the cache starts again (tiles on
/// show keep their own).
const MAX_TEXTURES: usize = 600;
/// Pictures decoded in one update, so scrolling stays smooth.
const DECODES_PER_UPDATE: usize = 16;
const GAP: i32 = 8;
const LABEL: i32 = 18;

/// What the member chose, kept per board and user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    /// Library id → shown as thumbnails.
    #[serde(default)]
    pub views: BTreeMap<i64, bool>,
    #[serde(default = "start_size")]
    pub size: f32,
    #[serde(skip)]
    file: Option<PathBuf>,
}

fn start_size() -> f32 {
    START_SIZE
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            views: BTreeMap::new(),
            size: START_SIZE,
            file: None,
        }
    }
}

impl Prefs {
    /// The prefs file of a user on a board (`board` is its key, or its
    /// address until the key is known).
    pub fn file(config: &Path, board: &str, username: &str) -> PathBuf {
        let name = blake3::hash(format!("{}\n{}", board.to_lowercase(), username.to_lowercase()).as_bytes())
            .to_hex()[..32]
            .to_string();
        config.join("galleries").join(format!("{name}.prefs"))
    }

    pub fn load(file: Option<PathBuf>) -> Prefs {
        let mut p: Prefs = file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| ciborium::from_reader(b.as_slice()).ok())
            .unwrap_or_default();
        p.size = p.size.clamp(MIN_SIZE, MAX_SIZE);
        p.file = file;
        p
    }

    pub fn save(&self) {
        let Some(f) = &self.file else { return };
        let mut bytes = Vec::new();
        if ciborium::into_writer(self, &mut bytes).is_ok() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(f, bytes);
        }
    }
}

/// What the member did in the viewer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Did {
    /// Previous (-1) or next (1).
    Step(isize),
    Download,
    Details,
    Close,
    FullScreen,
    Toggle,
    Seek(f64),
    Volume(f64),
    /// Stars for the file on show; 0 takes the rating back (D-105).
    Rate(u8),
}

/// The viewer's page: the picture or video as big as the window allows.
pub struct ViewerView {
    pub widget: gtk::Box,
    top: gtk::Box,
    names: gtk::Box,
    count: gtk::Label,
    name: gtk::Label,
    title: gtk::Label,
    download: gtk::Button,
    /// Whether the Download tip says it may be downloaded.
    download_tip: bool,
    stage: gtk::Overlay,
    still: gtk::Picture,
    video: gtk::Picture,
    say: gtk::Label,
    under: gtk::Label,
    play_mark: gtk::Label,
    controls: gtk::Box,
    play: gtk::Button,
    clock: gtk::Label,
    seek: gtk::Scale,
    volume: gtk::Scale,
    /// Until when the member's seek holds the slider.
    held: Rc<Cell<Option<std::time::Instant>>>,
    /// The still shown, so it is asked for once.
    showing: Option<AssetHash>,
    /// The playing video's pictures, taken as the stage draws.
    frames: Rc<RefCell<Option<crate::player::Frame>>>,
    full: bool,
    stars: crate::stars::Stars,
}

impl std::fmt::Debug for ViewerView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewerView").finish_non_exhaustive()
    }
}

impl ViewerView {
    pub fn new(on: impl Fn(Did) + 'static) -> ViewerView {
        use crate::gtk_ui::{label, line, row, tool};
        style();
        let on = Rc::new(on);
        let send = |did: Did| {
            let on = on.clone();
            move || on(did)
        };
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let top = row(4);
        top.append(&tool(
            "thea-gallery-symbolic",
            "Back to the gallery",
            "Esc",
            send(Did::Close),
        ));
        top.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        top.append(&tool(
            "go-previous-symbolic",
            "Previous",
            "Left arrow",
            send(Did::Step(-1)),
        ));
        top.append(&tool(
            "go-next-symbolic",
            "Next",
            "Right arrow",
            send(Did::Step(1)),
        ));
        let count = label("", &["dim-label"]);
        count.set_hexpand(true);
        top.append(&count);
        let stars = {
            let on = on.clone();
            crate::stars::Stars::new(move |n| on(Did::Rate(n)))
        };
        top.append(&stars.widget);
        top.append(&tool(
            "document-properties-symbolic",
            "Details",
            "",
            send(Did::Details),
        ));
        let download = tool(
            "thea-download-symbolic",
            "Download",
            "Adds the original to your transfers",
            send(Did::Download),
        );
        top.append(&download);
        top.append(&tool(
            "view-fullscreen-symbolic",
            "Full screen",
            "F11",
            send(Did::FullScreen),
        ));
        crate::gtk_ui::pad(&top, 4);
        top.set_margin_bottom(0);
        widget.append(&top);
        let names = row(8);
        names.set_margin_start(6);
        let name = line("", &["heading"]);
        let title = line("", &[]);
        title.set_markup("");
        names.append(&name);
        names.append(&title);
        widget.append(&names);

        let still = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .hexpand(true)
            .vexpand(true)
            .build();
        let video = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .visible(false)
            .build();
        let stage = gtk::Overlay::builder().child(&still).focusable(true).build();
        stage.add_overlay(&video);
        let say = gtk::Label::new(None);
        say.add_css_class("dim-label");
        say.add_css_class("title-4");
        say.set_wrap(true);
        say.set_justify(gtk::Justification::Center);
        say.set_can_target(false);
        stage.add_overlay(&say);
        let under = gtk::Label::new(None);
        under.add_css_class("retro-under");
        under.set_valign(gtk::Align::End);
        under.set_wrap(true);
        under.set_can_target(false);
        stage.add_overlay(&under);
        let play_mark = gtk::Label::new(Some("\u{25b6}"));
        play_mark.add_css_class("retro-play");
        play_mark.set_halign(gtk::Align::Center);
        play_mark.set_valign(gtk::Align::Center);
        play_mark.set_can_target(false);
        stage.add_overlay(&play_mark);
        // A click on the picture plays or pauses a video.
        let click = gtk::GestureClick::new();
        {
            let on = on.clone();
            click.connect_released(move |_, _, _, _| on(Did::Toggle));
        }
        stage.add_controller(click);
        widget.append(&stage);

        let frames: Rc<RefCell<Option<crate::player::Frame>>> = Rc::default();
        {
            // On the stage, which is always shown: a hidden picture gets
            // no ticks, and the video's stays hidden until a frame comes.
            let frames = frames.clone();
            let pic = video.clone();
            stage.add_tick_callback(move |_, _| {
                let Some(frame) = frames.borrow().clone() else {
                    return glib::ControlFlow::Continue;
                };
                let taken = frame.lock().ok().and_then(|mut f| f.take());
                if let Some(([w, h], rgba)) = taken
                    && let (Ok(wi), Ok(hi)) = (i32::try_from(w), i32::try_from(h))
                {
                    let t = gdk::MemoryTexture::new(
                        wi,
                        hi,
                        gdk::MemoryFormat::R8g8b8a8,
                        &glib::Bytes::from_owned(rgba),
                        w * 4,
                    );
                    pic.set_paintable(Some(&t));
                    pic.set_visible(true);
                }
                // The player is fed from the update pass: keep it coming.
                crate::gtk_ui::later();
                glib::ControlFlow::Continue
            });
        }

        let controls = row(6);
        crate::gtk_ui::pad(&controls, 4);
        let play = tool(
            "media-playback-pause-symbolic",
            "Pause",
            "Space",
            send(Did::Toggle),
        );
        controls.append(&play);
        let clock = label("", &["monospace"]);
        clock.set_wrap(false);
        controls.append(&clock);
        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        let held: Rc<Cell<Option<std::time::Instant>>> = Rc::default();
        {
            let (on, held) = (on.clone(), held.clone());
            seek.connect_change_value(move |_, _, v| {
                held.set(Some(
                    std::time::Instant::now() + std::time::Duration::from_millis(600),
                ));
                on(Did::Seek(v));
                glib::Propagation::Proceed
            });
        }
        controls.append(&seek);
        controls.append(&line("Sound", &["dim-label"]));
        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.05);
        volume.set_draw_value(false);
        volume.set_width_request(100);
        {
            let on = on.clone();
            volume.connect_change_value(move |_, _, v| {
                on(Did::Volume(v.clamp(0.0, 1.0)));
                glib::Propagation::Proceed
            });
        }
        controls.append(&volume);
        widget.append(&controls);

        // Keys: caught before the buttons, which would take arrows and Space.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let on = on.clone();
            keys.connect_key_pressed(move |_, key, _, mods| {
                if mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
                    return glib::Propagation::Proceed;
                }
                let did = match key {
                    gdk::Key::Left => Did::Step(-1),
                    gdk::Key::Right => Did::Step(1),
                    gdk::Key::F11 => Did::FullScreen,
                    gdk::Key::Escape => Did::Close,
                    gdk::Key::space => Did::Toggle,
                    _ => return glib::Propagation::Proceed,
                };
                on(did);
                glib::Propagation::Stop
            });
        }
        widget.add_controller(keys);
        ViewerView {
            widget,
            top,
            names,
            count,
            name,
            title,
            download,
            download_tip: true,
            stage,
            still,
            video,
            say,
            under,
            play_mark,
            controls,
            play,
            clock,
            seek,
            volume,
            held,
            showing: None,
            frames,
            full: false,
            stars,
        }
    }

    /// The viewer closed: out of full screen, and nothing kept showing.
    pub fn leave(&mut self, pictures: &Pictures) {
        if self.full {
            self.set_full_screen(false);
        }
        self.showing = None;
        pictures.borrow_mut().forget(&self.still);
        *self.frames.borrow_mut() = None;
        self.video.set_paintable(None::<&gdk::Paintable>);
        self.video.set_visible(false);
    }

    /// Takes the keys (when the viewer opens).
    pub fn focus(&self) {
        self.stage.grab_focus();
    }

    /// Whether the window is full screen for the viewer.
    pub fn set_full_screen(&mut self, on: bool) {
        self.full = on;
        let window = self.widget.root().and_downcast::<gtk::Window>();
        if let Some(w) = window {
            if on {
                w.fullscreen();
            } else {
                w.unfullscreen();
            }
        }
    }

    pub fn refresh(
        &mut self,
        v: &mut Viewer,
        file: Option<&FileInfo>,
        may_download: bool,
        pictures: &Pictures,
    ) {
        let full = v.full_screen;
        if full != self.full {
            self.set_full_screen(full);
        }
        self.top.set_visible(!full);
        self.names.set_visible(!full);
        self.stars.show(file);
        if full {
            self.stage.add_css_class("retro-black");
        } else {
            self.stage.remove_css_class("retro-black");
        }
        crate::gtk_ui::set_label(&self.count, &format!("{} of {}", v.at + 1, v.order.len()));
        crate::gtk_ui::set_label(&self.name, file.map_or("", |f| f.name.as_str()));
        let title = file.map_or(String::new(), |f| f.title.clone());
        let markup = if title.is_empty() {
            String::new()
        } else {
            format!("<i>{}</i>", glib::markup_escape_text(&title))
        };
        if self.title.label() != markup {
            self.title.set_markup(&markup);
        }
        self.download
            .set_sensitive(may_download && file.is_some_and(|f| !f.missing));
        let tip = if may_download {
            "Adds the original to your transfers"
        } else {
            "Downloading this file is not open to you"
        };
        if self.download_tip != may_download {
            self.download_tip = may_download;
            thea_icons::name_it(&self.download, "Download", tip);
        }

        let video = file.is_some_and(|f| f.media == Some(MediaKind::Video));
        let shown = if video {
            file.and_then(|f| f.thumbnail)
        } else {
            v.picture
        };
        if shown != self.showing {
            self.showing = shown;
            match shown {
                Some(h) => pictures.borrow_mut().show(h, &self.still),
                None => pictures.borrow_mut().forget(&self.still),
            }
        }
        // The player's pictures, when a video plays.
        let frames = v.player.as_ref().map(Player::frames);
        let same = match (&*self.frames.borrow(), &frames) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            *self.frames.borrow_mut() = frames;
            self.video.set_paintable(None::<&gdk::Paintable>);
            self.video.set_visible(false);
        }

        let why = v.refused.as_ref().or(v.cannot_play.as_ref());
        let has_still = self.still.paintable().is_some();
        let has_video = self.video.paintable().is_some();
        let (say, under) = match why {
            Some(why) if video && has_still => ("", why.as_str()),
            Some(why) => (why.as_str(), ""),
            None if !has_still && !has_video => ("Opening\u{2026}", ""),
            None => ("", ""),
        };
        self.still.set_visible(why.is_none() || video);
        crate::gtk_ui::set_label(&self.say, say);
        self.say.set_visible(!say.is_empty());
        crate::gtk_ui::set_label(&self.under, under);
        self.under.set_visible(!under.is_empty());
        self.play_mark
            .set_visible(why.is_none() && v.player.as_ref().is_some_and(|p| !p.playing));

        self.controls.set_visible(v.player.is_some());
        if let Some(p) = &v.player {
            let (icon, name) = if p.playing {
                ("media-playback-pause-symbolic", "Pause")
            } else {
                ("media-playback-start-symbolic", "Play")
            };
            if self.play.icon_name().as_deref() != Some(icon) {
                thea_icons::make_tool(&self.play, icon, name, "Space");
            }
            let at = p.position().unwrap_or(0.0);
            let long = p.duration().unwrap_or(0.0);
            crate::gtk_ui::set_label(
                &self.clock,
                &format!("{} / {}", crate::player::clock(at), crate::player::clock(long)),
            );
            let held = self.held.get().is_some_and(|t| std::time::Instant::now() < t);
            if !held {
                let adj = self.seek.adjustment();
                if (adj.upper() - long.max(1.0)).abs() > 0.01 {
                    adj.set_upper(long.max(1.0));
                }
                if (self.seek.value() - at).abs() > 0.05 {
                    self.seek.set_value(at);
                }
            }
            if (self.volume.value() - p.volume).abs() > 0.001 {
                self.volume.set_value(p.volume);
            }
        }
    }
}

/// Decoded thumbnails and large copies, shared by the window's pictures.
#[derive(Default)]
pub struct PictureCache {
    kept: HashMap<AssetHash, Option<gdk::Texture>>,
    /// Pictures waiting for their bytes, and what each waits for.
    waiting: Vec<(glib::WeakRef<gtk::Picture>, AssetHash)>,
    /// Asked of the board already; not asked again.
    asked: HashSet<AssetHash>,
    /// For the window to ask the board.
    pub wants: Vec<AssetHash>,
}

/// The cache, as the window's widgets hold it.
pub type Pictures = Rc<RefCell<PictureCache>>;

impl PictureCache {
    /// Shows `hash` on `picture`: now if it is decoded, else once its
    /// bytes have come (asked for here).
    pub fn show(&mut self, hash: AssetHash, picture: &gtk::Picture) {
        self.show_later(hash, picture);
        if !self.kept.contains_key(&hash) && self.asked.insert(hash) {
            self.wants.push(hash);
        }
    }

    /// Shows `hash` on `picture` once its bytes have come, but asks for
    /// them only when `ask_near` finds the picture in view.
    pub fn show_later(&mut self, hash: AssetHash, picture: &gtk::Picture) {
        // A tile shown again for another file stops waiting for the old.
        self.waiting
            .retain(|(w, _)| w.upgrade().is_some_and(|p| p != *picture));
        match self.kept.get(&hash) {
            Some(t) => picture.set_paintable(t.as_ref()),
            None => {
                picture.set_paintable(None::<&gdk::Paintable>);
                self.waiting.push((picture.downgrade(), hash));
            }
        }
    }

    /// Asks for the pictures waiting that `near` says are in view.
    pub fn ask_near(&mut self, near: impl Fn(&gtk::Picture) -> bool) {
        for (w, h) in &self.waiting {
            if !self.asked.contains(h)
                && let Some(p) = w.upgrade()
                && near(&p)
            {
                self.asked.insert(*h);
                self.wants.push(*h);
            }
        }
    }

    /// Stops `picture` waiting (it shows no picture now).
    pub fn forget(&mut self, picture: &gtk::Picture) {
        self.waiting
            .retain(|(w, _)| w.upgrade().is_some_and(|p| p != *picture));
        picture.set_paintable(None::<&gdk::Paintable>);
    }

    /// Decodes what came for waiting pictures (a few an update) and shows
    /// it; `true` if more is ready to decode.
    pub fn decode(&mut self, assets: &crate::reader::Assets) -> bool {
        self.waiting.retain(|(w, _)| w.upgrade().is_some());
        let mut ready: Vec<AssetHash> = self
            .waiting
            .iter()
            .map(|(_, h)| *h)
            .filter(|h| assets.contains_key(h) && !self.kept.contains_key(h))
            .collect();
        ready.sort_unstable();
        ready.dedup();
        let more = ready.len() > DECODES_PER_UPDATE;
        if self.kept.len() + ready.len() > MAX_TEXTURES {
            self.kept.clear();
        }
        for h in ready.into_iter().take(DECODES_PER_UPDATE) {
            let t = assets.get(&h).and_then(|b| texture(b));
            self.kept.insert(h, t);
        }
        // Show what is decoded now.
        let kept = &self.kept;
        self.waiting.retain(|(w, h)| match (kept.get(h), w.upgrade()) {
            (Some(t), Some(p)) => {
                p.set_paintable(t.as_ref());
                false
            }
            _ => true,
        });
        more
    }
}

/// A picture's bytes as a texture for GTK.
pub fn texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let pm = thea_render::images::decode(bytes).ok()?;
    let (w, h) = (pm.width(), pm.height());
    let data = glib::Bytes::from(pm.data());
    Some(
        gdk::MemoryTexture::new(
            i32::try_from(w).ok()?,
            i32::try_from(h).ok()?,
            gdk::MemoryFormat::R8g8b8a8Premultiplied,
            &data,
            w as usize * 4,
        )
        .upcast(),
    )
}

/// The style the gallery and file list need: the chosen file marked, and
/// the round play mark on videos.
pub fn style() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        ".retro-tile { background: alpha(@theme_fg_color, 0.06); border-radius: 4px; }\n\
         .retro-tile.retro-chosen { background: alpha(@theme_selected_bg_color, 0.45); }\n\
         .retro-play { background: rgba(0,0,0,0.6); color: white; border-radius: 999px; \
                       min-width: 36px; min-height: 36px; font-size: 16px; }\n\
         .retro-black { background: black; }\n\
         .retro-under { background: rgba(0,0,0,0.65); color: white; padding: 4px 10px; }\n",
    );
    if let Some(d) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

/// The gallery's grid: tiles of thumbnails, each a click to open.
pub struct GalleryView {
    pub widget: gtk::ScrolledWindow,
    grid: gtk::GridView,
    store: gio::ListStore,
    /// What the store was filled from: the window's count of changes.
    drawn: Option<u64>,
    /// The window's pictures, once it says.
    pictures: Rc<RefCell<Pictures>>,
    size: Rc<Cell<i32>>,
    chosen: Rc<Cell<Option<i64>>>,
    /// Every tile made, to size and mark again.
    tiles: Rc<RefCell<Vec<glib::WeakRef<gtk::Box>>>>,
}

impl std::fmt::Debug for GalleryView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GalleryView").finish_non_exhaustive()
    }
}

/// A tile's parts, found again when it shows another file.
fn tile_parts(
    tile: &gtk::Box,
) -> Option<(gtk::DrawingArea, gtk::Picture, gtk::Label, gtk::Label, gtk::Label)> {
    // The square, with the picture, the kind word and the play mark over
    // it (laid over, so the picture's own size does not size the tile).
    let overlay = tile.first_child().and_downcast::<gtk::Overlay>()?;
    let square = overlay.child().and_downcast::<gtk::DrawingArea>()?;
    let picture = square.next_sibling().and_downcast::<gtk::Picture>()?;
    let word = picture.next_sibling().and_downcast::<gtk::Label>()?;
    let play = word.next_sibling().and_downcast::<gtk::Label>()?;
    let name = overlay.next_sibling().and_downcast::<gtk::Label>()?;
    Some((square, picture, word, play, name))
}

/// Sizes a tile and marks it if it is the chosen file's (its name holds
/// its file's id).
fn dress(tile: &gtk::Box, size: i32, chosen: Option<i64>) {
    let Some((square, _, _, _, name)) = tile_parts(tile) else {
        return;
    };
    square.set_size_request(size, size);
    name.set_width_request(size);
    name.set_max_width_chars(1);
    let id = tile.widget_name().parse::<i64>().ok();
    if id.is_some() && id == chosen {
        square.add_css_class("retro-chosen");
    } else {
        square.remove_css_class("retro-chosen");
    }
}

impl GalleryView {
    /// `pick` hears a tile clicked, with its file.
    pub fn new(pick: impl Fn(i64) + 'static) -> GalleryView {
        style();
        let pictures: Rc<RefCell<Pictures>> = Rc::default();
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let size = Rc::new(Cell::new(START_SIZE as i32));
        let chosen: Rc<Cell<Option<i64>>> = Rc::default();
        let factory = gtk::SignalListItemFactory::new();
        let pick = Rc::new(pick);
        let tiles: Rc<RefCell<Vec<glib::WeakRef<gtk::Box>>>> = Rc::default();
        let tiles2 = tiles.clone();
        let size2 = size.clone();
        factory.connect_setup(move |_, item| {
            let size = &size2;
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let tile = gtk::Box::new(gtk::Orientation::Vertical, 2);
            tile.set_halign(gtk::Align::Center);
            {
                let mut t = tiles2.borrow_mut();
                t.retain(|w| w.upgrade().is_some());
                t.push(tile.downgrade());
            }
            tile.set_margin_start(GAP / 2);
            tile.set_margin_end(GAP / 2);
            tile.set_margin_top(GAP / 2);
            tile.set_margin_bottom(GAP / 2);
            // A plain area: the theme gives boxes in a grid margins.
            let square = gtk::DrawingArea::new();
            square.add_css_class("retro-tile");
            // Sized now, so the grid knows how many tiles fill the view.
            let s = size.get();
            square.set_size_request(s, s);
            let picture = gtk::Picture::builder()
                .content_fit(gtk::ContentFit::Contain)
                .can_shrink(true)
                .can_target(false)
                .build();
            let word = gtk::Label::builder().can_target(false).build();
            word.add_css_class("dim-label");
            let overlay = gtk::Overlay::builder().child(&square).build();
            overlay.add_overlay(&picture);
            overlay.add_overlay(&word);
            let play = gtk::Label::new(Some("\u{25b6}"));
            play.add_css_class("retro-play");
            play.set_halign(gtk::Align::Center);
            play.set_valign(gtk::Align::Center);
            play.set_can_target(false);
            overlay.add_overlay(&play);
            tile.append(&overlay);
            let name = gtk::Label::builder()
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(1)
                .width_request(s)
                .build();
            name.add_css_class("caption");
            tile.append(&name);
            let click = gtk::GestureClick::new();
            let (pick, weak) = (pick.clone(), item.downgrade());
            click.connect_released(move |_, _, _, _| {
                let id = weak
                    .upgrade()
                    .and_then(|i| i.item())
                    .and_downcast::<glib::BoxedAnyObject>()
                    .map(|o| o.borrow::<FileInfo>().id);
                if let Some(id) = id {
                    pick(id);
                }
            });
            tile.add_controller(click);
            item.set_child(Some(&tile));
        });
        {
            let (size, chosen, pictures) = (size.clone(), chosen.clone(), pictures.clone());
            factory.connect_bind(move |_, item| {
                let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                    return;
                };
                let Some(tile) = item.child().and_downcast::<gtk::Box>() else {
                    return;
                };
                let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                    return;
                };
                let f = obj.borrow::<FileInfo>();
                let Some((_, picture, word, play, name)) = tile_parts(&tile) else {
                    return;
                };
                tile.set_widget_name(&f.id.to_string());
                dress(&tile, size.get(), chosen.get());
                tile.set_tooltip_text(Some(if f.title.is_empty() { &f.name } else { &f.title }));
                let rating = crate::stars::rating_words(&f);
                if rating.is_empty() {
                    name.set_text(&f.name);
                } else {
                    name.set_text(&format!("{}  {rating}", f.name));
                }
                crate::gtk_ui::set_bold(&name, f.new);
                play.set_visible(matches!(f.media, Some(MediaKind::Video | MediaKind::Music)));
                match f.thumbnail {
                    Some(h) => {
                        picture.set_visible(true);
                        word.set_visible(false);
                        pictures.borrow().borrow_mut().show_later(h, &picture);
                    }
                    None => {
                        pictures.borrow().borrow_mut().forget(&picture);
                        picture.set_visible(false);
                        word.set_visible(true);
                        // A plain tile: what kind of file, in words; a
                        // video's word sits below its play badge (#74).
                        let video = matches!(f.media, Some(MediaKind::Video | MediaKind::Music));
                        word.set_valign(if video {
                            gtk::Align::End
                        } else {
                            gtk::Align::Center
                        });
                        word.set_margin_bottom(if video { 10 } else { 0 });
                        word.set_text(&match f.media {
                            Some(MediaKind::Video) => "VIDEO".to_string(),
                            Some(MediaKind::Music) => "MUSIC".to_string(),
                            _ => f
                                .name
                                .rsplit_once('.')
                                .map_or("FILE".to_string(), |(_, e)| e.to_uppercase()),
                        });
                    }
                }
            });
        }
        let grid = gtk::GridView::builder()
            .model(&gtk::NoSelection::new(Some(store.clone())))
            .factory(&factory)
            // Set to what fits: the grid keeps tiles made for 30 rows of
            // its most columns, and each asks for its picture.
            .max_columns(4)
            .min_columns(1)
            .build();
        let widget = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&grid)
            .vexpand(true)
            .build();
        // Where the member is ("pictures 301–340 of 1,600") follows the scroll.
        widget
            .vadjustment()
            .connect_value_changed(|_| crate::gtk_ui::later());
        GalleryView {
            widget,
            grid,
            store,
            drawn: None,
            pictures,
            size,
            chosen,
            tiles,
        }
    }

    /// Takes its pictures from `pictures`, the window's cache.
    pub fn use_pictures(&self, pictures: &Pictures) {
        if !Rc::ptr_eq(&self.pictures.borrow(), pictures) {
            *self.pictures.borrow_mut() = pictures.clone();
        }
    }

    /// Shows `files` as tiles of `size`, with `chosen` marked; the line
    /// that says where the member is.
    /// `version` changes whenever `files` does.
    pub fn refresh(&mut self, files: &[&FileInfo], version: u64, size: f32, chosen: Option<i64>) -> String {
        let size = size.clamp(MIN_SIZE, MAX_SIZE) as i32;
        let width = self.widget.width();
        if width > 0 {
            // As wide as a cell needs: GTK's own measure, and the theme's
            // padding round it.
            let cell = self.grid.first_child().map_or(size + GAP, |c| {
                let padding = c
                    .compute_bounds(&self.grid)
                    .map_or(0, |b| b.width() as i32 - c.width())
                    .max(0);
                c.measure(gtk::Orientation::Horizontal, -1).0 + padding
            });
            let fits = u32::try_from(width / cell.max(1)).unwrap_or(1).max(1);
            if self.grid.max_columns() != fits {
                self.grid.set_max_columns(fits);
            }
        }
        let n = self.store.n_items();
        if self.drawn != Some(version) {
            self.size.set(size);
            self.chosen.set(chosen);
            let objs: Vec<glib::BoxedAnyObject> = files
                .iter()
                .map(|f| glib::BoxedAnyObject::new((*f).clone()))
                .collect();
            self.store.splice(0, n, &objs);
            self.drawn = Some(version);
        } else if self.size.get() != size || self.chosen.get() != chosen {
            // At the new size, or with the new mark.
            self.size.set(size);
            self.chosen.set(chosen);
            for t in self.tiles.borrow().iter().filter_map(glib::WeakRef::upgrade) {
                dress(&t, size, chosen);
            }
        }
        self.size.set(size);
        self.chosen.set(chosen);
        // Thumbnails are asked for as they come into view (and a screen
        // ahead), not for every tile the grid keeps.
        let view = &self.widget;
        let h = f64::from(view.height());
        self.pictures.borrow().borrow_mut().ask_near(|p| {
            p.is_mapped()
                && p.compute_point(view, &gtk::graphene::Point::new(0.0, 0.0))
                    .is_some_and(|at| f64::from(at.y()) > -h && f64::from(at.y()) < 2.0 * h)
        });
        self.where_line(files)
    }

    /// "pictures 301–340 of 1,600", from the scroll.
    fn where_line(&self, files: &[&FileInfo]) -> String {
        if files.is_empty() {
            return String::new();
        }
        // Columns as the grid has them; a row's height from how far it
        // scrolls, rows being all the same.
        let cols = self.grid.max_columns().max(1) as usize;
        let rows = files.len().div_ceil(cols).max(1);
        let adj = self.widget.vadjustment();
        let tile = if adj.upper() > 0.0 {
            adj.upper() / rows as f64
        } else {
            f64::from(self.size.get() + GAP + LABEL)
        };
        let first_row = (adj.value() / tile).floor() as usize;
        let last_row = ((adj.value() + adj.page_size()) / tile).ceil() as usize;
        let first = (first_row * cols).min(files.len().saturating_sub(1));
        let last = (last_row * cols).clamp(first + 1, files.len());
        let what = if files.iter().all(|f| f.media == Some(MediaKind::Picture)) {
            "pictures"
        } else {
            "files"
        };
        format!(
            "{what} {}\u{2013}{} of {}",
            thousands(first + 1),
            thousands(last),
            thousands(files.len())
        )
    }
}

/// The viewer: one file of the gallery's at a time.
pub struct Viewer {
    /// The gallery's pictures and videos, in its order.
    pub order: Vec<i64>,
    pub at: usize,
    /// The large copy, once the board said which.
    pub picture: Option<AssetHash>,
    /// Why the board would not show it.
    pub refused: Option<String>,
    pub full_screen: bool,
    /// The video playing, if this is a video.
    pub player: Option<Player>,
    /// Why a video cannot play on this computer.
    pub cannot_play: Option<String>,
    /// Requests for the board, from the player.
    pub outbox: Vec<FileAsk>,
}

impl Viewer {
    pub fn new(order: Vec<i64>, file: i64) -> Viewer {
        let at = order.iter().position(|&f| f == file).unwrap_or(0);
        Viewer {
            order,
            at,
            picture: None,
            refused: None,
            full_screen: false,
            player: None,
            cannot_play: None,
            outbox: Vec::new(),
        }
    }

    /// Ends the video, if one plays; its stop request goes to `outbox`.
    pub fn drop_player(&mut self) {
        if let Some(mut p) = self.player.take() {
            p.stop();
            self.outbox.append(&mut p.outbox);
        }
        self.cannot_play = None;
    }

    /// The player, for news from the board about stream `id`.
    pub fn player_for(&mut self, id: u32) -> Option<&mut Player> {
        self.player.as_mut().filter(|p| p.owns(id))
    }

    pub fn file(&self) -> Option<i64> {
        self.order.get(self.at).copied()
    }

    /// Moves `by` files round the gallery; `false` if there is nowhere to go.
    pub fn step(&mut self, by: isize) -> bool {
        let n = self.order.len();
        if n < 2 {
            return false;
        }
        let at = (self.at as isize + by).rem_euclid(n as isize) as usize;
        self.at = at;
        self.picture = None;
        self.refused = None;
        self.drop_player();
        true
    }

    /// Starts the player for a video, keeps it going, and collects what
    /// it asks of the board. Call it every update.
    pub fn tick(&mut self, file: Option<&FileInfo>) {
        let video = file.is_some_and(|f| f.media == Some(MediaKind::Video));
        if video
            && self.player.is_none()
            && self.cannot_play.is_none()
            && self.refused.is_none()
            && let Some(f) = file
            && !f.missing
        {
            match Player::new(f.id, f.size) {
                Ok(p) => self.player = Some(p),
                Err(why) => {
                    self.cannot_play = Some(format!(
                        "This computer cannot play videos ({why}). Download keeps it to watch."
                    ));
                }
            }
        }
        if let Some(p) = &mut self.player {
            p.tick();
            self.outbox.append(&mut p.outbox);
            if p.problem.is_some() {
                self.cannot_play = p.problem.take();
                self.drop_player_keep_reason();
            }
        }
    }

    /// Ends the player but keeps why it ended.
    fn drop_player_keep_reason(&mut self) {
        let why = self.cannot_play.take();
        self.drop_player();
        self.cannot_play = why;
    }
}

/// 1234567 as 1,234,567.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_viewer_steps_round_the_gallery() {
        let mut v = Viewer::new(vec![10, 20, 30], 20);
        assert_eq!(v.file(), Some(20));
        assert!(v.step(1));
        assert_eq!(v.file(), Some(30));
        assert!(v.step(1));
        assert_eq!(v.file(), Some(10), "past the last is the first");
        assert!(v.step(-1));
        assert_eq!(v.file(), Some(30));
        let mut one = Viewer::new(vec![7], 7);
        assert!(!one.step(1), "one picture: nowhere to go");
    }

    #[test]
    fn prefs_are_kept_and_sizes_held_to_the_slider() {
        let dir = tempfile::tempdir().unwrap();
        let file = Prefs::file(dir.path(), "Board", "Pat");
        assert_eq!(file, Prefs::file(dir.path(), "board", "PAT"), "case ignored");
        let mut p = Prefs::load(Some(file.clone()));
        assert_eq!(p.size, START_SIZE);
        p.views.insert(3, true);
        p.size = 900.0;
        p.save();
        let p = Prefs::load(Some(file));
        assert_eq!((p.views.get(&3), p.size), (Some(&true), MAX_SIZE));
    }
}
