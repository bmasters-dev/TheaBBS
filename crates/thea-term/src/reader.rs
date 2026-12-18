//! The document reader (content.md §2): a rich-text document laid out with
//! the same text engine as screens (D-25), drawn a window's worth at a time
//! as it scrolls. Links are shown and confirmed before a browser opens them
//! (content.md §1.3).

use gtk::cairo;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use thea_render::Renderer;
use thea_render::rich::{Page, Theme};
use thea_rtext::{Block, Doc, Source};
use thea_screen::AssetHash;

/// The call's assets by hash: board pictures among them.
pub type Assets = BTreeMap<AssetHash, Arc<Vec<u8>>>;

pub struct Reader {
    /// Tells this document from the one before it.
    id: u64,
    doc: Doc,
    /// Its board pictures by name.
    pictures: BTreeMap<String, AssetHash>,
}

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reader")
            .field("blocks", &self.doc.blocks.len())
            .finish_non_exhaustive()
    }
}

impl Reader {
    pub fn new(doc: Doc, pictures: Vec<(String, AssetHash)>) -> Reader {
        Reader {
            id: next_id(),
            doc,
            pictures: pictures.into_iter().collect(),
        }
    }

    /// The hashes of the pictures it shows, to fetch.
    pub fn picture_hashes(&self) -> impl Iterator<Item = AssetHash> + '_ {
        self.pictures.values().copied()
    }
}

/// Whether a document shows any of the board's pictures (a letter: the
/// board does not see inside it, so the names come from its picture list).
pub fn shows_board_pictures(doc: &Doc) -> bool {
    fn any(blocks: &[Block]) -> bool {
        blocks.iter().any(|b| match b {
            Block::Image {
                source: Source::Asset(_),
                ..
            } => true,
            Block::Quote(inner) => any(inner),
            _ => false,
        })
    }
    any(&doc.blocks)
}

/// A number for each document shown, so a view knows when it changed.
pub fn next_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A Document window: the document on paper to the window's edges.
#[derive(Debug)]
pub struct ReaderView {
    doc: DocArea,
    mark: gtk::Button,
}

impl ReaderView {
    /// A document window's view; `channel` is the window's, for its
    /// Bookmark button (D-118), which sits in the top right corner.
    pub fn new(channel: u32) -> (ReaderView, gtk::Widget) {
        let doc = DocArea::new(Theme::default());
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&doc.widget)
            .vexpand(true)
            .hexpand(true)
            .build();
        let over = gtk::Overlay::builder().child(&scroll).build();
        let mark = crate::bookmarks::window_button(
            channel,
            "Bookmark this document",
            "Keep the document in your bookmarks",
        );
        mark.set_halign(gtk::Align::End);
        mark.set_valign(gtk::Align::Start);
        mark.set_margin_top(8);
        mark.set_margin_end(18);
        mark.add_css_class("osd");
        over.add_overlay(&mark);
        (ReaderView { doc, mark }, over.upcast())
    }

    pub fn refresh(&mut self, r: &Reader, renderer: &mut Renderer, assets: &Assets) {
        let show = crate::bookmarks::available();
        if self.mark.is_visible() != show {
            self.mark.set_visible(show);
        }
        self.doc.refresh(r.id, &r.doc, &r.pictures, renderer, assets);
    }
}

// ----- documents in GTK4 ---------------------------------------------------------

/// What a [`DocArea`]'s drawing needs: the layout, and the picture last
/// made of it (`(top, width px, height px, scale)` and the surface).
#[derive(Default)]
pub(crate) struct Drawn {
    pub(crate) page: Option<Rc<Page>>,
    pub(crate) cache: Option<((i64, i32, i32, i32), cairo::ImageSurface)>,
}

/// A rich-text document as a GTK widget as tall as its layout. Only the
/// part a scrolled window shows is drawn, again as it scrolls. Clicking
/// a link asks before a browser opens it (content.md §1.3).
pub struct DocArea {
    pub widget: gtk::DrawingArea,
    drawn: Rc<RefCell<Drawn>>,
    theme: Theme,
    /// What the layout was made from: width, pictures arrived, the document.
    laid: Option<(i32, usize, u64)>,
}

impl std::fmt::Debug for DocArea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocArea").finish_non_exhaustive()
    }
}

impl DocArea {
    pub fn new(theme: Theme) -> DocArea {
        let widget = gtk::DrawingArea::builder()
            .hexpand(true)
            .has_tooltip(true)
            .build();
        let drawn = Rc::new(RefCell::new(Drawn::default()));
        {
            let drawn = drawn.clone();
            widget.set_draw_func(move |area, cr, w, h| draw_visible(area, cr, w, h, &mut drawn.borrow_mut()));
        }
        // A new width needs a new layout: the update pass makes it.
        widget.connect_resize(|_, _, _| crate::gtk_ui::later());
        // Drawn again as the scrolled window moves, since only the part
        // in view is drawn.
        widget.connect_map(|area| {
            if let Some(sw) = area.ancestor(gtk::ScrolledWindow::static_type())
                && let Ok(sw) = sw.downcast::<gtk::ScrolledWindow>()
            {
                let weak = area.downgrade();
                sw.vadjustment().connect_value_changed(move |_| {
                    if let Some(a) = weak.upgrade() {
                        a.queue_draw();
                    }
                });
            }
        });
        {
            let drawn = drawn.clone();
            widget.connect_query_tooltip(move |_, x, y, _, tip| {
                let d = drawn.borrow();
                match d.page.as_ref().and_then(|p| p.link_at(x as f32, y as f32)) {
                    Some(url) => {
                        tip.set_text(Some(url));
                        true
                    }
                    None => false,
                }
            });
        }
        {
            let motion = gtk::EventControllerMotion::new();
            let drawn = drawn.clone();
            motion.connect_motion(move |c, x, y| {
                let over = drawn
                    .borrow()
                    .page
                    .as_ref()
                    .is_some_and(|p| p.link_at(x as f32, y as f32).is_some());
                if let Some(w) = c.widget() {
                    w.set_cursor_from_name(over.then_some("pointer"));
                }
            });
            widget.add_controller(motion);
        }
        {
            let click = gtk::GestureClick::new();
            let drawn = drawn.clone();
            click.connect_released(move |g, _, x, y| {
                let url = drawn
                    .borrow()
                    .page
                    .as_ref()
                    .and_then(|p| p.link_at(x as f32, y as f32).map(str::to_string));
                if let Some(url) = url {
                    let parent = g.widget().and_then(|w| w.root()).and_downcast::<gtk::Window>();
                    ask_open_link(parent.as_ref(), &url);
                }
            });
            widget.add_controller(click);
        }
        DocArea {
            widget,
            drawn,
            theme,
            laid: None,
        }
    }

