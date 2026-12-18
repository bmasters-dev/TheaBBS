//! The TheaBBS terminal (docs/terminal.md, plan-m2.md §2.4).
//!
//! `thea-term [host[:port]]`: opens on the board list, or calls a board at
//! once. Set `THEA_TERM_HOME` to keep the board list and cache somewhere
//! other than the usual config and cache folders.

mod admin;
mod boards;
mod bookmarks;
mod cache;
mod camera;
mod chat;
mod editor;
mod files;
mod forums;
mod gallery;
mod gtk_ui;
mod keys;
mod live;
mod mail;
mod music;
mod net;
mod notice;
mod player;
mod private;
mod profile;
mod reader;
mod screen_video;
mod search;
mod slots;
mod sounds;
mod spell;
mod stars;
mod transfers;
mod window;

use boards::{Boards, Entry, parse_address};
use cache::Cache;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use net::{FromNet, Link, Wake, dial};
use slots::{Sizes, SlotWin};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thea_canvas::{Input, ScreenView};
use thea_net::Pin;
use thea_proto::msg::{
    CONTROL, DialogKind, FieldValue, Nav, PROTOCOL, Patch, SCREEN, ScreenHash, SlotKind, ToServer, ToTerminal,
};
use thea_render::Renderer;
use thea_render::fonts::Fonts;
use thea_screen::resolve::{AssetHash, RItem, ResolvedScreen};
use thea_screen::types::{Cache as CacheKind, FieldKind};

const TERMINAL: &str = concat!("thea-term ", env!("CARGO_PKG_VERSION"));
/// Largest asset accepted (the server's own cap is far lower).
const MAX_ASSET: u64 = 64 * 1024 * 1024;

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("thea-term {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if args.len() > 1 || args.first().is_some_and(|a| a.starts_with('-')) {
        eprintln!("usage: thea-term [host[:port]]");
        std::process::exit(2);
    }
    let (config, cache) = folders();
    keys::ask_keyring();
    let boards = match Boards::load(&config.join("boards.ron")) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("thea-term: {e}");
            std::process::exit(1);
        }
    };
    let fonts = match Fonts::bundled() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("thea-term: cannot load the bundled fonts: {e}");
            std::process::exit(1);
        }
    };
    let sizes = Sizes::load(&config.join("windows.ron"));
    let gapp = gtk::Application::builder()
        .application_id("org.theabbs.Term")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    gapp.set_accels_for_action("win.back", &["<Alt>Left"]);
    gapp.set_accels_for_action("win.forward", &["<Alt>Right"]);
    gapp.set_accels_for_action("win.home", &["<Alt>Home"]);
    gapp.set_accels_for_action("win.full-screen", &["F11"]);
    gapp.set_accels_for_action("win.bookmark", &["<Ctrl>d"]);
    gapp.set_accels_for_action("win.bookmarks", &["<Ctrl>b"]);
    let parts = RefCell::new(Some((boards, sizes, fonts, config, cache, args.first().cloned())));
    gapp.connect_activate(move |gapp| {
        thea_canvas::gtk_view::use_mascot_icon("theabbs");
        thea_icons::install();
        let Some((boards, sizes, fonts, config, cache, call)) = parts.borrow_mut().take() else {
            return;
        };
        // The network thread wakes the window through this.
        let (wake_tx, mut wake_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let wake: Wake = Arc::new(move || {
            let _ = wake_tx.send(());
        });
        glib::spawn_future_local(async move {
            while wake_rx.recv().await.is_some() {
                gtk_ui::later();
            }
        });
        let ui = window::MainUi::new(gapp, Renderer::new(fonts));
        let main_window = ui.window.clone();
        let app = App {
            boards,
            sizes,
            cache: Cache::new(&cache, cache::CAP),
            view: ui.area.view.clone(),
            online: None,
            list: ListState::default(),
            key_prompt: None,
            call,
            spell: spell::Spell::load(&config),
            sounds: sounds::Sounds::load(&config),
            bookmarks: bookmarks::Prefs::load(&config),
            peek_bookmarks: None,
            videos: screen_video::ScreenVideos::default(),
            config: config.clone(),
            try_editor: None,
            quit_anyway: false,
            wake,
            ui: Some(ui),
        };
        app.view.borrow_mut().clear(None);
        let app = Rc::new(RefCell::new(app));
        gtk_ui::install(&app);
        // The window keeps the app; closing it hangs up and closes the rest.
        main_window.connect_destroy(move |_| {
            let mut a = app.borrow_mut();
            a.hang_up();
            a.online = None;
            a.try_editor = None;
        });
        // Toasts fade, "last visit" ages, transfers move: look again now and then.
        glib::timeout_add_local(Duration::from_millis(250), || {
            gtk_ui::later();
            glib::ControlFlow::Continue
        });
        gtk_ui::later();
        main_window.present();
    });
    gapp.run_with_args(&["thea-term"])
}