    /// Lays the document out again if the width changed, a picture
    /// arrived or it is another document; then draws.
    pub fn refresh(
        &mut self,
        id: u64,
        doc: &Doc,
        pictures: &BTreeMap<String, AssetHash>,
        renderer: &mut Renderer,
        assets: &Assets,
    ) {
        let width = self.widget.width();
        if width < 50 {
            // Not laid out by GTK yet: once it is, `resize` comes back here.
            return;
        }
        let have = pictures.values().filter(|h| assets.contains_key(h)).count();
        let key = (width, have, id);
        if self.laid == Some(key) {
            return;
        }
        let mut find = |s: &Source| match s {
            Source::Asset(name) => {
                let hash = *pictures.get(name)?;
                Some((hash, assets.get(&hash)?.clone()))
            }
            // Attachments arrive with forums and mail (4.4, 4.8).
            Source::Attachment(_) => None,
        };
        let mut warnings = Vec::new();
        let page = renderer.lay_out_document(doc, width as f32, &self.theme, &mut find, &mut warnings);
        for w in warnings {
            eprintln!("thea-term: {w}");
        }
        self.widget.set_content_height(page.height.ceil() as i32);
        let mut d = self.drawn.borrow_mut();
        d.page = Some(Rc::new(page));
        d.cache = None;
        self.laid = Some(key);
        self.widget.queue_draw();
    }
}

/// Draws the part of the page a scrolled window around it shows.
pub(crate) fn draw_visible(area: &gtk::DrawingArea, cr: &cairo::Context, w: i32, h: i32, drawn: &mut Drawn) {
    let Some(page) = &drawn.page else { return };
    let (mut top, mut bottom) = (0.0f64, f64::from(h));
    if let Some(sw) = area.ancestor(gtk::ScrolledWindow::static_type())
        && let Some(b) = area.compute_bounds(&sw)
    {
        top = top.max(-f64::from(b.y()));
        bottom = bottom.min(f64::from(sw.height()) - f64::from(b.y()));
    }
    if bottom - top < 1.0 {
        return;
    }
    let scale = area.scale_factor().max(1);
    let (top_i, height) = (top.floor() as i64, (bottom - top.floor()).ceil() as i32);
    let key = (top_i, w * scale, height * scale, scale);
    if drawn.cache.as_ref().is_none_or(|(k, _)| *k != key) {
        let surface = page
            .draw(
                top_i as f32,
                (w * scale) as u32,
                (height * scale) as u32,
                scale as f32,
            )
            .and_then(|pm| crate::gtk_ui::surface_of(&pm));
        drawn.cache = surface.map(|s| (key, s));
    }
    if let Some((_, s)) = &drawn.cache {
        let _ = cr.save();
        cr.translate(0.0, top_i as f64);
        cr.scale(1.0 / f64::from(scale), 1.0 / f64::from(scale));
        if cr.set_source_surface(s, 0.0, 0.0).is_ok() {
            let _ = cr.paint();
        }
        let _ = cr.restore();
    }
}

/// "Open this link?" with the whole address shown; the browser opens only
/// on "Open in my browser".
pub fn ask_open_link(parent: Option<&gtk::Window>, url: &str) {
    use crate::gtk_ui::{buttons, column, label, modal, pad, worded};
    let body = column(8);
    pad(&body, 18);
    body.set_width_request(380);
    body.append(&label("Open this link?", &["title-4"]));
    body.append(&label("It leads outside the board, to:", &[]));
    let shown = label(url, &["monospace"]);
    shown.set_selectable(true);
    body.append(&shown);
    let holder: Rc<RefCell<Option<gtk::Window>>> = Rc::default();
    let close = {
        let holder = holder.clone();
        move || {
            if let Some(w) = holder.borrow_mut().take() {
                w.destroy();
            }
        }
    };
    let open = {
        let (url, close) = (url.to_string(), close.clone());
        worded(
            "thea-open-outside-symbolic",
            "Open in my browser",
            "",
            move || {
                open_in_browser(&url);
                close();
            },
        )
    };
    let cancel = worded("window-close-symbolic", "Cancel", "", close.clone());
    body.append(&buttons(vec![cancel.clone(), open]));
    let w = modal(parent, "Open this link?", &body, close);
    cancel.grab_focus();
    *holder.borrow_mut() = Some(w);
}

/// Hands a checked link (http, https or mailto, no spaces) to the desktop.
/// No shell is involved: the address is one argument.
fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut cmd = std::process::Command::new("xdg-open");
    match cmd.arg(url).spawn() {
        // Waited for on the side, so no finished process is left behind.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("thea-term: could not open {url}: {e}"),
    }
}