/// The config and cache folders.
fn folders() -> (PathBuf, PathBuf) {
    if let Some(home) = std::env::var_os("THEA_TERM_HOME") {
        let h = PathBuf::from(home);
        return (h.clone(), h.join("cache"));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"));
    let folders = (config.join("theabbs"), cache.join("theabbs"));
    // Before the rename (D-70) the folders were called "retrobbs": move them
    // across once, so the board list, keys and cache are kept.
    for (base, new) in [(&config, &folders.0), (&cache, &folders.1)] {
        let old = base.join("retrobbs");
        if !new.exists() && old.is_dir() {
            let _ = std::fs::rename(&old, new);
        }
    }
    folders
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ago(t: Option<i64>) -> String {
    let Some(t) = t else { return "never".into() };
    let s = now() - t;
    match s {
        i64::MIN..120 => "just now".into(),
        120..7200 => format!("{} minutes ago", s / 60),
        7200..172_800 => format!("{} hours ago", s / 3600),
        _ => format!("{} days ago", s / 86_400),
    }
}

#[derive(Default)]
struct ListState {
    /// The board being added (`None` index) or edited.
    editing: Option<(Option<usize>, Entry)>,
    removing: Option<usize>,
    /// A line for the member: (text, is it bad news).
    notice: Option<(String, bool)>,
}

struct KeyPrompt {
    board: usize,
    pinned: Pin,
    shown: Pin,
}

/// A call in progress.
struct Online {
    board: usize,
    link: Link,
    board_name: String,
    user: Option<String>,
    resume: Option<String>,
    hash: Option<ScreenHash>,
    screens: HashMap<ScreenHash, ResolvedScreen>,
    assets: BTreeMap<AssetHash, Arc<Vec<u8>>>,
    incoming: HashMap<AssetHash, Vec<u8>>,
    asked: HashSet<AssetHash>,
    /// A dialog from the board, or (id 0) from the terminal itself.
    dialog: Option<(u32, DialogKind)>,
    status: String,
    /// The line dropped; the session may be resumed (D-12).
    lost: Option<String>,
    size: ((u32, u32), Instant),
    /// Slot windows, by channel.
    slots: BTreeMap<u32, SlotWin>,
    /// The board's pictures, once asked for (the editor's picker).
    pictures: Option<Vec<(String, AssetHash)>>,
    /// Notices, pages and "do not disturb".
    live: live::Live,
    /// Goes up with every dialog from the board, so each gets its own window.
    dialog_seq: u64,
    /// Keys for private messages, once signed in.
    /// The download queue, once signed in.
    transfers: Option<transfers::Transfers>,
    keys: Option<keys::Keys>,
    /// Unread letters in the inbox, as the board last said.
    unread_mail: u32,
    /// Called again after a dropped line; cleared by `Resumed`. A screen
    /// before that means the board started a new session (#48).
    resuming: bool,
    /// Leaving was asked for while something was unsent: wait for "yes"
    /// (#59).
    leaving: Option<Leave>,
    /// The password fields of the last form sent, for `KeepSecrets`.
    sent_secrets: Vec<(u32, FieldValue)>,
    /// The board's key, as this call found it.
    board_key: Option<String>,
    /// The Admin windows the board lets this member open (plan-m6.md 6.4).
    powers: Vec<thea_proto::admin::AdminPage>,
    /// The remembered sign-in was offered: a call again after a dropped
    /// line offers it again (never on a call as someone else).
    remembered: bool,
    /// The protocol minor version both sides speak (from `Welcome`).
    minor: u16,
    /// The member's bookmarks on this board, once the board sent them
    /// (D-118): none for guests and older boards.
    bookmarks: Option<Vec<thea_proto::bookmarks::Category>>,
}

/// A way of leaving that would throw away a letter or message.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Leave {
    HangUp,
    /// A screen button that signs out.
    Press(u32),
    /// A screen menu item that signs out.
    Menu(u32),
    /// Closing the terminal's main window.
    Quit,
    /// Closing one window (by channel).
    Close(u32),
}

impl Online {
    /// What this board's files are named for: its key once dialed (#60).
    fn board_id(&self) -> Option<&str> {
        self.board_key.as_deref()
    }

    /// The first window holding unsent text: its channel and what it holds.
    fn unsent(&self) -> Option<(u32, &'static str)> {
        self.slots
            .iter()
            .find_map(|(c, w)| w.unsent().map(|what| (*c, what)))
    }

    /// The board did not keep the old session: its windows, sign-in and
    /// keys are gone with it, so nothing typed into them is lost unseen.
    fn forget_session(&mut self) {
        self.resuming = false;
        self.slots.clear();
        self.user = None;
        self.resume = None;
        self.keys = None;
        // A new session has no Admin windows until the board says so
        // again after signing in (S9, A24).
        self.powers.clear();
        self.unread_mail = 0;
        self.bookmarks = None;
        self.pictures = None;
        self.live = live::Live::default();
        self.status = "The board did not keep your place: sign in again".into();
    }

    /// Gets an asset from the cache, or asks the board for it.
    fn want(&mut self, cache: &Cache, h: AssetHash) {
        if self.assets.contains_key(&h) || self.asked.contains(&h) {
            return;
        }
        if let Some(data) = cache.asset(&h) {
            self.assets.insert(h, Arc::new(data));
        } else {
            self.asked.insert(h);
            self.link.send(SCREEN, ToServer::GetAsset { hash: h });
        }
    }
}

struct App {
    boards: Boards,
    /// Slot window sizes, per board and kind.
    sizes: Sizes,
    cache: Cache,
    /// The screen, shared with the main window's drawing area.
    view: Rc<RefCell<ScreenView>>,
    online: Option<Online>,
    list: ListState,
    key_prompt: Option<KeyPrompt>,
    /// A board to call at start, from the command line.
    call: Option<String>,
    spell: spell::Spell,
    /// Screens' sounds, and whether they play (#121).
    sounds: sounds::Sounds,
    /// The bookmarks sidebar: shown, and how (D-118).
    bookmarks: bookmarks::Prefs,
    /// Auto-hide's sidebar asked to come out (`true`) or go (`false`) by
    /// Ctrl+B or its own button; the window takes it.
    peek_bookmarks: Option<bool>,
    /// Screens' videos (D-113).
    videos: screen_video::ScreenVideos,
    /// The terminal's own folder (board list, keys, spelling).
    config: PathBuf,
    /// The "Try the editor" window.
    try_editor: Option<editor::TryWindow>,
    /// The member said to quit even with unsent text.
    quit_anyway: bool,
    /// Wakes the window when the network has something.
    wake: Wake,
    /// The main window's widgets (taken out while they are brought up to date).
    ui: Option<window::MainUi>,
}

impl App {
    fn notice(&mut self, text: impl Into<String>, bad: bool) {
        self.list.notice = Some((text.into(), bad));
    }

    // ----- calling -----------------------------------------------------

    fn hello(&self, token: Option<String>, resume: Option<String>, window: (u32, u32)) -> ToServer {
        let lang = std::env::var("LANG").unwrap_or_default();
        let lang = lang.split(['.', '@']).next().unwrap_or("").replace('_', "-");
        ToServer::Hello {
            protocol: PROTOCOL,
            terminal: TERMINAL.into(),
            os: std::env::consts::OS.into(),
            languages: if lang.is_empty() || lang == "C" {
                Vec::new()
            } else {
                vec![lang]
            },
            window,
            scale: 1.0,
            token,
            resume,
        }
    }

    fn call(&mut self, i: usize) {
        self.call_as(i, true);
    }

    /// Calls without the remembered sign-in (#77): someone else at this
    /// computer signs in. The remembered one stays for next time, unless
    /// the new sign-in is remembered in its place.
    fn call_as_someone_else(&mut self, i: usize) {
        self.call_as(i, false);
    }

    fn call_as(&mut self, i: usize, remembered: bool) {
        let Some(e) = self.boards.list.get(i) else { return };
        let (host, port) = match parse_address(&e.address) {
            Ok(a) => a,
            Err(why) => return self.notice(format!("{}: {why}", e.name), true),
        };
        let pin = e.pin.as_deref().and_then(Pin::parse);
        let named = e.by_name;
        let token = e.token.clone().filter(|_| remembered);
        let hello = self.hello(token, None, (1920, 1080));
        let name = e.name.clone();
        let link = dial(host, port, pin, named, hello, self.wake.clone());
        self.list.notice = None;
        self.view.borrow_mut().clear(Some(format!("Calling {name}…")));
        self.online = Some(Online {
            board: i,
            link,
            board_name: name,
            user: None,
            resume: None,
            hash: None,
            screens: HashMap::new(),
            assets: BTreeMap::new(),
            incoming: HashMap::new(),
            asked: HashSet::new(),
            dialog: None,
            status: "Calling…".into(),
            lost: None,
            size: ((0, 0), Instant::now()),
            slots: BTreeMap::new(),
            pictures: None,
            live: live::Live::default(),
            dialog_seq: 0,
            keys: None,
            transfers: None,
            unread_mail: 0,
            resuming: false,
            leaving: None,
            sent_secrets: Vec::new(),
            board_key: None,
            powers: Vec::new(),
            remembered,
            minor: 0,
            bookmarks: None,
        });
    }

    /// Calls again after a dropped line, asking for the same session.
    fn redial(&mut self) {
        let Some(o) = &self.online else { return };
        let Some(e) = self.boards.list.get(o.board) else {
            return;
        };
        let Ok((host, port)) = parse_address(&e.address) else {
            return;
        };
        let pin = e.pin.as_deref().and_then(Pin::parse);
        let named = e.by_name;
        // The remembered-computer token too: if the board no longer has
        // the session, it signs in afresh without asking.
        let token = e.token.clone().filter(|_| o.remembered);
        let hello = self.hello(token, o.resume.clone(), o.size.0);
        let link = dial(host, port, pin, named, hello, self.wake.clone());
        if let Some(o) = &mut self.online {
            o.link = link;
            o.lost = None;
            o.resuming = true;
            o.status = "Calling again…".into();
            o.screens.clear();
            o.hash = None;
        }
    }

    fn hang_up(&mut self) {
        if let Some(o) = &self.online {
            o.link.close();
        }
    }

    // ----- what the board sends -----------------------------------------

    fn poll(&mut self) {
        loop {
            let Some(o) = &self.online else { return };
            let Ok(m) = o.link.rx.try_recv() else { return };
            match m {
                FromNet::Dialed(pin, by_name) => {
                    let i = o.board;
                    let key = pin.to_string();
                    if let Some(e) = self.boards.list.get_mut(i) {
                        // A certificate for the board's name is checked the
                        // usual way each visit, so nothing is pinned (#20).
                        let (want_pin, want_named) = if by_name {
                            (None, true)
                        } else {
                            (e.pin.clone().or(Some(key.clone())), false)
                        };
                        if e.pin != want_pin || e.by_name != want_named {
                            e.pin = want_pin;
                            e.by_name = want_named;
                            let _ = self.boards.save();
                        }
                    }
                    if let Some(o) = &mut self.online {
                        o.status = "Connected".into();
                        o.board_key = Some(key);
                    }
                }
                FromNet::KeyChanged { pinned, shown } => {
                    self.key_prompt = Some(KeyPrompt {
                        board: o.board,
                        pinned,
                        shown,
                    });
                    self.online = None;
                    self.view.borrow_mut().clear(None);
                }
                FromNet::Closed { reason, bye } => {
                    if !bye && o.resume.is_some() && o.lost.is_none() {
                        if let Some(o) = &mut self.online {
                            o.lost = Some(reason);
                            o.status = "Line dropped".into();
                        }
                    } else {
                        let name = o.board_name.clone();
                        self.online = None;
                        self.view.borrow_mut().clear(None);
                        self.notice(format!("{name}: {reason}"), !bye);
                    }
                }
                FromNet::Message(channel, m) => self.message(channel, m),
            }
        }
    }

    fn message(&mut self, channel: u32, m: ToTerminal) {
        let Some(o) = &mut self.online else { return };
        if o.resuming
            && matches!(
                m,
                ToTerminal::ShowScreen { .. } | ToTerminal::ShowCached { .. } | ToTerminal::SignedIn { .. }
            )
        {
            o.forget_session();
        }
        match m {
            ToTerminal::Welcome { board, protocol, .. } => {
                // A board added by its address (on the command line) takes
                // the name it gives (T15).
                if let Some(e) = self.boards.list.get_mut(o.board)
                    && e.name == e.address
                    && !board.trim().is_empty()
                {
                    e.name = board.trim().to_string();
                    // Not saved is not lost: it is named again next time.
                    let _ = self.boards.save();
                }
                o.board_name = board;
                o.minor = thea_proto::msg::agreed_minor(protocol);
                o.status = "Connected".into();
                // A call is a visit, signed in or not (S25).
                if let Some(e) = self.boards.list.get_mut(o.board) {
                    e.last_visit = Some(now());
                    let _ = self.boards.save();
                }
            }
            ToTerminal::SignedIn { user, token, resume } => {
                o.status = format!("Signed in as {user}");
                let address = self
                    .boards
                    .list
                    .get(o.board)
                    .map(|e| e.address.clone())
                    .unwrap_or_default();
                o.keys = Some(match &o.board_key {
                    Some(key) => keys::Keys::start(&self.config, key, Some(&address), &user),
                    None => keys::Keys::start(&self.config, &address, None, &user),
                });
                let folder =
                    transfers::downloads_folder(&self.config).join(transfers::safe_name(&o.board_name, 0));
                let place = o.board_key.clone().unwrap_or_else(|| address.clone());
                o.transfers = Some(transfers::Transfers::start(&self.config, &place, &user, folder));
                o.user = Some(user);
                o.resume = Some(resume);
                let i = o.board;
                if let Some(e) = self.boards.list.get_mut(i) {
                    e.last_visit = Some(now());
                    if token.is_some() {
                        e.token = token;
                        o.remembered = true;
                    }
                    let _ = self.boards.save();
                }
            }
            ToTerminal::ForgetSignIn => {
                o.remembered = false;
                if let Some(e) = self.boards.list.get_mut(o.board) {
                    e.token = None;
                    let _ = self.boards.save();
                }
            }
            ToTerminal::Resumed { resume } => {
                if let Some(t) = &mut o.transfers {
                    t.interrupted(false);
                }
                o.resuming = false;
                o.resume = Some(resume);
                o.status = "Back on the line".into();
            }
            ToTerminal::ShowScreen { hash, screen } if channel != SCREEN => {
                // An add-on's window (addons.md §4); never cached.
                if o.slots.get(&channel).is_some_and(|w| w.kind == SlotKind::AddOn) {
                    // Its pictures: at hand, cached, or asked for.
                    let wanted = screen.asset_hashes();
                    for h in &wanted {
                        o.want(&self.cache, *h);
                    }
                    let pictures = wanted
                        .iter()
                        .filter_map(|h| o.assets.get(h).map(|d| (*h, d.clone())))
                        .collect();
                    if let Some(w) = o.slots.get_mut(&channel) {
                        w.pictures = pictures;
                        w.addon = Some((hash, *screen));
                    }
                }
            }
            ToTerminal::ShowScreen { hash, screen } => {
                let screen = *screen;
                if screen.cache == CacheKind::Persistent {
                    self.cache.put_screen(&hash, &screen);
                }
                o.screens.insert(hash, screen);
                self.show(hash);
            }
            ToTerminal::ShowCached { hash } => {
                if !o.screens.contains_key(&hash)
                    && let Some(s) = self.cache.screen(&hash)
                {
                    o.screens.insert(hash, s);
                }
                if o.screens.contains_key(&hash) {
                    self.show(hash);
                } else if o.minor >= 2 {
                    // Sent on an earlier visit and lost since: ask again (#22).
                    o.link.send(SCREEN, ToServer::GetScreen { hash });
                } else {
                    self.view.borrow_mut().clear(Some(
                        "The board showed a screen this terminal does not have.".into(),
                    ));
                }
            }
            ToTerminal::PatchScreen { hash, patches } => {
                if o.hash == Some(hash) {
                    for p in patches {
                        match p {
                            Patch::Select { control, on } => self.view.borrow_mut().select(control, on),
                            Patch::SetText { item, text } => {
                                self.view.borrow_mut().set_text(item as usize, &text)
                            }
                            Patch::Repaint => self.view.borrow_mut().redraw(),
                            Patch::Value { control, value } => {
                                self.view.borrow_mut().set_value(control, &value)
                            }
                            Patch::KeepSecrets => {
                                for (control, value) in &o.sent_secrets {
                                    self.view.borrow_mut().set_value(*control, value);
                                }
                            }
                        }
                    }
                }
            }
            ToTerminal::Asset {
                hash,
                offset,
                total,
                data,
            } => {
                if !o.asked.contains(&hash) || total > MAX_ASSET {
                    return;
                }
                let buf = o.incoming.entry(hash).or_default();
                if offset != buf.len() as u64 || offset + data.len() as u64 > total {
                    o.incoming.remove(&hash);
                    return;
                }
                buf.extend_from_slice(&data);
                if buf.len() as u64 == total {
                    let data = o.incoming.remove(&hash).unwrap_or_default();
                    o.asked.remove(&hash);
                    if AssetHash::of(&data) == hash {
                        self.cache.put_asset(&hash, &data);
                        let data = Arc::new(data);
                        o.assets.insert(hash, data.clone());
                        // An add-on window waiting for it.
                        for w in o.slots.values_mut() {
                            if w.addon
                                .as_ref()
                                .is_some_and(|(_, s)| s.asset_hashes().contains(&hash))
                            {
                                w.pictures.insert(hash, data.clone());
                            }
                        }
                        self.view.borrow_mut().add_asset(hash, data);
                        self.sounds.start(&o.assets);
                    }
                }
            }
            ToTerminal::PlaySound { hash } => {
                o.want(&self.cache, hash);
                self.sounds.play(hash, &o.assets);
            }
            ToTerminal::AssetMissing { hash } => {
                o.asked.remove(&hash);
            }
            ToTerminal::Dialog { id, kind } => {
                o.dialog_seq += 1;
                o.dialog = Some((id, kind));
            }
            ToTerminal::OpenSlot { channel: SCREEN, .. } => {}
            ToTerminal::OpenSlot {
                channel,
                kind,
                title,
                place,
            } => {
                // Opened again on resume: keep what it shows until the update.
                let mut w = o
                    .slots
                    .remove(&channel)
                    .unwrap_or_else(|| SlotWin::new(kind, title.clone()));
                w.kind = kind;
                w.title = title;
                w.place = place;
                if kind == SlotKind::Chat && w.chat.is_none() {
                    w.chat = Some(chat::ChatWin::default());
                }
                if kind == SlotKind::Private && w.private.is_none() {
                    w.private = Some(private::PrivateWin::default());
                }
                if kind == SlotKind::Mail && w.mail.is_none() {
                    w.mail = Some(mail::MailWin::new());
                }
                if kind == SlotKind::Transfers
                    && let Some(t) = &mut o.transfers
                {
                    t.opened(channel);
                }
                if kind == SlotKind::Libraries && w.files.is_none() {
                    // Gallery choices are kept per board and user, as the
                    // transfer queue is.
                    let place = o
                        .board_key
                        .clone()
                        .or_else(|| self.boards.list.get(o.board).map(|e| e.address.clone()));
                    let prefs = match (&o.user, place) {
                        (Some(u), Some(p)) => Some(gallery::Prefs::file(&self.config, &p, u)),
                        _ => None,
                    };
                    w.files = Some(files::FilesWin::new(prefs, o.user.clone()));
                }
                if kind == SlotKind::Profile && w.profile.is_none() {
                    w.profile = Some(profile::ProfileWin::default());
                }
                if kind == SlotKind::Search && w.search.is_none() {
                    w.search = Some(search::SearchWin::new(o.user.clone()));
                }
                if kind == SlotKind::Admin && w.admin.is_none() {
                    w.admin = Some(admin::AdminWin::default());
                }
                if kind == SlotKind::Forums && w.forum.is_none() {
                    w.forum = Some(forums::ForumWin::new());
                }
                o.slots.insert(channel, w);
            }
            ToTerminal::CloseSlot { channel } => {
                if o.slots
                    .remove(&channel)
                    .is_some_and(|w| w.kind == SlotKind::Transfers)
                    && let Some(t) = &mut o.transfers
                {
                    t.interrupted(true);
                }
            }
            ToTerminal::PlaceSlot { channel, place } => {
                if let Some(w) = o.slots.get_mut(&channel) {
                    // Taken out of its box, it comes to the front.
                    w.focus = place.is_none();
                    w.place = place;
                }
            }
            ToTerminal::FocusSlot { channel } => {
                if let Some(w) = o.slots.get_mut(&channel) {
                    w.focus = true;
                }
            }
            ToTerminal::DocumentText { cbor, pictures } => {
                if let Some(w) = o.slots.get_mut(&channel) {
                    // Checked here too: the terminal never trusts a board
                    // to have done it (content.md §1.3).
                    match thea_rtext::Doc::from_cbor(&cbor) {
                        Ok(doc) => {
                            let r = reader::Reader::new(doc, pictures);
                            let wanted: Vec<AssetHash> = r.picture_hashes().collect();
                            w.reader = Some(r);
                            w.broken = None;
                            for h in wanted {
                                o.want(&self.cache, h);
                            }
                        }
                        Err(e) => {
                            w.reader = None;
                            w.broken = Some(e.to_string());
                        }
                    }
                }
            }
            ToTerminal::PictureList { pictures } => {
                for (_, h) in &pictures {
                    o.want(&self.cache, *h);
                }
                o.pictures = Some(pictures);
            }
            ToTerminal::Forum(n) => {
                if let Some(f) = o.slots.get_mut(&channel).and_then(|w| w.forum.as_mut()) {
                    for h in f.news(n) {
                        o.want(&self.cache, h);
                    }
                }
            }
            ToTerminal::Files(n) if channel == SCREEN => self.videos.news(n),
            ToTerminal::Files(n) => {
                if let Some(f) = o.slots.get_mut(&channel).and_then(|w| w.files.as_mut()) {
                    for h in f.news(n) {
                        o.want(&self.cache, h);
                    }
                }
            }
            ToTerminal::Powers(p) => o.powers = p,
            ToTerminal::Bookmarks(list) => o.bookmarks = Some(list),
            ToTerminal::ShowBookmarks => {
                if !self.bookmarks.shown {
                    self.bookmarks.shown = true;
                    self.bookmarks.save(&self.config);
                }
                // Auto-hide brings it out until the pointer leaves it.
                self.peek_bookmarks = Some(true);
            }
            ToTerminal::Admin(n) => {
                if let Some(s) = o.slots.get_mut(&channel).and_then(|w| w.admin.as_mut()) {
                    s.news(n);
                }
            }
            ToTerminal::Profile(n) => {
                if let Some(p) = o.slots.get_mut(&channel).and_then(|w| w.profile.as_mut()) {
                    p.news(n);
                }
            }
            ToTerminal::Search(n) => {
                if let Some(s) = o.slots.get_mut(&channel).and_then(|w| w.search.as_mut()) {
                    s.news(n);
                }
            }
            ToTerminal::Transfer(n) => {
                if let Some(t) = &mut o.transfers {
                    t.news(n);
                }
            }
            ToTerminal::Chat(n) => {
                if let Some(c) = o.slots.get_mut(&channel).and_then(|w| w.chat.as_mut()) {
                    c.news(n);
                }
            }
            ToTerminal::Mail(n) => {
                if let Some(m) = o.slots.get_mut(&channel).and_then(|w| w.mail.as_mut()) {
                    m.news(n, o.keys.as_mut());
                }
            }
            ToTerminal::Private(n) => {
                if let Some(p) = o.slots.get_mut(&channel).and_then(|w| w.private.as_mut()) {
                    p.news(n);
                }
            }
            ToTerminal::UnreadMail(n) => o.unread_mail = n,
            ToTerminal::OnlineList { visitors } => {
                if let Some(w) = o.slots.get_mut(&channel) {
                    w.who = visitors;
                    w.who_at = Instant::now();
                }
            }
            ToTerminal::Notify(n) => o.live.notice(n),
            ToTerminal::ChatRequested {
                page,
                from,
                note,
                admin,
            } => o.live.chat_requested(live::ChatAsk {
                page,
                from,
                note,
                admin,
            }),
            ToTerminal::ChatRequestOver { page } => o.live.over(page),
            ToTerminal::DoNotDisturb(on) => o.live.busy = on,
            ToTerminal::MyKeys(m) => {
                if let Some(k) = &mut o.keys {
                    k.my_keys(m);
                }
            }
            ToTerminal::Keys { keys } => {
                if let Some(k) = &mut o.keys {
                    k.keys(keys);
                }
            }
            ToTerminal::KeysRefused(why) => o.live.notice(thea_proto::live::Notice::new(
                thea_proto::live::NoticeKind::Board,
                why,
            )),
            ToTerminal::Ping | ToTerminal::Pong | ToTerminal::Bye { .. } => {}
        }
    }

    /// Puts a screen on display and asks for any assets it lacks.
    fn show(&mut self, hash: ScreenHash) {
        let Some(o) = &mut self.online else { return };
        let Some(screen) = o.screens.get(&hash).cloned() else {
            return;
        };
        for h in screen.asset_hashes() {
            o.want(&self.cache, h);
        }
        let moved = o.hash != Some(hash);
        o.hash = Some(hash);
        o.dialog = None;
        self.sounds.show(&screen, &o.assets);
        self.videos.show(&screen, moved);
        self.view.borrow_mut().set(screen, o.assets.clone(), moved);
    }

    // ----- what the member does ------------------------------------------

    fn input(&mut self, inputs: Vec<Input>) {
        for i in inputs {
            let Some(o) = &mut self.online else { return };
            let Some(hash) = o.hash else { return };
            if o.lost.is_some() {
                return;
            }
            match i {
                Input::Press(control) => {
                    if o.leaving.is_none()
                        && o.unsent().is_some()
                        && self.view.borrow_mut().screen().is_some_and(|s| s.leaves(control))
                    {
                        o.leaving = Some(Leave::Press(control));
                        return;
                    }
                    let submit = self.view.borrow_mut().screen().is_some_and(|s| {
                        s.items.iter().any(
                            |i| matches!(i, RItem::Button { control: c, submit: true, .. } if *c == control),
                        )
                    });
                    if !submit {
                        o.link.send(SCREEN, ToServer::Pressed { hash, control });
                    } else if let Some(said) = self.view.borrow_mut().missing_field() {
                        o.dialog = Some((0, DialogKind::Message(said)));
                    } else {
                        let fields = self.view.borrow_mut().values();
                        o.sent_secrets = fields
                            .iter()
                            .filter(|(c, _)| {
                                self.view.borrow_mut().field_kind(*c) == Some(FieldKind::Password)
                            })
                            .cloned()
                            .collect();
                        o.link.send(
                            SCREEN,
                            ToServer::Submit {
                                hash,
                                control,
                                fields,
                            },
                        );
                    }
                }
                Input::AnyKey { key, .. } => o.link.send(SCREEN, ToServer::Key { hash, key }),
                Input::Video { control, click } => self.videos.click(control, click),
            }
        }
    }

    fn navigate(&self, nav: Nav) {
        if let Some(o) = &self.online
            && o.lost.is_none()
        {
            o.link.send(SCREEN, ToServer::Navigate(nav));
        }
    }

    /// Tells the board the canvas size, at most twice a second.
    fn resized(&mut self, size: (u32, u32)) {
        let Some(o) = &mut self.online else { return };
        if o.size.0 != size && o.size.1.elapsed() > Duration::from_millis(500) && o.lost.is_none() {
            o.size = (size, Instant::now());
            o.link.send(
                SCREEN,
                ToServer::Resize {
                    width: size.0,
                    height: size.1,
                    scale: 1.0,
                },
            );
        }
    }

    // ----- what the windows ask for ----------------------------------------

    /// Clicks and keys on the screen, unless a question is in the way.
    fn screen_input(&mut self, inputs: Vec<Input>) {
        let busy = self
            .online
            .as_ref()
            .is_none_or(|o| o.dialog.is_some() || o.lost.is_some() || o.leaving.is_some());
        if !busy {
            self.input(inputs);
        }
    }

    /// The pop-out button of an add-on in a box on the screen (D-119).
    pub fn pop_out(&mut self, channel: u32) {
        if let Some(o) = &self.online
            && o.lost.is_none()
        {
            o.link.send(CONTROL, ToServer::PopOut { channel });
        }
    }

    /// Clicks and keys in an add-on's window: sent on its channel.
    pub fn addon_input(&mut self, channel: u32, inputs: Vec<Input>) {
        let Some(o) = &self.online else { return };
        if o.lost.is_some() {
            return;
        }
        let Some(hash) = o
            .slots
            .get(&channel)
            .and_then(|w| w.addon.as_ref())
            .map(|(h, _)| *h)
        else {
            return;
        };
        for i in inputs {
            match i {
                Input::Press(control) => o.link.send(channel, ToServer::Pressed { hash, control }),
                Input::AnyKey { key, .. } => o.link.send(channel, ToServer::Key { hash, key }),
                // Videos play on the main screen only (D-113).
                Input::Video { .. } => {}
            }
        }
    }

    /// A screen menu item.
    fn menu_chosen(&mut self, control: u32) {
        let leaves = self.view.borrow().screen().is_some_and(|s| s.leaves(control));
        let Some(o) = &mut self.online else { return };
        if o.unsent().is_some() && leaves {
            o.leaving = Some(Leave::Menu(control));
            return;
        }
        if let Some(hash) = o.hash
            && o.lost.is_none()
        {
            o.link.send(SCREEN, ToServer::Menu { hash, control });
        }
    }

    /// Terminal → Disconnect.
    fn disconnect(&mut self) {
        if let Some(o) = &mut self.online
            && o.unsent().is_some()
        {
            o.leaving = Some(Leave::HangUp);
            return;
        }
        self.hang_up();
    }

    /// Sounds end with the call, and stop while the line is down.
    fn sound_check(&mut self) {
        match &mut self.online {
            None => self.sounds.reset(),
            Some(o) if o.lost.is_some() => self.sounds.stop(),
            Some(o) => {
                if let Some(p) = self.sounds.problem.take() {
                    o.status = p;
                }
            }
        }
        self.sounds.tick();
    }

    /// Screens' videos: they stop with the call and while the line is
    /// down; what they ask goes out on the screen's channel (D-113).
    fn video_check(&mut self) {
        match &mut self.online {
            Some(o) if o.lost.is_none() => {
                self.videos.tick();
                for ask in self.videos.outbox.drain(..) {
                    o.link.send(SCREEN, ToServer::Files(ask));
                }
                if let Some(p) = self.videos.problem.take() {
                    o.status = p;
                }
            }
            _ => {
                self.videos.stop();
                self.videos.outbox.clear();
            }
        }
        self.view.borrow_mut().set_videos(self.videos.looks());
    }

    /// Terminal → Play sounds.
    fn toggle_sounds(&mut self) {
        let on = !self.sounds.on;
        self.sounds.set_on(on);
    }

    fn toggle_do_not_disturb(&mut self) {
        if let Some(o) = &self.online
            && o.user.is_some()
        {
            o.link.send(CONTROL, ToServer::DoNotDisturb(!o.live.busy));
        }
    }

    /// "The line dropped" → Back to the board list.
    fn give_up(&mut self) {
        let Some(o) = &self.online else { return };
        let (name, reason) = (o.board_name.clone(), o.lost.clone().unwrap_or_default());
        self.online = None;
        self.view.borrow_mut().clear(None);
        self.notice(format!("{name}: {reason}"), true);
    }

    /// The board's dialog answered: OK or Yes (`true`), No or Cancel.
    fn answer_dialog(&mut self, yes: bool) {
        let Some(o) = &mut self.online else { return };
        let Some((id, kind)) = o.dialog.take() else { return };
        if matches!(kind, DialogKind::Confirm(_) | DialogKind::Ask { .. }) {
            o.link.send(SCREEN, ToServer::Answer { dialog: id, yes });
        }
    }

    /// The board's `Ask` dialog answered with text.
    fn reply_dialog(&mut self, text: String) {
        let Some(o) = &mut self.online else { return };
        let Some((id, _)) = o.dialog.take() else { return };
        o.link.send(SCREEN, ToServer::Reply { dialog: id, text });
    }

    /// The changed key: keep away (`false`) or trust it and call.
    fn key_answer(&mut self, trust: bool) {
        let Some(p) = self.key_prompt.take() else { return };
        let name = self
            .boards
            .list
            .get(p.board)
            .map(|e| e.name.clone())
            .unwrap_or_default();
        if !trust {
            self.notice(format!("{name}: not connected, because its key changed."), true);
            return;
        }
        if let Some(e) = self.boards.list.get_mut(p.board) {
            e.pin = Some(p.shown.to_string());
            e.token = None; // a token given to the old key's board is not offered to this one
            let _ = self.boards.save();
        }
        self.call(p.board);
    }

    /// The board editor's Save.
    fn save_board(&mut self) {
        let Some((index, mut entry)) = self.list.editing.clone() else {
            return;
        };
        if board_problem(&entry).is_some() {
            return;
        }
        entry.name = entry.name.trim().to_string();
        entry.address = entry.address.trim().to_string();
        match index {
            Some(i) => {
                if let Some(old) = self.boards.list.get(i)
                    && old.address != entry.address
                {
                    // Another machine: its key and token are not this one's.
                    entry.pin = None;
                    entry.by_name = false;
                    entry.token = None;
                }
                if let Some(slot) = self.boards.list.get_mut(i) {
                    *slot = entry;
                }
            }
            None => self.boards.list.push(entry),
        }
        self.list.editing = None;
        // Whatever went wrong before was about the old entry (#58).
        self.list.notice = None;
        self.save_list();
    }

    fn remove_board(&mut self, i: usize) {
        if i < self.boards.list.len() {
            self.boards.list.remove(i);
        }
        self.list.removing = None;
        self.save_list();
    }

    fn save_list(&mut self) {
        if let Err(e) = self.boards.save() {
            self.notice(format!("Could not save the board list: {e}"), true);
        }
    }

    /// The board from the command line: found in the list or added to it.
    fn call_from_command_line(&mut self) {
        let Some(address) = self.call.take() else { return };
        if let Err(why) = parse_address(&address) {
            return self.notice(format!("{address}: {why}"), true);
        }
        let i = match self.boards.list.iter().position(|e| e.address == address) {
            Some(i) => i,
            None => {
                self.boards.list.push(Entry {
                    name: address.clone(),
                    address,
                    ..Entry::default()
                });
                self.save_list();
                self.boards.list.len() - 1
            }
        };
        self.call(i);
    }

    /// A slot window's close box: closed on the board too, unless that
    /// would throw something away (#59).
    fn slot_close(&mut self, channel: u32) {
        let Some(o) = &mut self.online else { return };
        let Some(w) = o.slots.get_mut(&channel) else {
            return;
        };
        if w.unsent().is_some() {
            if o.leaving.is_none() {
                o.leaving = Some(Leave::Close(channel));
                // The question is asked over this window, kept in front (#72).
                w.focus = true;
            }
            return;
        }
        if o.slots
            .remove(&channel)
            .is_some_and(|w| w.kind == SlotKind::Transfers)
            && let Some(t) = &mut o.transfers
        {
            t.interrupted(true);
        }
        o.link.send(CONTROL, ToServer::CloseSlot { channel });
    }

    /// Window → a slot window's title, or "Bring all to the front".
    fn raise(&mut self, channel: Option<u32>) {
        let Some(o) = &mut self.online else { return };
        for (c, w) in o.slots.iter_mut() {
            if channel.is_none_or(|ch| ch == *c) {
                w.focus = true;
            }
        }
    }

    /// Closing the main window: `true` keeps it open, to ask about
    /// something unsent first.
    fn quit_requested(&mut self) -> bool {
        if self.quit_anyway {
            return false;
        }
        match &mut self.online {
            Some(o) if o.unsent().is_some() => {
                o.leaving.get_or_insert(Leave::Quit);
                true
            }
            _ => false,
        }
    }

    /// "Not sent yet": go back to it (`false`), or throw it away.
    fn leave_answer(&mut self, go: bool) {
        let Some(o) = &mut self.online else { return };
        let Some(leave) = o.leaving.take() else { return };
        if !go {
            let channel = match leave {
                Leave::Close(c) => Some(c),
                _ => o.unsent().map(|(c, _)| c),
            };
            if let Some(w) = channel.and_then(|c| o.slots.get_mut(&c)) {
                w.focus = true;
            }
            return;
        }
        match leave {
            Leave::HangUp => self.hang_up(),
            Leave::Press(control) => {
                if let Some(hash) = o.hash {
                    o.link.send(SCREEN, ToServer::Pressed { hash, control });
                }
            }
            Leave::Menu(control) => {
                if let Some(hash) = o.hash {
                    o.link.send(SCREEN, ToServer::Menu { hash, control });
                }
            }
            Leave::Quit => {
                self.quit_anyway = true;
                if let Some(ui) = &self.ui {
                    let w = ui.window.clone();
                    glib::idle_add_local_once(move || w.close());
                }
            }
            Leave::Close(c) => {
                o.slots.remove(&c);
                o.link.send(CONTROL, ToServer::CloseSlot { channel: c });
            }
        }
    }

    /// What "Not sent yet" asks about now: (what, window title, doing,
    /// the window it is in).
    fn leave_question(&mut self) -> Option<(String, String, &'static str, Option<gtk::Window>)> {
        let o = self.online.as_mut()?;
        let leave = o.leaving?;
        let Some((channel, what)) = (match leave {
            Leave::Close(c) => o.slots.get(&c).and_then(|w| w.unsent()).map(|w| (c, w)),
            _ => o.unsent(),
        }) else {
            // Sent or closed meanwhile: nothing to lose now.
            o.leaving = None;
            return None;
        };
        let title = o.slots.get(&channel).map(|w| w.title.clone()).unwrap_or_default();
        let doing = match leave {
            Leave::HangUp => "Disconnecting",
            Leave::Press(_) | Leave::Menu(_) => "Signing out",
            Leave::Quit => "Quitting",
            Leave::Close(_) => "Closing the window",
        };
        // Asked over the window that holds the unsent text (#72).
        let window = o.slots.get(&channel).and_then(SlotWin::window);
        Some((what.to_string(), title, doing, window))
    }

    fn answer_chat_request(&mut self, page: u64, answer: thea_proto::live::ChatAnswer) {
        let Some(o) = &mut self.online else { return };
        o.live.over(page);
        o.link.send(CONTROL, ToServer::ChatAnswer { page, answer });
    }

    /// Window → Keys and safety numbers.
    fn open_keys(&mut self) {
        if let Some(k) = self.online.as_mut().and_then(|o| o.keys.as_mut()) {
            k.window = true;
        }
    }

    /// Admin → one of its windows, by its place in `AdminPage::ALL`.
    fn open_admin(&mut self, n: u32) {
        let Some(page) = thea_proto::admin::AdminPage::ALL.get(n as usize).copied() else {
            return;
        };
        if let Some(o) = &self.online
            && o.lost.is_none()
            && o.powers.contains(&page)
        {
            o.link.send(CONTROL, ToServer::OpenAdmin(page));
        }
    }

    /// Asks the board about the member's bookmarks (D-118).
    fn bookmarks(&mut self, ask: thea_proto::bookmarks::BookmarkAsk) {
        if let Some(o) = &self.online
            && o.lost.is_none()
            && o.bookmarks.is_some()
        {
            let channel = if ask == thea_proto::bookmarks::BookmarkAsk::Here {
                SCREEN
            } else {
                CONTROL
            };
            o.link.send(channel, ToServer::Bookmarks(ask));
        }
    }

    /// A window's Bookmark button: what it shows, on its own channel.
    fn bookmark_window(&mut self, channel: u32) {
        if let Some(o) = &self.online
            && o.lost.is_none()
            && o.bookmarks.is_some()
        {
            o.link.send(
                channel,
                ToServer::Bookmarks(thea_proto::bookmarks::BookmarkAsk::Here),
            );
        }
    }

    /// Ctrl+B, Go → Bookmarks: shows or hides the sidebar.
    fn toggle_bookmarks(&mut self) {
        if self.bookmarks.style == bookmarks::Style::AutoHide {
            // Auto-hide: out now, away when the pointer leaves it.
            self.peek_bookmarks = Some(true);
            return;
        }
        self.bookmarks.shown = !self.bookmarks.shown;
        self.bookmarks.save(&self.config);
    }

    /// The sidebar's own Hide button.
    fn hide_bookmarks(&mut self) {
        if self.bookmarks.style == bookmarks::Style::AutoHide {
            self.peek_bookmarks = Some(false);
        } else if self.bookmarks.shown {
            self.toggle_bookmarks();
        }
    }

    /// Terminal → Bookmarks sidebar: beside the screen, over it, or hidden.
    fn bookmarks_style(&mut self, style: bookmarks::Style) {
        self.bookmarks.style = style;
        self.bookmarks.shown = true;
        self.bookmarks.save(&self.config);
    }

    /// Whether this call keeps bookmarks.
    fn has_bookmarks(&self) -> bool {
        self.online.as_ref().is_some_and(|o| o.bookmarks.is_some())
    }

    /// The main window, for dialogs over it.
    fn main_window(&self) -> Option<gtk::Window> {
        self.ui.as_ref().map(|u| u.window.clone().upcast())
    }

    /// The Admin windows on offer, for the menu.
    fn admin_pages(&self) -> Vec<thea_proto::admin::AdminPage> {
        self.online.as_ref().map(|o| o.powers.clone()).unwrap_or_default()
    }

    /// Window → Try the editor.
    fn open_try_editor(&mut self) {
        match &self.try_editor {
            Some(t) => t.raise(),
            None => self.try_editor = Some(editor::TryWindow::new()),
        }
    }

    /// Shows the "Try the editor" window, while it is open.
    fn try_editor_window(&mut self) {
        let App {
            online,
            view,
            spell,
            try_editor,
            ..
        } = self;
        let Some(t) = try_editor else { return };
        let on_call = online.is_some();
        let empty = reader::Assets::new();
        let mut want_pictures = false;
        let (assets, pictures) = match online {
            Some(o) => (&o.assets, o.pictures.as_deref()),
            None => (&empty, None),
        };
        let mut view = view.borrow_mut();
        let mut env = editor::Env {
            renderer: view.renderer(),
            assets,
            spell,
            pictures,
            online: on_call,
            want_pictures: &mut want_pictures,
        };
        t.show(&mut env);
        if want_pictures && let Some(o) = online {
            o.link.send(CONTROL, ToServer::ListPictures);
        }
    }

    /// A slot's place in the app, for its window's callbacks.
    fn slot_here(channel: u32) -> gtk_ui::Here<SlotWin> {
        gtk_ui::Here::new(move |app: &mut App| app.online.as_mut()?.slots.get_mut(&channel))
    }

    /// The place of one part of a slot (its search, its forum…).
    fn slot_part<T: 'static>(channel: u32, pick: fn(&mut SlotWin) -> Option<&mut T>) -> gtk_ui::Here<T> {
        gtk_ui::Here::new(move |app: &mut App| pick(app.online.as_mut()?.slots.get_mut(&channel)?))
    }

    // ----- the update pass ---------------------------------------------------

    /// Everything a frame used to do: read the network, show and refresh
    /// the slot windows, send what they asked for, bring the main window
    /// up to date.
    fn update(&mut self) {
        self.call_from_command_line();
        self.poll();
        self.sound_check();
        self.video_check();
        bookmarks::set_available(self.has_bookmarks());
        self.slot_windows();
        self.try_editor_window();
        if let Some(o) = &mut self.online
            && let Some(k) = &mut o.keys
        {
            k.tick();
            for m in k.outbox.drain(..) {
                o.link.send(CONTROL, m);
            }
        }
        if let Some(mut ui) = self.ui.take() {
            ui.refresh(self);
            self.ui = Some(ui);
        }
    }

    /// Shows and refreshes each slot window; sends what they asked for.
    fn slot_windows(&mut self) {
        let App {
            online,
            sizes,
            boards,
            view,
            spell,
            cache,
            ..
        } = self;
        let Some(o) = online else { return };
        let mut want_pictures = false;
        let board = o
            .board_id()
            .map(str::to_string)
            .or_else(|| boards.list.get(o.board).map(|e| e.address.clone()))
            .unwrap_or_default();
        {
            let mut view = view.borrow_mut();
            let renderer = view.renderer();
            let toasts = o.live.toasts();
            for (channel, w) in o.slots.iter_mut() {
                // A forum window is named after the forum it shows now.
                let title = w.forum.as_ref().and_then(|f| f.forum_title()).unwrap_or(&w.title);
                let title = format!("{title} \u{b7} {}", o.board_name);
                let mut env = editor::Env {
                    renderer: &mut *renderer,
                    assets: &o.assets,
                    spell: &mut *spell,
                    pictures: o.pictures.as_deref(),
                    online: true,
                    want_pictures: &mut want_pictures,
                };
                let size = sizes.get(&board, w.kind);
                if let Some(now) = w.show(
                    *channel,
                    &title,
                    size,
                    &mut env,
                    o.keys.as_mut(),
                    o.transfers.as_mut(),
                ) {
                    sizes.set(&board, w.kind, now);
                }
                w.toasts(&toasts);
            }
        }
        // Files chosen for download, and what the queue asks.
        for w in o.slots.values_mut() {
            if let (Some(f), Some(t)) = (&mut w.files, &mut o.transfers) {
                for info in f.downloads.drain(..) {
                    t.add(&info);
                }
                for r in f.uploads.drain(..) {
                    t.add_upload(r);
                }
            }
        }
        if let Some(t) = &mut o.transfers {
            for library in t.landed.drain(..) {
                for w in o.slots.values_mut() {
                    if let Some(f) = &mut w.files {
                        f.landed(library);
                    }
                }
            }
            for file in t.counted.drain(..) {
                for w in o.slots.values_mut() {
                    if let Some(f) = &mut w.files {
                        f.counted(file);
                    }
                }
            }
            t.poll();
            for (channel, m) in t.outbox.drain(..) {
                match (channel, &m) {
                    (_, ToServer::OpenTransfers) => o.link.send(CONTROL, m),
                    (Some(c), _) => o.link.send(c, m),
                    // The window closed under it: asked again when it opens.
                    (None, _) => {}
                }
            }
        }
        // What the windows asked for, and pages from who's-online.
        let mut wanted = Vec::new();
        for (channel, w) in o.slots.iter_mut() {
            if let Some(connection) = w.page.take() {
                let note = std::mem::take(&mut w.note);
                o.link.send(CONTROL, ToServer::ChatRequest { connection, note });
            }
            if let Some(c) = &mut w.chat {
                for ask in c.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Chat(ask));
                }
            }
            if let Some(f) = &mut w.forum {
                for ask in f.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Forum(ask));
                }
            }
            if let Some(f) = &mut w.files {
                for ask in f.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Files(ask));
                }
                wanted.extend(f.take_wants());
            }
            if let Some(s) = &mut w.search {
                for ask in s.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Search(ask));
                }
                for (what, reason) in s.reports.drain(..) {
                    o.link.send(*channel, ToServer::Report { what, reason });
                }
            }
            if let Some(p) = &mut w.profile {
                for ask in p.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Profile(ask));
                }
            }
            if let Some(s) = &mut w.admin {
                for ask in s.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Admin(ask));
                }
            }
            if let Some(p) = &mut w.private {
                for ask in p.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Private(ask));
                }
            }
            if let Some(m) = &mut w.mail {
                for ask in m.outbox.drain(..) {
                    o.link.send(*channel, ToServer::Mail(ask));
                }
            }
        }
        // Thumbnails and large copies the galleries came to.
        for h in wanted {
            o.want(cache, h);
        }
        if want_pictures {
            o.link.send(CONTROL, ToServer::ListPictures);
        }
        sizes.save();
    }

    /// The main window's title.
    fn title(&self) -> String {
        match &self.online {
            None => "thea-term".to_string(),
            Some(o) => match self.view.borrow().screen() {
                Some(s) if !s.title.is_empty() => {
                    format!("{} \u{2014} {} \u{2014} thea-term", s.title, o.board_name)
                }
                _ => format!("{} \u{2014} thea-term", o.board_name),
            },
        }
    }
}

/// What is wrong with a board entry, if anything.
fn board_problem(entry: &Entry) -> Option<String> {
    if entry.name.trim().is_empty() {
        Some("Give the board a name.".to_string())
    } else {
        parse_address(&entry.address).err()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.hang_up();
    }
}
