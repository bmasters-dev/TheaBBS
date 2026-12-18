//! One member's session: sign-in, the screen on display, history, dialogs and
//! timers (protocol.md §5 to §7, plan-m2.md §2.3).
//!
//! A session outlives its connection by up to a minute (D-12), so it holds
//! no socket: it reads decoded input and leaves its replies in `out`.

use crate::activity;
use crate::board::{Board, Online};
use crate::documents;
use crate::expiry::{self, Expiry};
use crate::facts::{self, Table};
use crate::form::{self, Form, Refusal};
use crate::forums;
use crate::join::{self, JoinMode};
use crate::twostep;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use thea_proto::bookmarks::BookmarkAsk;
use thea_proto::files::{FileAsk, FileNews};
use thea_proto::forum::{ForumAsk, ForumNews};
use thea_proto::live::{Notice, NoticeKind};
use thea_proto::msg::{
    self, CONTROL, DialogKind, FieldValue, MAX_SLOTS, Nav, Patch, SCREEN, ScreenHash, SlotKind, ToServer,
    ToTerminal,
};
use thea_screen::placeholder::fill;
use thea_screen::resolve::{AssetHash, Control, RItem, RKey, Resolution, resolve};
use thea_screen::types::{Action, Cache, TemplateMode};
use thea_store::limiter::Limits;
use thea_store::{Apply, SignInError, SignInErrorOr, User, username};
use tokio::time::Instant;
use tracing::{debug, info, warn};

/// Screens a member may see before signing in.
pub const OPEN: [&str; 7] = [
    "sign_in",
    "new_member",
    "totp",
    "totp_setup",
    "change_password",
    "missing",
    "error",
];

/// Said for anything M2 does not do yet.
pub const NOT_YET: &str = "That is not on this board yet.";
/// The longest "where I am" and "about me" lines (#77).
pub const PROFILE_LOCATION: usize = 40;
pub const PROFILE_ABOUT: usize = 160;
/// Board setting: the template new accounts get (a JSON string).
pub const NEW_MEMBER_TEMPLATE: &str = "board.new_member_template";
/// What happens to an account past its end date (accounts.md §5): a
/// template's name (JSON text) to put it on, or `"refuse"`. Unset, the
/// account carries on and screens see `session.expired`.
pub use crate::expiry::EXPIRED;
use thea_screen::FORMLESS;
/// The account number guests are given: no account has it.
pub const GUEST_ID: i64 = 0;
pub const DEFAULT_NEW_MEMBER_TEMPLATE: &str = crate::starter::NEW_MEMBER;
const WRONG: &str = "Wrong username or password.";
/// Said when a remembered sign-in no longer works.
const FORGOTTEN: &str = "This computer no longer remembers you: it was forgotten from another computer, or the remembering ran out. Please sign in with your password.";

mod addon;
mod admin;
mod bookmarks;
mod chat;
pub(crate) mod clock;
mod credits;
mod keys;
mod live;
mod mail;
mod moderate;
mod private;
mod profile;
mod search;
mod stream;
mod transfer;
mod upload;
mod view;

/// Asset bytes per `Asset` message.
const ASSET_CHUNK: usize = 60 * 1024;
/// Hostile messages tolerated before the session is dropped.
const HOSTILE_LIMIT: u32 = 20;
/// Assets remembered for `GetAsset`; past this the oldest screens' go.
const ASSET_LIMIT: usize = 4096;
/// Media copies remembered for `GetAsset`; past this all are forgotten and
/// the next lists name them again.
const MEDIA_LIMIT: usize = 100_000;

/// Where a member is in signing in (protocol.md §5): password, then the
/// two-step code, a new password, and two-step set-up, as each applies.
/// What a join is told when its handle cannot be had.
const TAKEN: &str = "That username is taken. Please choose another.";

#[derive(Debug)]
enum Stage {
    SignIn,
    /// The password was right; the two-step code is next.
    Code {
        user: User,
        remember: bool,
    },
    /// Signed in with a temporary password, which must be changed first.
    ChangePassword {
        user: User,
        remember: bool,
        /// Two-step sign-in was passed on the way here.
        trusted: bool,
    },
    /// The board requires two-step sign-in and this account has none yet.
    Setup {
        user: User,
        remember: bool,
    },
    In(User),
}

/// Two-step sign-in being set up: the secret, kept here until the first
/// code confirms it, and its QR code.
#[derive(Debug)]
struct SettingUp {
    secret: [u8; twostep::SECRET_LEN],
    qr: Arc<Vec<u8>>,
}

/// How a typed two-step code went.
enum CodeCheck {
    Right,
    Wrong,
    Used,
}

#[derive(Debug)]
struct Shown {
    name: String,
    res: Resolution,
    hash: ScreenHash,
    /// The `form.*` values it was drawn with (an error under a form): a
    /// refresh draws it with them again, or it would look changed and lose
    /// the error (#111).
    form: BTreeMap<String, String>,
}

#[derive(Debug)]
enum Pending {
    /// A `Confirm`: the actions for Yes and for No.
    Actions { yes: Vec<Action>, no: Vec<Action> },
    /// The `Ask` after "Ask the admin to chat" found nobody.
    AdminMessage,
    /// A `Purchase` to confirm (M6 step 6.3).
    Purchase {
        item: String,
        price: i64,
        then: Vec<Action>,
    },
    /// A download with a price to confirm (Q7).
    PayFile { channel: u32, file: i64, from: u64 },
}

/// What the member's terminal told us in `Hello`.
#[derive(Debug, Clone, Default)]
pub struct Visitor {
    pub address: String,
    pub terminal: String,
    pub os: String,
    pub window: (u32, u32),
    pub local: bool,
    /// The protocol minor version both sides speak (protocol.md §4).
    pub minor: u16,
}

/// An open slot window other than the main one.
#[derive(Debug, Clone)]
struct Slot {
    kind: SlotKind,
    title: String,
    /// What it shows, kept for a resumed session (a document's CBOR).
    data: Option<Arc<Vec<u8>>>,
    /// A document's board pictures: name, hash and bytes.
    pictures: Vec<(String, AssetHash, Arc<Vec<u8>>)>,
    /// A Forums window's forum when opened.
    forum: i64,
    /// A Chat window's room.
    room: i64,
    /// A private chat's other end.
    private: Option<private::PrivateLink>,
    /// A document's name, so pressing its button again finds the window.
    document: Option<String>,
    /// Which Admin window this is (plan-m6.md 6.4).
    admin: Option<thea_proto::admin::AdminPage>,
    /// An Activity log window's filter, to follow new rows.
    log: Option<admin::LogWatch>,
    /// A Search window's last words, to search again when a profile is
    /// hidden or shown (the guide test's C28).
    searched: Option<String>,
    /// An add-on window's add-on, and what it shows.
    addon: Option<String>,
    drawn: Option<Arc<addon::Drawn>>,
    /// The add-on window's screens just before, newest first: a click or
    /// key the member made on one of them, before the next arrived, still
    /// counts (games redraw every second).
    earlier: std::collections::VecDeque<Arc<addon::Drawn>>,
    /// A Files window's library list as last sent, so a change is sent
    /// once and nothing else is (#73).
    libraries: Option<Vec<thea_proto::files::LibraryInfo>>,
    /// A Chat window was told its room keeps a log (T18).
    logged: bool,
    /// An add-on's window in its box on the screen shown (D-119): it
    /// closes when a screen without that box goes up.
    boxed: bool,
}

#[derive(Debug)]
pub struct Session {
    board: Arc<Board>,
    pub visitor: Visitor,
    stage: Stage,
    new_member: bool,
    /// A guest call: no account behind it.
    guest: bool,
    setting_up: Option<SettingUp>,
    history: Vec<String>,
    pos: usize,
    shown: Option<Shown>,
    /// `form.*` values and field values for the next screen shown.
    form_values: BTreeMap<String, String>,
    keep: BTreeMap<String, FieldValue>,
    dialogs: BTreeMap<u32, Pending>,
    next_dialog: u32,
    /// Screens this connection has been sent, for `ShowCached`.
    sent: HashSet<ScreenHash>,
    assets: BTreeMap<AssetHash, Arc<Vec<u8>>>,
    /// Thumbnails and large copies this member was told of, kept on disk
    /// and read when asked for (D-54).
    media: BTreeMap<AssetHash, std::path::PathBuf>,
    /// Pictures viewed this call: again is free (D-57).
    viewed: HashSet<i64>,
    /// The video being played in a viewer.
    stream: Option<stream::Streaming>,
    /// Per video, the byte ranges this call already paid for.
    streamed: std::collections::HashMap<i64, Vec<(u64, u64)>>,
    timers: Vec<(Instant, Vec<Action>)>,
    /// When to fill in the screen's clock and "minutes on" again (#57).
    tick: Option<Instant>,
    /// The next screen asks the terminal to put its passwords back (#58).
    keep_secrets: bool,
    started: Instant,
    /// When the call began, for the "call" allowance period.
    visit_started: i64,
    /// The download under way, if any.
    download: Option<transfer::Outgoing>,
    /// The upload under way, if any.
    upload: Option<upload::Incoming>,
    /// A file is on its way, as who's-online last heard (#73).
    moving: bool,
    /// Time on the board (M6 step 6.2).
    clock: clock::Clock,
    /// This call's uploads waiting for the admin, to say when approved.
    /// Uploads waiting for the admin: (file, name, library title).
    waiting_uploads: Vec<(i64, String, String)>,
    /// This admin was told a newer version is installed (M9 step 9.2).
    told_update: bool,
    previous_visit: Option<i64>,
    hostile: u32,
    /// BLAKE3 of the current resume token.
    pub resume_hash: Option<[u8; 32]>,
    online: Option<Online>,
    /// A page this member sent, still ringing.
    chat_request: Option<live::ChatRequest>,
    /// Pages to this member not yet answered: page → the pager's connection.
    asked: BTreeMap<u64, u32>,
    /// When this member's recent chat lines were said (the flood limit).
    said: VecDeque<Instant>,
    /// A letter arrived: the unread count is sent after delivering.
    mail_news: bool,
    /// Private chat windows opened, waiting to be sent `Start`.
    starts: Vec<u32>,
    /// Open slots other than the main window, by channel.
    slots: BTreeMap<u32, Slot>,
    /// What add-ons asked for this member's windows, to do after `deliver`.
    addon_news: Vec<(String, thea_addon::Out)>,
    /// Screens add-ons moved the member to since the member last did
    /// something: a limit, so one cannot keep them moving for ever.
    addon_hops: u8,
    next_channel: u32,
    /// The Admin windows the terminal was last told it may open.
    powers_sent: Option<Vec<thea_proto::admin::AdminPage>>,
    /// The newest activity entry this session has looked through, for
    /// news about the member (their picture removed, their words cleared).
    seen_activity: i64,
    /// The newest letter waiting for the member's keys already told of.
    seen_waiting: i64,
    /// The remember-me token this call was given, if any: the computer
    /// it is on, which "forget the others" keeps.
    token: Option<String>,
    /// When this member last sent a picture, to keep them from sending
    /// one after another (each takes some work).
    last_picture: Option<std::time::Instant>,
    /// An admin disconnected this call (from the mailbox): by whom, and why.
    kicked: Option<(String, String)>,
    /// Messages to send, by channel, oldest first.
    pub out: Vec<(u32, ToTerminal)>,
    /// Set once the session is over; `out` then ends with `Bye`.
    pub ended: bool,
}

impl Session {
    pub fn new(board: Arc<Board>, visitor: Visitor) -> Session {
        let seen_activity = *board.activity.borrow();
        Session {
            board,
            visitor,
            stage: Stage::SignIn,
            new_member: false,
            guest: false,
            setting_up: None,
            history: Vec::new(),
            pos: 0,
            shown: None,
            form_values: BTreeMap::new(),
            keep: BTreeMap::new(),
            dialogs: BTreeMap::new(),
            next_dialog: 1,
            sent: HashSet::new(),
            assets: BTreeMap::new(),
            media: BTreeMap::new(),
            viewed: HashSet::new(),
            stream: None,
            streamed: std::collections::HashMap::new(),
            timers: Vec::new(),
            tick: None,
            clock: clock::Clock::default(),
            keep_secrets: false,
            started: Instant::now(),
            visit_started: thea_store::now(),
            download: None,
            upload: None,
            moving: false,
            waiting_uploads: Vec::new(),
            told_update: false,
            previous_visit: None,
            hostile: 0,
            resume_hash: None,
            online: None,
            chat_request: None,
            asked: BTreeMap::new(),
            said: VecDeque::new(),
            mail_news: false,
            starts: Vec::new(),
            slots: BTreeMap::new(),
            addon_news: Vec::new(),
            addon_hops: 0,
            next_channel: SCREEN + 1,
            powers_sent: None,
            seen_activity,
            seen_waiting: 0,
            token: None,
            last_picture: None,
            kicked: None,
            out: Vec::new(),
            ended: false,
        }
    }

    pub fn user(&self) -> Option<&User> {
        match &self.stage {
            Stage::In(u) => Some(u),
            _ => None,
        }
    }

    /// Whether a dropped connection may come back to this session.
    pub fn can_resume(&self) -> bool {
        !self.ended && self.user().is_some() && self.resume_hash.is_some()
    }

    /// The first thing after `Welcome`: a token sign-in, or the sign-in screen.
    pub async fn start(&mut self, token: Option<String>) {
        self.out.push((
            CONTROL,
            ToTerminal::OpenSlot {
                channel: SCREEN,
                kind: SlotKind::Screen,
                title: self.board.config.board.name.clone(),
                place: None,
            },
        ));
        if let Some(t) = token {
            match self.board.store.use_token(&t).await {
                Ok(Some((user, trusted))) if !user.must_change_password => {
                    info!(user = %user.username, address = %self.visitor.address, trusted, "token sign-in");
                    if let Err(e) = self
                        .board
                        .store
                        .note_sign_in(user.id, &self.visitor.address)
                        .await
                    {
                        warn!("recording a token sign-in: {e}");
                    }
                    // A trusted device skips the code (D-34); any other
                    // token still needs it if the account has two-step on.
                    let trusted = trusted && user.two_step;
                    return self.proceed(user, true, trusted).await;
                }
                Ok(Some((user, _))) => {
                    info!(user = %user.username, "token sign-in refused: a new password must be chosen first");
                    self.restart("sign_in").await;
                    return self.message("Please sign in with your password: you need to choose a new one.");
                }
                Ok(None) => {
                    // Forgotten from another computer, run out, or the
                    // account is gone: the terminal drops it, and the
                    // member hears why the board asks (the guide test's A25).
                    info!(address = %self.visitor.address, "a remembered sign-in is no longer valid");
                    self.out.push((CONTROL, ToTerminal::ForgetSignIn));
                    self.restart("sign_in").await;
                    return self.message(FORGOTTEN);
                }
                Err(e) => warn!("checking a token: {e}"),
            }
        }
        self.restart("sign_in").await;
    }

    /// This computer's remembered sign-in ended elsewhere while the member is
    /// on: it is dropped and the screens drawn again (the guide test's A25).
    pub(crate) async fn check_token(&mut self) {
        let Some(t) = self.token.clone() else { return };
        if matches!(self.board.store.token_alive(&t).await, Ok(false)) {
            self.token = None;
            self.out.push((CONTROL, ToTerminal::ForgetSignIn));
            self.reshow().await;
            self.notify(
                NoticeKind::Board,
                "This computer no longer remembers you: next time it asks for your password.",
            );
        }
    }

    /// After a reconnect: a new resume token, and the screen sent again.
    pub async fn resumed(&mut self, visitor: Visitor) -> bool {
        info!(address = %visitor.address, was = %self.visitor.address, "session resumed");
        self.visitor = visitor;
        self.sent.clear();
        self.dialogs.clear();
        self.ended = false;
        // Chunks on the old line are lost: the terminal asks again from
        // what it has, and offers its upload again.
        self.download = None;
        self.upload = None;
        let Some(resume) = self.new_resume_token() else {
            return false;
        };
        self.out.push((CONTROL, ToTerminal::Resumed { resume }));
        self.powers_sent = None;
        self.send_powers().await;
        self.send_bookmarks().await;
        self.out.push((
            CONTROL,
            ToTerminal::OpenSlot {
                channel: SCREEN,
                kind: SlotKind::Screen,
                title: self.board.config.board.name.clone(),
                place: None,
            },
        ));
        self.reshow().await;
        for (channel, slot) in self.slots.clone() {
            self.out.push((
                CONTROL,
                ToTerminal::OpenSlot {
                    channel,
                    kind: slot.kind,
                    title: slot.title,
                    place: slot.addon.filter(|_| slot.boxed),
                },
            ));
            self.fill_slot(channel);
            if slot.kind == SlotKind::Forums {
                self.fill_forums(channel).await;
            }
            if slot.kind == SlotKind::Libraries {
                self.files_answer(channel, FileAsk::Libraries).await;
            }
            if slot.kind == SlotKind::Chat {
                self.fill_chat(channel).await;
            }
            if slot.kind == SlotKind::Mail {
                self.fill_mail(channel).await;
            }
            if slot.kind == SlotKind::Profile {
                self.fill_profile(channel).await;
            }
            if slot.kind == SlotKind::AddOn {
                self.redraw_addon(channel);
            }
        }
        self.send_unread().await;
        true
    }

    fn new_resume_token(&mut self) -> Option<String> {
        let mut b = [0u8; 32];
        if getrandom::fill(&mut b).is_err() {
            self.end("The board could not make a session key.");
            return None;
        }
        let token: String = b.iter().map(|x| format!("{x:02x}")).collect();
        self.resume_hash = Some(*blake3::hash(token.as_bytes()).as_bytes());
        Some(token)
    }

    pub fn end(&mut self, reason: &str) {
        if !self.ended {
            self.out.push((
                CONTROL,
                ToTerminal::Bye {
                    reason: reason.into(),
                },
            ));
            self.ended = true;
        }
    }

    fn hostile(&mut self, what: &str) {
        self.hostile += 1;
        warn!(address = %self.visitor.address, "ignored: {what}");
        if self.hostile >= HOSTILE_LIMIT {
            self.end("Too many messages that made no sense.");
        }
    }

    // ----- input -------------------------------------------------------

    /// One message from the terminal.
    pub async fn input(&mut self, channel: u32, bytes: &[u8]) {
        let m: ToServer = match msg::decode(bytes) {
            Ok(m) => m,
            Err(e) if channel == CONTROL => {
                warn!(address = %self.visitor.address, "unknown control message: {e}");
                return self.end("The terminal sent a message this board does not know.");
            }
            Err(e) => return self.hostile(&format!("unknown message on channel {channel}: {e}")),
        };
        if channel != CONTROL && channel != SCREEN && !self.slots.contains_key(&channel) {
            return self.hostile(&format!("message on channel {channel}, which is not open"));
        }
        if self.clock.out && !clock::open_when_out(&m) {
            return self.message(clock::ONLY_WHEN_OUT);
        }
        // The member did something themselves (not the terminal fetching
        // pictures for a screen it was sent): add-ons may move them again.
        if matches!(
            m,
            ToServer::Pressed { .. }
                | ToServer::Key { .. }
                | ToServer::Menu { .. }
                | ToServer::Submit { .. }
                | ToServer::Navigate(_)
        ) {
            self.addon_hops = 0;
        }
        match m {
            ToServer::Ping => self.out.push((CONTROL, ToTerminal::Pong)),
            ToServer::Pong => {}
            ToServer::Bye { .. } => self.end("Goodbye."),
            ToServer::Hello { .. } => self.end("Hello was sent twice."),
            ToServer::GetScreen { hash } => self.send_screen_again(hash),
            ToServer::Pressed { hash, control } if self.is_addon(channel) => {
                self.addon_pressed(channel, hash, control).await;
            }
            ToServer::Key { hash, key } if self.is_addon(channel) => {
                self.addon_key(channel, hash, &key).await
            }
            ToServer::Pressed { hash, control } => {
                if let Some(Control::Button { actions }) = self.control(&hash, control) {
                    if actions.iter().any(|a| matches!(a, Action::Submit { .. })) {
                        // A form button pressed without its form: checked as empty.
                        self.submit(&hash, control, &[]).await;
                    } else {
                        self.run(actions).await;
                    }
                } else {
                    self.hostile(&format!(
                        "press of control {control}, not a button on the screen on display"
                    ));
                }
            }
            ToServer::Menu { hash, control } => {
                if let Some(Control::MenuItem { actions }) = self.control(&hash, control) {
                    self.run(actions).await;
                } else {
                    self.hostile(&format!("menu item {control} is not on the screen on display"));
                }
            }
            ToServer::Key { hash, key } => {
                if let Some(actions) = self.key(&hash, &key) {
                    self.run(actions).await;
                }
            }
            ToServer::Submit {
                hash,
                control,
                fields,
            } => self.submit(&hash, control, &fields).await,
            ToServer::Navigate(nav) => match nav {
                Nav::Back => self.back().await,
                Nav::Forward => self.forward().await,
                Nav::Home => self.home().await,
                Nav::Bookmark => self.bookmark_ask(SCREEN, BookmarkAsk::Here).await,
                Nav::Bookmarks => self.show_bookmarks(),
                Nav::Jump(_) => self.message(NOT_YET),
            },
            ToServer::Resize { width, height, .. } => {
                self.visitor.window = (width.min(16_384), height.min(16_384));
            }
            ToServer::GetAsset { hash } => self.send_asset(hash).await,
            ToServer::ListPictures => self.list_pictures().await,
            ToServer::Forum(ask) => {
                if self.slots.get(&channel).map(|s| s.kind) != Some(SlotKind::Forums) {
                    return self.hostile(&format!(
                        "a forum request on channel {channel}, not a Forums window"
                    ));
                }
                self.forum_answer(channel, ask).await;
            }
            // A screen's video (D-113): found by name, then streamed, on the
            // screen's own channel.
            ToServer::Files(ask) if channel == SCREEN => {
                if self.user().is_none() || self.visitor.minor < 3 {
                    return self
                        .hostile("a screen video request before signing in, or from an older terminal");
                }
                match ask {
                    FileAsk::Find { library, name } => self.find_video(library, name).await,
                    FileAsk::Stream { .. } | FileAsk::StreamAck { .. } | FileAsk::StreamStop { .. } => {
                        self.stream_ask(SCREEN, ask).await;
                    }
                    _ => self.hostile("a files request on the screen's channel"),
                }
            }
            ToServer::Files(ask) => {
                if self.slots.get(&channel).map(|s| s.kind) != Some(SlotKind::Libraries) {
                    return self.hostile(&format!(
                        "a files request on channel {channel}, not a Files window"
                    ));
                }
                if self.user().is_none() {
                    return self.hostile("a files request before signing in");
                }
                self.files_answer(channel, ask).await;
            }
            ToServer::Search(ask) => {
                if self.slots.get(&channel).map(|s| s.kind) != Some(SlotKind::Search) {
                    return self.hostile(&format!("a search on channel {channel}, not the Search window"));
                }
                if self.user().is_none() {
                    return self.hostile("a search before signing in");
                }
                self.search_ask(channel, ask).await;
            }
            ToServer::Profile(ask) => {
                if self.slots.get(&channel).map(|s| s.kind) != Some(SlotKind::Profile) {
                    return self.hostile(&format!(
                        "a profile on channel {channel}, not the About you window"
                    ));
                }
                self.profile_ask(channel, ask).await;
            }
            ToServer::Report { what, reason } => self.report(what, &reason).await,
            ToServer::OpenAdmin(page) => {
                if self.user().is_none() {
                    return self.hostile("an Admin window before signing in");
                }
                self.open_admin(page).await;
            }
            ToServer::Admin(ask) => {
                if self.user().is_none() {
                    return self.hostile("an admin request before signing in");
                }
                self.admin_ask(channel, ask).await;
            }
            ToServer::Bookmarks(ask) => self.bookmark_ask(channel, ask).await,
            ToServer::OpenTransfers => self.open_transfers(),
            ToServer::Transfer(ask) => {
                if self.slots.get(&channel).map(|s| s.kind) != Some(SlotKind::Transfers) {
                    return self.hostile(&format!(
                        "a transfer on channel {channel}, not the Transfers window"
                    ));
                }
                self.transfer(channel, ask).await;
            }
            ToServer::Answer { dialog, yes } => match self.dialogs.remove(&dialog) {
                Some(Pending::Actions { yes: y, no }) => self.run(if yes { y } else { no }).await,
                Some(Pending::Purchase { item, price, then }) if yes => self.buy(&item, price, then).await,
                Some(Pending::PayFile { channel, file, from }) => {
                    self.pay_file(channel, file, from, yes).await
                }
                Some(Pending::Purchase { .. } | Pending::AdminMessage) | None => {}
            },
            ToServer::Chat(ask) => self.chat_ask(channel, ask).await,
            ToServer::Mail(ask) => self.mail_ask(channel, ask).await,
            ToServer::Private(ask) => self.private_ask(channel, ask),
            ToServer::GetMyKeys => self.send_my_keys().await,
            ToServer::PutKeys(k) => self.put_keys(k).await,
            ToServer::PutKeyBackup(b) => self.put_key_backup(b).await,
            ToServer::GetKeys { usernames } => self.get_keys(usernames).await,
            ToServer::Reply { dialog, text } => {
                if let Some(Pending::AdminMessage) = self.dialogs.remove(&dialog) {
                    self.leave_admin_message(&text).await;
                }
            }
            ToServer::ChatRequest { connection, note } => self.invite_to_chat(connection, &note).await,
            ToServer::ChatAnswer { page, answer } => self.answer_chat_request(page, answer),
            ToServer::DoNotDisturb(on) if self.user().is_some() => self.set_busy(on),
            ToServer::DoNotDisturb(_) => self.hostile("do not disturb before signing in"),
            ToServer::CloseSlot { channel: SCREEN } => self.end("Goodbye."),
            ToServer::PopOut { channel } => self.pop_out(channel),
            ToServer::CloseSlot { channel } => {
                if let Some(slot) = self.slots.remove(&channel) {
                    if slot.kind == SlotKind::Chat {
                        self.leave_chat(slot.room);
                    }
                    if let Some(link) = &slot.private {
                        self.leave_private(link);
                    }
                    if let Some(addon) = &slot.addon {
                        self.leave_addon(addon);
                    }
                    if self.download.as_ref().is_some_and(|d| d.channel() == channel) {
                        // The terminal keeps its queue; it asks again later.
                        self.download = None;
                    }
                    if self.upload.as_ref().is_some_and(|u| u.channel() == channel) {
                        // The partial file stays for a later try.
                        self.upload = None;
                    }
                    if self.stream.as_ref().is_some_and(|s| s.channel() == channel) {
                        self.end_stream().await;
                    }
                    self.tell_who();
                } else {
                    self.hostile(&format!("close of channel {channel}, which is not open"));
                }
            }
        }
    }

    fn is_addon(&self, channel: u32) -> bool {
        self.slots
            .get(&channel)
            .is_some_and(|s| s.kind == SlotKind::AddOn)
    }

    /// A control of the screen on display; anything else is ignored.
    fn control(&self, hash: &ScreenHash, control: u32) -> Option<Control> {
        let shown = self.shown.as_ref().filter(|s| s.hash == *hash)?;
        shown.res.controls.get(control as usize).cloned()
    }

    /// The actions of the button a key presses: its own hot key, else `AnyKey`.
    fn key(&self, hash: &ScreenHash, key: &str) -> Option<Vec<Action>> {
        let shown = self.shown.as_ref().filter(|s| s.hash == *hash)?;
        let mut any = None;
        for item in &shown.res.screen.items {
            if let RItem::Button {
                control,
                key: Some(k),
                ..
            } = item
            {
                match k {
                    RKey::Key(name) if name.eq_ignore_ascii_case(key) => {
                        any = Some(*control);
                        break;
                    }
                    RKey::Any if any.is_none() => any = Some(*control),
                    _ => {}
                }
            }
        }
        match shown.res.controls.get(any? as usize)? {
            Control::Button { actions } => Some(actions.clone()),
            _ => None,
        }
    }

    /// Keeps assets for `GetAsset`; past the limit the old ones go.
    pub(super) fn remember_assets(&mut self, found: Vec<(AssetHash, Arc<Vec<u8>>)>) {
        if self.assets.len() + found.len() > ASSET_LIMIT {
            self.assets.clear();
        }
        self.assets.extend(found);
    }

    /// The board's pictures for the editor's picker (logged-in members).
    async fn list_pictures(&mut self) {
        let mut pictures = Vec::new();
        if self.user().is_some() {
            let cfg = &self.board.config;
            let dir = cfg.path(&cfg.paths.documents);
            let found = documents::pictures(&dir).await;
            if self.assets.len() + found.len() > ASSET_LIMIT {
                self.assets.clear();
            }
            for (name, data) in found {
                let hash = AssetHash::of(&data);
                self.assets.insert(hash, data);
                pictures.push((name, hash));
            }
        }
        self.out.push((CONTROL, ToTerminal::PictureList { pictures }));
    }

    async fn send_asset(&mut self, hash: AssetHash) {
        let data = match self.assets.get(&hash) {
            Some(d) => d.clone(),
            None => {
                let read = match self.media.get(&hash) {
                    Some(path) => tokio::fs::read(path).await.ok(),
                    None => None,
                };
                match read {
                    Some(d) => Arc::new(d),
                    None => {
                        self.out.push((SCREEN, ToTerminal::AssetMissing { hash }));
                        return;
                    }
                }
            }
        };
        let total = data.len() as u64;
        let mut offset = 0;
        loop {
            let end = (offset + ASSET_CHUNK).min(data.len());
            self.out.push((
                SCREEN,
                ToTerminal::Asset {
                    hash,
                    offset: offset as u64,
                    total,
                    data: data[offset..end].to_vec(),
                },
            ));
            offset = end;
            if offset >= data.len() {
                break;
            }
        }
    }

    // ----- actions -----------------------------------------------------

    /// Runs actions in order until one moves to another screen or waits.
    async fn run(&mut self, actions: Vec<Action>) {
        let start = self.out.len();
        let mut table = self.table().await;
        let mut changed = false;
        let mut queue: VecDeque<Action> = actions.into();
        while let Some(a) = queue.pop_front() {
            if self.ended {
                return;
            }
            match a {
                Action::Goto(name) => return self.goto(&name).await,
                Action::Back => return self.back().await,
                Action::Forward => return self.forward().await,
                Action::Home => return self.home().await,
                Action::SignOut => {
                    // The board list says why the call ended (C20).
                    let why = if self.clock.out {
                        "Your time was up. Thanks for visiting."
                    } else {
                        "Goodbye. Thanks for visiting."
                    };
                    return self.end(why);
                }
                Action::If {
                    when,
                    then,
                    otherwise,
                } => {
                    let mut asks = 0;
                    self.addon_answers(&mut table, std::slice::from_ref(&when), &[], &mut asks)
                        .await;
                    let branch = if crate::facts::condition(&table, &when) {
                        then
                    } else {
                        otherwise
                    };
                    for b in branch.into_iter().rev() {
                        queue.push_front(b);
                    }
                }
                Action::Message(text) => {
                    let mut unknown = Vec::new();
                    let text = fill(&text, &table, &mut unknown);
                    self.message(&text);
                }
                Action::Confirm { text, yes, no } => {
                    let mut unknown = Vec::new();
                    let text = fill(&text, &table, &mut unknown);
                    let id = self.dialog(DialogKind::Confirm(text));
                    self.dialogs.insert(id, Pending::Actions { yes, no });
                    return;
                }
                Action::Select { id, on } => {
                    if let Some(control) = self.control_of(&id) {
                        self.patch(Patch::Select { control, on });
                    }
                }
                Action::SetText { id, text } => {
                    if let Some(item) = self.shown.as_ref().and_then(|s| s.res.ids.get(&id)).copied() {
                        let mut unknown = Vec::new();
                        let text = fill(&text, &table, &mut unknown);
                        self.patch(Patch::SetText {
                            item: item as u32,
                            text,
                        });
                    }
                }
                Action::Repaint => self.patch(Patch::Repaint),
                Action::Submit { to } => {
                    // A form is sent with `Submit`, not `Pressed`; a press of
                    // a submit button without the form sends an empty one.
                    return self.handle(&to, Form::default()).await;
                }
                Action::SetFlag(f) | Action::ClearFlag(f) | Action::ToggleFlag(f)
                    if self.user().is_none() || self.guest =>
                {
                    debug!(flag = %f, "flag action before sign-in or by a guest: ignored");
                }
                Action::ApplyTemplate { .. } if self.user().is_none() || self.guest => {
                    debug!("ApplyTemplate before sign-in or by a guest: ignored");
                }
                Action::SetFlag(f) => changed |= self.flag_action(Some(true), &f, &table).await,
                Action::ClearFlag(f) => changed |= self.flag_action(Some(false), &f, &table).await,
                Action::ToggleFlag(f) => changed |= self.flag_action(None, &f, &table).await,
                Action::ApplyTemplate { id, mode } => changed |= self.apply_template(&id, mode).await,
                Action::Purchase { .. } if self.user().is_none() || self.guest => {
                    self.message("Purchases are for members.");
                    return;
                }
                Action::Purchase { item, price, then } => {
                    let item = fill(&item, &table, &mut Vec::new());
                    return self.purchase(item, price, then).await;
                }
                Action::WhosOnline | Action::ChatWithMember if self.user().is_some() => self.open_who(),
                Action::ChatWithAdmin if self.user().is_some() => return self.ask_admin_to_chat().await,
                Action::Chat(room) if self.user().is_some() => self.open_chat(&room).await,
                Action::Mail if self.user().is_some() => self.open_mail().await,
                Action::WriteMail(to) if self.user().is_some() => {
                    let mut unknown = Vec::new();
                    let to = fill(&to, &table, &mut unknown);
                    self.write_mail(to).await;
                }
                Action::Document { name, title } => self.open_document(&name, &title, &table).await,
                Action::OpenForums { forum, title } if self.user().is_some() => {
                    self.open_forums(&forum, &title).await;
                }
                Action::Transfers if self.user().is_some() => self.open_transfers(),
                Action::Bookmark if self.user().is_some() => {
                    self.bookmark_ask(SCREEN, BookmarkAsk::Here).await;
                }
                Action::Bookmarks if self.user().is_some() => self.show_bookmarks(),
                Action::Search if self.user().is_some() => self.open_search(),
                Action::Profile if self.user().is_some() => self.open_profile().await,
                Action::Upload(library) if self.user().is_some() => self.upload_here(&library).await,
                Action::OpenLibraries { forum, title } if self.user().is_some() => {
                    self.open_libraries(&forum, &title).await;
                }
                Action::Plugin { name, args } if self.user().is_some() => self.open_addon(&name, &args).await,
                // A click on items an add-on generated: `trivia/next`.
                Action::Callback(c) if self.user().is_some() && c.contains('/') => {
                    let (addon, name) = c.split_once('/').unwrap_or_default();
                    self.addon_input(addon, thea_addon::Input::Callback(name.to_string()))
                        .await;
                    // What the screen shows of the add-on may have changed.
                    changed = true;
                }
                // A 1.1 terminal plays no sounds: the steps after it run.
                Action::PlaySound(src) => {
                    let hash = self.shown.as_ref().and_then(|s| s.res.sounds.get(&src)).copied();
                    match hash {
                        Some(hash) if self.visitor.minor >= 2 => {
                            self.out.push((SCREEN, ToTerminal::PlaySound { hash }));
                        }
                        Some(_) => {}
                        None => debug!(%src, "PlaySound: not a sound of the screen shown"),
                    }
                }
                other => {
                    debug!(action = ?other, "not on this board yet");
                    self.message(NOT_YET);
                    return;
                }
            }
            if changed {
                table = self.table().await;
            }
        }
        if changed {
            self.refresh().await;
            // A screen shown again closes the dialog on display, so the
            // messages these actions gave go after it (the guide test's A17).
            let (dialogs, rest): (Vec<_>, Vec<_>) = self
                .out
                .split_off(start)
                .into_iter()
                .partition(|(_, m)| matches!(m, ToTerminal::Dialog { .. }));
            self.out.extend(rest);
            self.out.extend(dialogs);
        }
    }

    /// Sets (`Some(true)`), clears or toggles one of the member's own flags
    /// for a screen. Only flags the admin marked screen-settable can be
    /// changed this way (plan-m3.md Q2), so a screen cannot hand out
    /// `admin`. Returns whether anything changed.
    async fn flag_action(&mut self, to: Option<bool>, flag: &str, table: &Table) -> bool {
        let Some(user) = self.user().map(|u| (u.id, u.username.clone())) else {
            return false;
        };
        let store = &self.board.store;
        let screen = self.screen_name().unwrap_or("").to_string();
        match store.flag_definition(flag).await {
            Ok(Some(d)) if d.screen_settable => {}
            Ok(_) => {
                warn!(%screen, %flag, "a screen tried to change a flag that is not screen-settable: \
                    thea-admin flag define {flag} --screen-settable");
                return false;
            }
            Err(e) => {
                warn!("reading flag {flag}: {e}");
                return false;
            }
        }
        let on = to.unwrap_or_else(|| !thea_expr::Env::flag(table, flag));
        let done = if on {
            store.add_flag(user.0, flag).await
        } else {
            store.remove_flag(user.0, flag).await
        };
        match done {
            Ok(changed) => {
                info!(user = %user.1, %flag, on, %screen, "flag changed by a screen");
                if changed {
                    let did = if on { "got" } else { "lost" };
                    self.log(
                        activity::Kind::Setting,
                        format!("{did} the flag {flag} from the screen {screen}"),
                        None,
                    )
                    .await;
                    if let Some(m) = self.me_member() {
                        self.happened(thea_addon::Event::Flag(m, flag.to_ascii_lowercase(), on));
                    }
                }
                changed
            }
            Err(e) => {
                warn!(%screen, "flag {flag}: {e}");
                false
            }
        }
    }

    /// `ApplyTemplate` from a screen: only templates the admin marked as
    /// screen-applicable.
    async fn apply_template(&mut self, name: &str, mode: TemplateMode) -> bool {
        let Some((id, username)) = self.user().map(|u| (u.id, u.username.clone())) else {
            return false;
        };
        let store = &self.board.store;
        let screen = self.screen_name().unwrap_or("").to_string();
        let t = match store.template(name).await {
            Ok(Some(t)) if t.screen_applicable => t,
            Ok(Some(_)) => {
                warn!(%screen, template = %name, "a screen tried to apply a template that is not screen-applicable: \
                    thea-admin template screens {name:?} on");
                return false;
            }
            Ok(None) => {
                warn!(%screen, template = %name, "no such template");
                return false;
            }
            Err(e) => {
                warn!("reading template {name}: {e}");
                return false;
            }
        };
        let how = match mode {
            TemplateMode::Absolute => Apply::Absolute,
            TemplateMode::Minimum => Apply::Minimum,
        };
        match store.apply_template(id, t.id, how).await {
            Ok(()) => {
                info!(user = %username, template = %t.name, ?how, %screen, "template applied by a screen");
                self.log(
                    activity::Kind::Setting,
                    format!("put on {} by the screen {screen}", t.name),
                    None,
                )
                .await;
                true
            }
            Err(e) => {
                warn!("applying template {}: {e}", t.name);
                false
            }
        }
    }

    /// Resolves the screen on display again and sends it only if it looks
    /// different (an account change, here or by the admin), so typing and
    /// timers survive changes that do not show.
    pub async fn refresh(&mut self) {
        // The admin removed this member while they were on (#62).
        if let Some(id) = self.user().filter(|_| !self.guest).map(|u| u.id)
            && matches!(self.board.store.user(id).await, Ok(None))
        {
            info!(address = %self.visitor.address, "account removed while on: signed out");
            self.stage = Stage::SignIn;
            return self.end("The admin has closed your account. Goodbye.");
        }
        self.send_powers().await;
        self.notice_approval().await;
        self.notice_uploads().await;
        self.deliver_mail().await;
        // Libraries made, changed or removed: open Files windows hear (#73).
        let files: Vec<u32> = self
            .slots
            .iter()
            .filter(|(_, s)| s.kind == SlotKind::Libraries)
            .map(|(c, _)| *c)
            .collect();
        if !files.is_empty()
            && let Some(u) = self.user().cloned()
        {
            let table = self.table().await;
            let who = crate::files::Who {
                user: u.id,
                guest: self.guest,
                table: &table,
            };
            for channel in files {
                let Some(forum) = self.slots.get(&channel).map(|s| s.forum) else {
                    continue;
                };
                let list = crate::files::libraries(&self.board.store, &who, forum).await;
                if let Some(slot) = self.slots.get_mut(&channel)
                    && slot.libraries.as_ref() != Some(&list)
                {
                    slot.libraries = Some(list.clone());
                    self.out
                        .push((channel, ToTerminal::Files(FileNews::Libraries(list))));
                }
            }
        }
        self.reshow_if_changed().await;
    }

    /// Shows the screen again if the facts it was drawn with changed it
    /// (an account change, a balance: the guide test's C2).
    pub(crate) async fn reshow_if_changed(&mut self) {
        let Some((name, old, form)) = self
            .shown
            .as_ref()
            .map(|s| (s.name.clone(), s.hash, s.form.clone()))
        else {
            return;
        };
        let Ok(package) = self.board.screens.load(&name) else {
            return self.reshow().await;
        };
        self.form_values.clone_from(&form);
        let table = self.table().await;
        self.form_values.clear();
        let mut res = resolve(&name, &package, &table, &self.board.screens);
        if self.visitor.minor < 3 {
            older_videos(&mut res.screen.items);
        }
        if self.visitor.minor < 5 {
            older_boxes(&mut res);
        }
        // Text that ticks (the clock, minutes on, time left) moves on by
        // itself and is patched each minute: compare it as first sent, or a
        // refresh just after the minute turns sends the whole screen again.
        if let Some(shown) = &self.shown {
            for (item, _) in &res.ticking {
                if let (Some(RItem::Text { text, .. }), Some(RItem::Text { text: was, .. })) =
                    (res.screen.items.get_mut(*item), shown.res.screen.items.get(*item))
                {
                    text.clone_from(was);
                }
            }
        }
        if msg::screen_hash(&res.screen).ok() != Some(old) {
            debug!(screen = %name, "account changed: screen shown again");
            self.form_values = form;
            self.reshow().await;
        }
    }

    /// The admin approved this member while they were on (the admin tool
    /// writes the database; the board sees accounts change): say so, and
    /// log it (#61).
    /// Board-written mail left for a member who has keys (a moderator's
    /// word on an upload, D-61): sealed and delivered now. Without keys it
    /// waits until they make them.
    async fn deliver_mail(&mut self) {
        if self.guest {
            return;
        }
        let Some((id, username)) = self.user().map(|u| (u.id, u.username.clone())) else {
            return;
        };
        let store = &self.board.store;
        if !matches!(store.current_keys(id).await, Ok(Some(_))) {
            // No keys: the board's letters wait for them. Their subjects
            // are said now, once each, so a member without keys still
            // hears what became of an upload (the guide test's A13).
            let seen = self.seen_waiting;
            let waiting: Vec<_> = store
                .waiting_mail(id)
                .await
                .unwrap_or_default()
                .into_iter()
                .filter(|w| w.id > seen)
                .collect();
            for w in waiting {
                self.seen_waiting = w.id;
                self.notify(
                    NoticeKind::Board,
                    format!(
                        "{}. A letter about it waits until you set up your keys (Window, Keys and safety numbers).",
                        w.subject
                    ),
                );
            }
            return;
        }
        if matches!(store.waiting_mail(id).await, Ok(w) if !w.is_empty()) {
            crate::mail::deliver_waiting(&self.board, id, &username).await;
            self.send_unread().await;
        }
    }

    async fn notice_approval(&mut self) {
        let Some(u) = self.user() else { return };
        if u.approved || self.guest {
            return;
        }
        let id = u.id;
        if !matches!(self.board.store.user(id).await, Ok(Some(now)) if now.approved) {
            return;
        }
        if let Stage::In(u) = &mut self.stage {
            u.approved = true;
            info!(user = %u.username, "approved while on");
        }
        self.notify(
            NoticeKind::Broadcast,
            "The admin approved your account: Files, Mail and Chat are open.",
        );
    }

    fn dialog(&mut self, kind: DialogKind) -> u32 {
        let id = self.next_dialog;
        self.next_dialog = self.next_dialog.wrapping_add(1).max(1);
        self.out.push((SCREEN, ToTerminal::Dialog { id, kind }));
        // Unanswered dialogs are forgotten past a few.
        while self.dialogs.len() > 16 {
            self.dialogs.pop_first();
        }
        id
    }

    fn message(&mut self, text: &str) {
        self.dialog(DialogKind::Message(text.into()));
    }

    fn patch(&mut self, p: Patch) {
        if let Some(s) = &self.shown {
            self.out.push((
                SCREEN,
                ToTerminal::PatchScreen {
                    hash: s.hash,
                    patches: vec![p],
                },
            ));
        }
    }

    fn control_of(&self, id: &str) -> Option<u32> {
        let s = self.shown.as_ref()?;
        match s.res.screen.items.get(*s.res.ids.get(id)?)? {
            RItem::Button { control, .. } | RItem::Field { control, .. } => Some(*control),
            _ => None,
        }
    }

    // ----- slots (protocol.md §6) --------------------------------------

    /// Opens a slot window, or brings the open one forward for a kind
    /// with one window a session. `None` if the session has too many.
    fn open_slot(&mut self, kind: SlotKind, title: &str) -> Option<u32> {
        self.open_slot_at(kind, title, None)
    }

    /// Opens a slot; an add-on's in its box on the screen when `place`
    /// names the add-on (D-119).
    fn open_slot_at(&mut self, kind: SlotKind, title: &str, place: Option<String>) -> Option<u32> {
        if kind.single()
            && let Some((&channel, _)) = self.slots.iter().find(|(_, s)| s.kind == kind)
        {
            self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
            return None;
        }
        if self.slots.len() + 1 >= MAX_SLOTS {
            self.message("Too many windows are open. Please close one first.");
            return None;
        }
        let channel = self.next_channel;
        self.next_channel = self.next_channel.checked_add(1)?;
        self.slots.insert(
            channel,
            Slot {
                kind,
                title: title.to_string(),
                data: None,
                pictures: Vec::new(),
                forum: 0,
                room: 0,
                private: None,
                document: None,
                admin: None,
                log: None,
                searched: None,
                addon: None,
                drawn: None,
                earlier: Default::default(),
                libraries: None,
                logged: false,
                boxed: place.is_some(),
            },
        );
        self.out.push((
            CONTROL,
            ToTerminal::OpenSlot {
                channel,
                kind,
                title: title.to_string(),
                place,
            },
        ));
        self.tell_who();
        Some(channel)
    }

    /// Closes a slot from the server's side.
    pub fn close_slot(&mut self, channel: u32) {
        if let Some(slot) = self.slots.remove(&channel) {
            if slot.kind == SlotKind::Chat {
                self.leave_chat(slot.room);
            }
            if let Some(link) = &slot.private {
                self.leave_private(link);
            }
            if let Some(addon) = &slot.addon {
                self.leave_addon(addon);
            }
            self.out.push((CONTROL, ToTerminal::CloseSlot { channel }));
            self.tell_who();
        }
    }

    /// Sends a slot what it shows (when opened, and again on resume).
    fn fill_slot(&mut self, channel: u32) {
        let Some(slot) = self.slots.get(&channel) else {
            return;
        };
        match (slot.kind, &slot.data) {
            (SlotKind::WhosOnline, _) => {
                let visitors = self.board.who(self.connection());
                self.out.push((channel, ToTerminal::OnlineList { visitors }));
            }
            (SlotKind::Document, Some(cbor)) => {
                let cbor = cbor.to_vec();
                let mut pictures = Vec::new();
                for (name, hash, data) in &slot.pictures {
                    pictures.push((name.clone(), *hash));
                    self.assets.insert(*hash, data.clone());
                }
                self.out
                    .push((channel, ToTerminal::DocumentText { cbor, pictures }));
            }
            _ => {}
        }
    }

    fn open_who(&mut self) {
        if let Some(channel) = self.open_slot(SlotKind::WhosOnline, "Who's online") {
            self.fill_slot(channel);
        }
    }

    /// Opens a document in a reader window, placeholders filled with this
    /// member's facts (content.md §2).
    async fn open_document(&mut self, name: &str, title: &str, table: &Table) {
        // Already open: bring that window forward rather than another.
        if let Some((&channel, _)) = self
            .slots
            .iter()
            .find(|(_, s)| s.document.as_deref() == Some(name))
        {
            return self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
        }
        let cfg = &self.board.config;
        let dir = cfg.path(&cfg.paths.documents);
        let visits = self.user().map_or(0, |u| u.visits.max(0) as u64);
        let mut doc = match documents::load(&dir, name, visits).await {
            Ok(d) => d,
            Err(documents::Missing(why)) => {
                warn!(document = %name, "cannot show a document: {why}");
                return self.message("That document is not on this board.");
            }
        };
        let mut unknown = Vec::new();
        doc.fill(table, &mut unknown);
        if !unknown.is_empty() {
            debug!(document = %name, ?unknown, "unknown placeholders in a document");
        }
        let cbor = doc.to_cbor();
        if cbor.len() > thea_rtext::MAX_BYTES {
            warn!(document = %name, "document too big once filled in");
            return self.message("That document is not on this board.");
        }
        let title = documents::title(&doc, title, name);
        let mut pictures = Vec::new();
        for p in doc.pictures() {
            if let Some(data) = documents::picture(&dir, p).await {
                pictures.push((p.to_string(), AssetHash::of(&data), data));
            }
        }
        if let Some(channel) = self.open_slot(SlotKind::Document, &title) {
            if let Some(slot) = self.slots.get_mut(&channel) {
                slot.data = Some(Arc::new(cbor));
                slot.pictures = pictures;
                slot.document = Some(name.to_string());
            }
            self.fill_slot(channel);
        }
    }

    /// Someone came, went, or opened or closed a window: who's-online windows
    /// get the new list.
    pub fn who_changed(&mut self) {
        let open: Vec<u32> = self
            .slots
            .iter()
            .filter(|(_, s)| s.kind == SlotKind::WhosOnline)
            .map(|(c, _)| *c)
            .collect();
        for channel in open {
            self.fill_slot(channel);
        }
        self.admin_who_changed();
    }

    /// After each message: tells who's-online when a file starts or stops
    /// moving.
    pub fn check_moving(&mut self) {
        let now = self.download.is_some() || self.upload.is_some();
        if now != self.moving {
            self.moving = now;
            self.tell_who();
        }
    }

    /// Tells the who's-online list what kinds of window this member has open.
    fn tell_who(&self) {
        if let Some(o) = &self.online {
            // An open Transfers window is "moving files" only while one
            // is on its way (#73).
            let mut kinds: Vec<SlotKind> = self
                .slots
                .values()
                .map(|s| s.kind)
                .filter(|k| *k != SlotKind::Transfers || self.moving)
                .collect();
            kinds.sort();
            kinds.dedup();
            kinds.insert(0, SlotKind::Screen);
            o.doing(kinds);
        }
    }

    /// The member's connection number, once signed in.
    pub fn connection(&self) -> Option<u32> {
        self.online.as_ref().map(|o| o.connection)
    }

    /// An activity-log entry about this member, on their connection; none before
    /// they sign in. A guest has no account, so their entries say so.
    pub fn activity(&self, kind: activity::Kind, text: impl Into<String>) -> Option<activity::Entry> {
        let user = self.user()?;
        let text = text.into();
        let (id, text) = if self.guest {
            let text = if text.is_empty() {
                "a guest".to_string()
            } else {
                format!("a guest: {text}")
            };
            (None, text)
        } else {
            (Some(user.id), text)
        };
        Some(activity::Entry::new(kind, id, text).connection(self.connection()))
    }

    /// Writes an activity-log entry about this member.
    pub(crate) async fn log(&self, kind: activity::Kind, text: impl Into<String>, related: Option<i64>) {
        if let Some(mut e) = self.activity(kind, text) {
            e.related = related;
            activity::log(&self.board.store, e).await;
        }
    }

    // ----- forms and the sign-in steps ----------------------------------

    async fn submit(&mut self, hash: &ScreenHash, control: u32, fields: &[(u32, FieldValue)]) {
        let Some(Control::Button { actions }) = self.control(hash, control) else {
            return self.hostile(&format!(
                "form sent by control {control}, not a button on the screen on display"
            ));
        };
        let Some(to) = actions.iter().find_map(|a| match a {
            Action::Submit { to } => Some(thea_screen::names::modern_handler(to).to_string()),
            _ => None,
        }) else {
            return self.hostile(&format!("form sent by control {control}, which has no Submit"));
        };
        if FORMLESS.contains(&to.as_str()) {
            // These handlers take nothing from the form, so its required
            // fields do not apply (a guest button on the sign-in screen).
            return self.handle(&to, Form::default()).await;
        }
        let Some(shown) = &self.shown else { return };
        match form::check(&shown.res, fields) {
            Ok(f) => self.handle(&to, f).await,
            Err(Refusal::Hostile(why)) => self.hostile(&why),
            Err(Refusal::Field(why)) => {
                let mut f = Form::default();
                for (c, v) in fields {
                    if let Some(Control::Field { id, secret: false }) = shown.res.controls.get(*c as usize) {
                        match v {
                            FieldValue::Text(t) => f.text.insert(id.clone(), t.clone()).map(drop),
                            FieldValue::On(on) => f.on.insert(id.clone(), *on).map(drop),
                        };
                    }
                }
                // A new member keeps the passwords typed twice when the
                // problem is elsewhere (#58).
                self.keep_secrets = to == "new_member";
                self.again(&why, &f).await;
            }
        }
    }

    /// The same screen again with `form.error` and the fields kept (#15).
    async fn again(&mut self, error: &str, form: &Form) {
        self.form_values.insert("form.error".into(), error.into());
        self.keep = form.kept();
        self.reshow().await;
    }

    /// A built-in form handler.
    async fn handle(&mut self, to: &str, form: Form) {
        match to {
            "sign_in" => self.sign_in(form).await,
            "new_member" => self.join(form).await,
            "guest" => self.guest().await,
            "change_password" => self.change_password(form).await,
            "profile" => self.profile(form).await,
            "forget_computers" => self.forget_computers(false).await,
            "forget_this_computer" => self.forget_computers(true).await,
            "totp" => self.totp(form).await,
            "totp_setup" => self.totp_setup(form).await,
            addon
                if self
                    .board
                    .addons
                    .with_hook(addon, thea_addon::Hook::FormHandler)
                    .is_some() =>
            {
                self.addon_form(addon, form).await;
            }
            _ => {
                debug!(handler = to, "not in M2");
                self.message(NOT_YET);
            }
        }
    }

    async fn sign_in(&mut self, form: Form) {
        if !self.at_the_door() {
            return self.message("You are already signed in.");
        }
        let username = form.get("handle").trim().to_string();
        let key = username::key(&username);
        if let Some(msg) = self.too_many(&key).await {
            return self.again(&msg, &form).await;
        }
        match self
            .board
            .store
            .sign_in(&username, form.get("password"), &self.visitor.address)
            .await
        {
            Ok(user) => {
                self.tried_well(&key).await;
                // Signed in only once a two-step code, if they use one,
                // is accepted too (S23).
                let what = if user.two_step {
                    "password accepted; waiting for the two-step code"
                } else {
                    "sign in"
                };
                info!(user = %user.username, address = %self.visitor.address, "{what}");
                self.proceed(user, form.is_on("remember"), false).await;
            }
            Err(SignInErrorOr::SignIn(why)) => {
                self.tried_wrong(&key).await;
                info!(address = %self.visitor.address, ?why, "sign-in failed");
                let what = if why == SignInError::Locked {
                    "a closed account"
                } else {
                    "wrong username or password"
                };
                let text = format!("as \"{username}\" from {}: {what}", self.visitor.address);
                activity::log(
                    &self.board.store,
                    activity::Entry::new(activity::Kind::BadSignIn, None, text),
                )
                .await;
                let msg = if why == SignInError::Locked {
                    "This account is closed."
                } else {
                    WRONG
                };
                self.again(msg, &form).await;
            }
            Err(SignInErrorOr::Store(e)) => {
                warn!("sign-in: {e}");
                self.again(
                    "The board could not check that just now. Please try again.",
                    &form,
                )
                .await;
            }
        }
    }

    /// Joining (accounts.md §1), as the board's join mode allows (D-17).
    async fn join(&mut self, form: Form) {
        if !self.at_the_door() {
            return self.message("You are already signed in.");
        }
        let store = self.board.store.clone();
        let mode = join::joining_now(&store).await;
        if mode == JoinMode::Closed {
            return self
                .again(
                    "This board is not taking new members. Please ask the admin.",
                    &form,
                )
                .await;
        }
        let username = form.get("handle").trim().to_string();
        let reserved = join::reserved(&store).await;
        // Passwords that pass their own checks are kept when the join is
        // refused for something else, such as a taken handle (#58).
        self.keep_secrets = form.get("password") == form.get("password2")
            && thea_store::check_password(form.get("password")).is_ok();
        let refusal = if let Err(why) = username::check(&username) {
            Some(format!("{}{}.", why[..1].to_uppercase(), &why[1..]))
        } else if username::is_reserved_in(&username, &reserved)
            || username::speaks_for_board(&username, &self.board.config.board.name)
        {
            Some("That username is kept for the board. Please choose another.".into())
        } else if store.username_held(&username).await.unwrap_or(true) {
            // A removed member's, for a while (#62): said as taken, which
            // tells a stranger nothing about them.
            Some(TAKEN.into())
        } else if form.get("password") != form.get("password2") {
            Some("The two passwords are not the same.".into())
        } else if let Err(e) = thea_store::check_password(form.get("password")) {
            Some(sentence(&e.to_string()))
        } else if mode == JoinMode::Invite && form.get("invite").trim().is_empty() {
            Some("This board needs an invitation code to join.".into())
        } else {
            None
        };
        if let Some(r) = refusal {
            return self.again(&r, &form).await;
        }
        // The code is used up before the account is made, so two people
        // cannot share a single-use code; a failure after this wastes one use.
        if mode == JoinMode::Invite {
            match store.use_invite(form.get("invite")).await {
                Ok(true) => {}
                Ok(false) => {
                    info!(address = %self.visitor.address, "join refused: bad invitation code");
                    return self
                        .again("That invitation code is not right, or has been used up.", &form)
                        .await;
                }
                Err(e) => {
                    warn!("invitation: {e}");
                    return self
                        .again("The board could not do that just now. Please try again.", &form)
                        .await;
                }
            }
        }
        match store.create_user(&username, form.get("password"), false).await {
            Ok(user) => {
                self.keep_secrets = false;
                info!(user = %user.username, address = %self.visitor.address, %mode, "new member");
                let text = format!("{} joined from {} ({mode})", user.username, self.visitor.address);
                activity::log(
                    &store,
                    activity::Entry::new(activity::Kind::NewMember, Some(user.id), text),
                )
                .await;
                self.happened(thea_addon::Event::Joined(thea_addon::Member {
                    id: user.id,
                    username: user.username.clone(),
                    admin: false,
                }));
                if let Err(e) = store.set_real_name(user.id, Some(form.get("real_name"))).await {
                    debug!("real name not kept: {e}");
                }
                let user = self.starting_template(user, mode).await;
                if let Err(e) = store.note_sign_in(user.id, &self.visitor.address).await {
                    warn!("recording a new member's sign-in: {e}");
                }
                self.new_member = true;
                self.proceed(user, false, false).await;
            }
            Err(thea_store::StoreError::Refused(why)) => {
                let why = if why.contains("taken") {
                    TAKEN.to_string()
                } else {
                    sentence(&why)
                };
                self.again(&why, &form).await;
            }
            Err(e) => {
                warn!("new member: {e}");
                self.again("The board could not do that just now. Please try again.", &form)
                    .await;
            }
        }
    }

    /// Gives a new account its template: the board's new-user template, or
    /// in approval mode the restricted one until the admin approves it.
    async fn starting_template(&self, user: User, mode: JoinMode) -> User {
        let store = &self.board.store;
        let name = if mode == JoinMode::Approval {
            if let Err(e) = store.set_awaiting_approval(user.id, true).await {
                warn!("marking a new member as waiting for approval: {e}");
            }
            crate::starter::RESTRICTED.to_string()
        } else {
            facts::json_string(store.setting(NEW_MEMBER_TEMPLATE).await.ok().flatten().as_deref())
                .unwrap_or_else(|| DEFAULT_NEW_MEMBER_TEMPLATE.into())
        };
        match store.template(&name).await {
            Ok(Some(t)) => {
                if let Err(e) = store.apply_template(user.id, t.id, Apply::Absolute).await {
                    warn!("new member template: {e}");
                }
                if let Err(e) = store.give_start_balance(user.id).await {
                    warn!("starting balance: {e}");
                }
            }
            Ok(None) => warn!(template = %name, "a new member's template does not exist on this board"),
            Err(e) => warn!("new member template: {e}"),
        }
        store.user(user.id).await.ok().flatten().unwrap_or(user)
    }

    /// A guest call (accounts.md §1): no password and no account, the
    /// guest template, and nothing kept afterwards.
    async fn guest(&mut self) {
        if !self.at_the_door() {
            return self.message("You are already signed in.");
        }
        let store = &self.board.store;
        if !join::guests_now(store).await {
            return self.message("This board does not take guests.");
        }
        let template = store.template(crate::starter::GUEST).await.ok().flatten();
        if template.is_none() {
            warn!("guests are on but there is no guest template");
        }
        let user = User {
            id: GUEST_ID,
            username: "Guest".into(),
            approved: true,
            template: template.as_ref().map(|t| t.name.clone()),
            flags: template.map(|t| t.flags).unwrap_or_default(),
            ..User::default()
        };
        info!(address = %self.visitor.address, "guest call");
        self.guest = true;
        self.signed_in(user, false, false).await;
    }

    async fn change_password(&mut self, form: Form) {
        let (user, remember) = match &self.stage {
            Stage::ChangePassword {
                user,
                remember,
                trusted,
            } => (user.clone(), Some((*remember, *trusted))),
            Stage::In(user) if !self.guest => (user.clone(), None),
            _ => return self.restart("sign_in").await,
        };
        // Changing one's own password asks for the one in use, so a call
        // left open is not enough to take the account.
        let own = matches!(self.stage, Stage::In(_));
        let current_ok = !own
            || self
                .board
                .store
                .is_password(user.id, form.get("current"))
                .await
                .unwrap_or(false);
        let refusal = if !current_ok {
            Some("That is not your password now.".to_string())
        } else if form.get("password") != form.get("password2") {
            Some("The two passwords are not the same.".to_string())
        } else if let Err(e) = thea_store::check_password(form.get("password")) {
            Some(sentence(&e.to_string()))
        } else if self
            .board
            .store
            .is_password(user.id, form.get("password"))
            .await
            .unwrap_or(false)
        {
            // Above all the admin's temporary password, which must go.
            Some("That is the password you have now. Please choose a new one.".to_string())
        } else {
            None
        };
        if let Some(r) = refusal {
            return self.again(&r, &form).await;
        }
        if let Err(e) = self
            .board
            .store
            .set_password(user.id, form.get("password"), false)
            .await
        {
            warn!("changing a password: {e}");
            return self
                .again("The board could not do that just now. Please try again.", &form)
                .await;
        }
        info!(user = %user.username, "password changed");
        self.log(activity::Kind::Setting, "changed their password", None)
            .await;
        match remember {
            Some((remember, trusted)) => {
                let mut user = user;
                user.must_change_password = false;
                self.proceed(user, remember, trusted).await;
            }
            None => {
                // Other computers that remembered the old password's
                // owner must sign in again; this one carries on.
                let others = self
                    .board
                    .store
                    .revoke_tokens_except(user.id, self.token.as_deref())
                    .await
                    .unwrap_or(0);
                // The screen first: a message sent before it goes with the old one.
                self.home().await;
                self.message(&if others == 0 {
                    "Your password has been changed.".to_string()
                } else {
                    format!(
                        "Your password has been changed. {} that remembered you will ask for it next time.",
                        if others == 1 {
                            "One other computer".to_string()
                        } else {
                            format!("{others} other computers")
                        }
                    )
                });
            }
        }
    }

    /// An account past its end date gets what the board says
    /// ([`expiry::EXPIRED`]): a template, after which it no longer
    /// expires, or a refusal (`None`).
    async fn expire(&mut self, user: User) -> Option<User> {
        if self.guest {
            return Some(user);
        }
        let board = self.board.clone();
        let store = &board.store;
        match expiry::expire(store, &user, thea_store::now(), true).await {
            Expiry::Carries => Some(user),
            Expiry::Refused => {
                self.end("Your account has expired. The admin is told you came by, and can renew it.");
                None
            }
            Expiry::Moved(t) => {
                self.notify(
                    NoticeKind::Board,
                    format!("Your account reached its end date: it is now on {t}."),
                );
                Some(store.user(user.id).await.ok().flatten().unwrap_or(user))
            }
        }
    }

    /// What a remembered computer is called in the member's list:
    /// "thea-term 0.6.0 on Linux".
    fn computer_label(&self) -> String {
        let os = match self.visitor.os.trim() {
            "linux" => "Linux",
            "windows" => "Windows",
            "macos" => "macOS",
            "freebsd" => "FreeBSD",
            other => other,
        };
        if os.is_empty() {
            self.visitor.terminal.clone()
        } else {
            format!("{} on {os}", self.visitor.terminal)
        }
    }

    /// "Where I am" and "about me" (#77): what Search finds members by.
    async fn profile(&mut self, form: Form) {
        let Some((id, _)) = self.member() else {
            return self.message("Only members have a profile.");
        };
        let (location, about) = (form.get("location").trim(), form.get("about").trim());
        let refusal = if location.chars().count() > PROFILE_LOCATION {
            Some(format!("Where you are: at most {PROFILE_LOCATION} characters."))
        } else if about.chars().count() > PROFILE_ABOUT {
            Some(format!("About you: at most {PROFILE_ABOUT} characters."))
        } else if [location, about].iter().any(|s| s.chars().any(char::is_control)) {
            Some("One line each, please.".to_string())
        } else {
            None
        };
        if let Some(r) = refusal {
            return self.again(&r, &form).await;
        }
        if let Err(e) = self.board.store.set_profile(id, location, about).await {
            warn!("saving a profile: {e}");
            return self
                .again("The board could not do that just now. Please try again.", &form)
                .await;
        }
        self.form_values.remove("form.error");
        self.reshow().await;
        self.message("Saved. Members can find you by these in Search.");
    }

    /// Forgets the computers that remember the member: the others, or
    /// this one too (which is then told to drop its token).
    async fn forget_computers(&mut self, this_one: bool) {
        let Some((id, _)) = self.member() else {
            return;
        };
        let keep = if this_one { None } else { self.token.clone() };
        let n = match self.board.store.revoke_tokens_except(id, keep.as_deref()).await {
            Ok(n) => n,
            Err(e) => {
                warn!("forgetting computers: {e}");
                return self.message("The board could not do that just now. Please try again.");
            }
        };
        info!(forgotten = n, this_one, "remembered computers forgotten");
        let which = if this_one {
            "every computer"
        } else {
            "the other computers"
        };
        self.log(
            activity::Kind::Setting,
            format!("had {which} forget them ({n} forgotten)"),
            None,
        )
        .await;
        if this_one {
            self.token = None;
            self.out.push((CONTROL, ToTerminal::ForgetSignIn));
        }
        self.reshow().await;
        self.message(&match (this_one, n) {
            (true, _) => {
                "Forgotten: next time, every computer asks for your password, this one too.".to_string()
            }
            (false, 0) => "No other computer remembers you.".to_string(),
            (false, 1) => "Forgotten: the other computer will ask for your password next time.".to_string(),
            (false, n) => format!("Forgotten: the {n} other computers will ask for your password next time."),
        });
    }

    /// Not signed in yet, though perhaps part of the way: the sign-in and
    /// join handlers start again from here.
    fn at_the_door(&self) -> bool {
        self.user().is_none()
    }

    /// The steps after the password, each where it applies: the two-step
    /// code, a new password, and two-step set-up if the board requires it.
    /// `trusted` is true once two-step sign-in has been passed.
    async fn proceed(&mut self, user: User, remember: bool, trusted: bool) {
        let required = twostep::required(&self.board.store).await.applies(&user);
        if user.two_step && !trusted {
            self.stage = Stage::Code { user, remember };
            self.goto("totp").await;
        } else if user.must_change_password {
            self.stage = Stage::ChangePassword {
                user,
                remember,
                trusted,
            };
            self.goto("change_password").await;
        } else if required && !user.two_step {
            info!(user = %user.username, "two-step sign-in is required: set-up first");
            self.setting_up = None;
            self.stage = Stage::Setup { user, remember };
            self.goto("totp_setup").await;
        } else {
            self.signed_in(user, remember, trusted).await;
        }
    }

    /// Tells an admin, once, that a newer version is installed and the
    /// board should be closed and opened again (M9 step 9.2).
    pub(crate) fn tell_update(&mut self, admin: bool) {
        if self.told_update || !admin {
            return;
        }
        if let Some(version) = self.board.update_waiting() {
            self.told_update = true;
            self.notify(NoticeKind::Board, crate::update::message(&version));
        }
    }

    /// "Too many tries" if this username may not be tried from this
    /// address now, or the address has tried too many (D-16, #128).
    async fn too_many(&self, key: &str) -> Option<String> {
        let now = thea_store::now();
        let wait = match self
            .board
            .store
            .sign_in_wait(&self.visitor.address, key, now, Limits::default())
            .await
        {
            Ok(w) => w?,
            Err(e) => {
                warn!("sign-in limits: {e}");
                return None;
            }
        };
        info!(address = %self.visitor.address, "sign-in refused: too many failures");
        let minutes = wait.div_ceil(60);
        Some(format!(
            "Too many tries. Please wait {minutes} minute{}.",
            if minutes == 1 { "" } else { "s" }
        ))
    }

    /// A wrong password or code for `key` from this address. When it is
    /// the try that locks the username from here, the activity log says
    /// so (the end-of-M11 test's S6).
    async fn tried_wrong(&self, key: &str) {
        let now = thea_store::now();
        let (store, address, limits) = (&self.board.store, &self.visitor.address, Limits::default());
        let before = store.sign_in_wait(address, key, now, limits).await.ok().flatten();
        if let Err(e) = store.sign_in_failed(address, key, now, limits).await {
            warn!("sign-in limits: {e}");
            return;
        }
        let after = store.sign_in_wait(address, key, now, limits).await.ok().flatten();
        if before.is_none() && after.is_some() {
            let text = format!(
                "\"{key}\" can't sign in from {address} for {} minutes: too many wrong tries",
                limits.window / 60
            );
            activity::log(store, activity::Entry::new(activity::Kind::BadSignIn, None, text)).await;
        }
    }

    /// A right password or code clears this username's tries from here.
    async fn tried_well(&self, key: &str) {
        if let Err(e) = self
            .board
            .store
            .sign_in_succeeded(&self.visitor.address, key)
            .await
        {
            warn!("sign-in limits: {e}");
        }
    }

    /// The `totp` handler: the code after the password.
    async fn totp(&mut self, form: Form) {
        let Stage::Code { user, remember } = &self.stage else {
            return self.restart("sign_in").await;
        };
        let (user, remember) = (user.clone(), *remember);
        let key = username::key(&user.username);
        let now = thea_store::now();
        if let Some(msg) = self.too_many(&key).await {
            return self.again(&msg, &form).await;
        }
        match self.check_code(&user, form.get("code"), now).await {
            Ok(CodeCheck::Right) => {
                self.tried_well(&key).await;
                info!(user = %user.username, "two-step code accepted");
                self.proceed(user, remember, true).await;
            }
            Ok(outcome) => {
                self.tried_wrong(&key).await;
                info!(user = %user.username, address = %self.visitor.address, "two-step code refused");
                let text = format!(
                    "as \"{}\" from {}: wrong two-step code",
                    user.username, self.visitor.address
                );
                activity::log(
                    &self.board.store,
                    activity::Entry::new(activity::Kind::BadSignIn, Some(user.id), text),
                )
                .await;
                let msg = if matches!(outcome, CodeCheck::Used) {
                    "That code has been used. Please wait for the next one."
                } else {
                    "That code is not right. Please try the one the app shows now."
                };
                self.again(msg, &Form::default()).await;
            }
            Err(e) => {
                warn!(user = %user.username, "two-step code: {e}");
                // A lost secret key never mends by trying again (S23).
                self.again(
                    "The board could not check that code. Please try again; if it keeps happening, \
                     ask the admin (the board may have lost its two-step key).",
                    &Form::default(),
                )
                .await;
            }
        }
    }

    /// Checks a code against the account's secret, and uses it up.
    async fn check_code(&self, user: &User, typed: &str, now: i64) -> Result<CodeCheck, String> {
        let store = &self.board.store;
        let sealed = store
            .totp_secret(user.id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("two-step sign-in is not on for this account")?;
        let secret = self.board.secret_key.open(user.id, &sealed)?;
        let Some(step) = twostep::matching_step(&secret, typed, now) else {
            return Ok(CodeCheck::Wrong);
        };
        Ok(
            if store
                .use_totp_step(user.id, step)
                .await
                .map_err(|e| e.to_string())?
            {
                CodeCheck::Right
            } else {
                CodeCheck::Used
            },
        )
    }

    /// The `totp_setup` handler: one code from the app turns two-step
    /// sign-in on, during sign-in when the board requires it, or later.
    async fn totp_setup(&mut self, form: Form) {
        let (user, remember) = match &self.stage {
            Stage::Setup { user, remember } => (user.clone(), Some(*remember)),
            Stage::In(user) if !self.guest => (user.clone(), None),
            _ => return self.restart("sign_in").await,
        };
        let Some(secret) = self.setting_up.as_ref().map(|s| s.secret) else {
            return self.reshow().await;
        };
        let key = username::key(&user.username);
        let now = thea_store::now();
        if let Some(msg) = self.too_many(&key).await {
            return self.again(&msg, &Form::default()).await;
        }
        let Some(step) = twostep::matching_step(&secret, form.get("code"), now) else {
            self.tried_wrong(&key).await;
            return self
                .again(
                    "That code is not right. Please check the app's clock and try the code it shows now.",
                    &Form::default(),
                )
                .await;
        };
        let stored = match self.board.secret_key.seal(user.id, &secret) {
            Ok(sealed) => self
                .board
                .store
                .set_totp_secret(user.id, Some((&sealed, step)))
                .await
                .map_err(|e| e.to_string()),
            Err(e) => Err(e),
        };
        if let Err(e) = stored {
            warn!(user = %user.username, "turning two-step sign-in on: {e}");
            return self
                .again(
                    "The board could not do that just now. Please try again.",
                    &Form::default(),
                )
                .await;
        }
        self.tried_well(&key).await;
        self.setting_up = None;
        info!(user = %user.username, "two-step sign-in turned on");
        let mut user = user;
        user.two_step = true;
        match remember {
            Some(remember) => self.proceed(user, remember, true).await,
            None => {
                self.stage = Stage::In(user);
                // The screen first: a message sent before it goes with the old one.
                self.home().await;
                self.message("Two-step sign-in is on. You will be asked for a code when you sign in.");
            }
        }
    }

    /// `totp.secret` and the QR code, while two-step sign-in is being set up.
    fn setup_facts(&mut self, table: &mut Table) {
        let user = match &self.stage {
            Stage::Setup { user, .. } => user.username.clone(),
            Stage::In(user) if !self.guest => user.username.clone(),
            _ => return,
        };
        if self.setting_up.is_none() {
            let board = &self.board.config.board.name;
            let made = twostep::new_secret().and_then(|secret| {
                let qr = twostep::qr_png(&twostep::otpauth_uri(board, &user, &secret))?;
                Ok(SettingUp {
                    secret,
                    qr: Arc::new(qr),
                })
            });
            match made {
                Ok(s) => self.setting_up = Some(s),
                Err(e) => return warn!("two-step set-up: {e}"),
            }
        }
        if let Some(s) = &self.setting_up {
            table.set("totp.secret", twostep::for_typing(&s.secret));
            table.generated.insert(facts::QR.into(), s.qr.clone());
        }
    }

    /// Sign-in is complete: `SignedIn`, then the welcome screen. A
    /// remember-me token is a trusted device if two-step sign-in was passed.
    async fn signed_in(&mut self, user: User, remember: bool, trusted: bool) {
        let Some(user) = self.expire(user).await else {
            return;
        };
        self.previous_visit = user.last_visit_at;
        self.tell_update(user.admin && !self.guest);
        if !self.guest
            && let Err(e) = self.board.store.record_visit(user.id).await
        {
            warn!("recording a visit: {e}");
        }
        let token = if remember && !self.guest {
            match self
                .board
                .store
                .issue_token(user.id, &self.computer_label(), trusted)
                .await
            {
                Ok(t) => {
                    self.token = Some(t.clone());
                    Some(t)
                }
                Err(e) => {
                    warn!("issuing a token: {e}");
                    None
                }
            }
        } else {
            None
        };
        let Some(resume) = self.new_resume_token() else {
            return;
        };
        self.out.push((
            CONTROL,
            ToTerminal::SignedIn {
                user: user.username.clone(),
                token,
                resume,
            },
        ));
        self.online = Some(
            self.board
                .online(&user.username, user.id, self.guest, &self.visitor.address),
        );
        // Screens sent on earlier visits are in the terminal's cache: show
        // them from there (#22), to terminals that can ask again for one
        // they lost.
        if !self.guest && self.visitor.minor >= 2 {
            self.sent.extend(self.board.screens_sent(user.id));
        }
        self.stage = Stage::In(user);
        self.send_powers().await;
        self.send_bookmarks().await;
        let from = format!("from {}", self.visitor.address);
        self.log(activity::Kind::SignIn, from, None).await;
        if let Some(m) = self.me_member() {
            self.happened(thea_addon::Event::SignIn(m));
        }
        self.deliver_mail().await;
        self.send_unread().await;
        self.start_clock().await;
        self.restart("welcome").await;
    }

    // ----- moving between screens -------------------------------------

    fn allowed(&self, name: &str) -> bool {
        self.user().is_some() || OPEN.contains(&name)
    }

    /// Starts the history afresh (after sign-in, and at the start).
    async fn restart(&mut self, name: &str) {
        let name = thea_screen::names::modern_screen(name);
        self.history = vec![name.to_string()];
        self.pos = 0;
        self.show(name).await;
    }

    async fn goto(&mut self, name: &str) {
        let name = thea_screen::names::modern_screen(name);
        if !self.allowed(name) {
            return self.hostile(&format!("Goto({name:?}) before signing in"));
        }
        self.history.truncate(self.pos + 1);
        self.history.push(name.to_string());
        if self.history.len() > 200 {
            self.history.remove(0);
        }
        self.pos = self.history.len() - 1;
        self.show(name).await;
    }

    async fn back(&mut self) {
        if self.pos > 0 {
            self.pos -= 1;
            let name = self.history[self.pos].clone();
            self.show(&name).await;
        }
    }

    async fn forward(&mut self) {
        if self.pos + 1 < self.history.len() {
            self.pos += 1;
            let name = self.history[self.pos].clone();
            self.show(&name).await;
        }
    }

    async fn home(&mut self) {
        if self.user().is_some() {
            let home = self.board.config.server.home.clone();
            self.goto(&home).await;
        } else {
            self.restart("sign_in").await;
        }
    }

    /// Resolves the screen on display again (files changed, or a form came back).
    /// `GetScreen`: the terminal lost a cached screen; the one on show is
    /// sent whole. Any other hash is not on show any more, and is ignored.
    fn send_screen_again(&mut self, hash: ScreenHash) {
        if let Some(id) = self.user().filter(|_| !self.guest).map(|u| u.id) {
            self.board.screen_sent(id, hash, false);
        }
        let Some(s) = self.shown.as_ref().filter(|s| s.hash == hash) else {
            return;
        };
        let screen = Box::new(s.res.screen.clone());
        let ticking = !s.res.ticking.is_empty();
        self.out.push((SCREEN, ToTerminal::ShowScreen { hash, screen }));
        // Its clock and minutes on, filled in again at once.
        if ticking {
            self.tick = Some(Instant::now());
        }
    }

    pub async fn reshow(&mut self) {
        if let Some(name) = self.history.get(self.pos).cloned() {
            self.show(&name).await;
        }
    }

    /// The facts this member's screens are resolved with. The account is
    /// read again each time, so a change the admin makes reaches them.
    async fn table(&self) -> Table {
        let b = &self.board;
        let store = &b.store;
        let now = thea_store::now();
        let user = match &self.stage {
            Stage::In(u) | Stage::ChangePassword { user: u, .. } => {
                Some(store.user(u.id).await.ok().flatten().unwrap_or_else(|| u.clone()))
            }
            // Not past two-step sign-in yet: screens know nothing of the account.
            Stage::SignIn | Stage::Code { .. } | Stage::Setup { .. } => None,
        };
        let board_tz = facts::json_string(store.setting(facts::TIME_ZONE).await.ok().flatten().as_deref());
        let tz = facts::time_zone(
            user.as_ref().and_then(|u| u.time_zone.as_deref()),
            board_tz.as_deref(),
        );
        let adult_age = store
            .setting(facts::ADULT_AGE)
            .await
            .ok()
            .flatten()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(facts::DEFAULT_ADULT_AGE);
        let join_mode = join::joining_now(store).await.word();
        let guests = join::guests_now(store).await;
        let hide_locked = join::hide_locked(store).await;
        let visits_today = store.visits_since(facts::midnight(now, &tz)).await.unwrap_or(0);
        let (allowances, fields) = match &user {
            Some(_) if self.guest => {
                let mut all = store.allowances(GUEST_ID).await.unwrap_or_default();
                if let Ok(Some(t)) = store.template(crate::starter::GUEST).await {
                    for a in &mut all {
                        if let Some(g) = t
                            .allowances
                            .iter()
                            .find(|g| g.resource == a.resource && g.period == a.period)
                        {
                            a.amount = g.amount;
                        }
                    }
                }
                (all, Vec::new())
            }
            Some(u) => (
                store.allowances(u.id).await.unwrap_or_default(),
                store.user_fields(u.id).await.unwrap_or_default(),
            ),
            None => Default::default(),
        };
        let mut used = [facts::Usage::default(); 5];
        let mut carried = [0i64; 5];
        let mut uploaded = (0, 0);
        if let Some(u) = &user {
            let starts = facts::period_starts(now, &tz, self.visit_started);
            if !self.guest {
                uploaded = store.approved_uploads(u.id).await.unwrap_or((0, 0));
                carried = carry_over(store, &b.config.files, u.id, &allowances, &starts, &tz).await;
            }
            for (d, since) in used.iter_mut().zip(starts) {
                *d = facts::usage_since(store, u.id, since).await;
                // Guests share one account: their time is this call's.
                if self.guest || since == self.visit_started {
                    d.minutes = self.clock.visit_minutes;
                }
            }
        }
        let day_tz = tz.clone();
        let mut t = facts::build(&facts::Inputs {
            now,
            tz,
            board_name: &b.config.board.name,
            board_admin: &b.config.board.admin,
            join_mode,
            guests,
            hide_locked,
            guest: self.guest,
            adult_age,
            min_terminal: &b.config.server.min_terminal,
            online: b.online_count(),
            users: store.user_count().await.unwrap_or(0),
            visits_today,
            visitor: &self.visitor,
            new_member: self.new_member,
            minutes_on: self.started.elapsed().as_secs() / 60,
            out_of_time: self.clock.out,
            balance: match &user {
                Some(u) if !self.guest => store.balance(u.id).await.unwrap_or(0),
                _ => 0,
            },
            connection: self.connection(),
            user: user.as_ref(),
            previous_visit: self.previous_visit,
            form: &self.form_values,
            allowances: &allowances,
            used,
            carried,
            uploaded,
            fields: &fields,
            powers: &store.admin_powers().await.unwrap_or_default(),
        });
        t.schema = Arc::new(b.addons.declared());
        // Message counts: the member's unread ones depend on which
        // forums their facts let them read.
        t.set("bbs.messages", store.message_count().await.unwrap_or(0));
        // Only what this member may see: hidden libraries stay hidden.
        let (id, guest) = user.as_ref().map_or((0, true), |u| (u.id, self.guest));
        let files = crate::files::file_count(store, &t, id, guest).await;
        t.set("bbs.files", files);
        if let Some(u) = &user {
            let who = forums::Who {
                connection: self.connection(),
                user: u.id,
                username: &u.username,
                guest: self.guest,
                table: &t,
                edit_minutes: b.config.forums.edit_minutes,
            };
            let n = forums::unread(store, &who).await;
            t.set("user.new.messages", n);
            t.set(
                "user.new.files",
                crate::files::new_files(store, &t, u.id, self.guest).await,
            );
            if !self.guest {
                let (location, about) = store.profile(u.id).await.unwrap_or_default();
                t.set("user.location", location);
                t.set("user.about", about);
                let computers = store
                    .remembered_marked(u.id, self.token.as_deref())
                    .await
                    .unwrap_or_default();
                t.set("user.remembered", i64::try_from(computers.len()).unwrap_or(0));
                // Alike labels are told apart by which is this one (C11).
                let lines: Vec<String> = computers
                    .iter()
                    .take(6)
                    .map(|(label, at, this)| {
                        let day = facts::day_words(*at, &day_tz);
                        if *this {
                            format!("{label}, last here {day} (this computer)")
                        } else {
                            format!("{label}, last here {day}")
                        }
                    })
                    .collect();
                t.set("user.remembered.list", lines.join("\n"));
                t.set("session.remembered", self.token.is_some());
                let mail = store.unread_mail(u.id).await.unwrap_or(0);
                t.set("user.new.mail", i64::from(mail));
                t.set("session.new_mail", mail > 0);
            }
        }
        if let Some(o) = &self.online {
            o.chat_admin(!self.guest && facts::condition(&t, "user.may.admin.chat"));
        }
        t.set("bbs.admin_available", self.admin_available().await);
        t
    }

    /// The member as the forums see them, with fresh facts.
    async fn forum_answer(&mut self, channel: u32, ask: ForumAsk) {
        let Some(u) = self.user().cloned() else {
            return self.hostile("a forum request before signing in");
        };
        let table = self.table().await;
        let who = forums::Who {
            connection: self.connection(),
            user: u.id,
            username: &u.username,
            guest: self.guest,
            table: &table,
            edit_minutes: self.board.config.forums.edit_minutes,
        };
        let mut out = forums::Outcome::default();
        let news = forums::answer(&self.board.store, &who, ask, &mut out).await;
        if let Some((user, text)) = out.note {
            let l = crate::board::Live::Notice(Notice::new(NoticeKind::Forum, text));
            self.board.post_user(Some(user), &l);
        }
        if let (Some((forum, topic)), Some(m)) = (out.posted, self.me_member()) {
            let c = self.board.store.forum(forum).await.ok().flatten();
            let title = c.map(|c| c.title).unwrap_or_default();
            self.happened(thea_addon::Event::Post(m, title, topic));
        }
        self.send_forum(channel, news).await;
        // Messages read (or written) here change the Forums screen's "N new
        // messages": it shows the count of now (T16).
        self.reshow_if_changed().await;
    }

    /// Sends forum news, with the board pictures a topic's messages show.
    async fn send_forum(&mut self, channel: u32, news: Vec<ForumNews>) {
        for mut n in news {
            if let ForumNews::Topic {
                messages, pictures, ..
            } = &mut n
            {
                let names: Vec<String> = messages
                    .iter()
                    .filter_map(|m| thea_rtext::Doc::from_cbor(&m.body).ok())
                    .flat_map(|doc| doc.pictures().into_iter().map(str::to_string).collect::<Vec<_>>())
                    .collect();
                *pictures = self.board_pictures(names).await;
            }
            self.out.push((channel, ToTerminal::Forum(n)));
        }
    }

    /// Opens a Files window on a forum's libraries.
    async fn open_libraries(&mut self, name: &str, title: &str) {
        let forum = match self.board.store.forum_by_name(name).await {
            Ok(Some(c)) => c,
            Ok(None) => {
                warn!(forum = %name, "OpenLibraries names a forum that does not exist: \
                    thea-admin conference create {name} \"Title\"");
                return self.message("Those libraries are not on this board.");
            }
            Err(e) => {
                warn!("forum {name}: {e}");
                return self.message("Those libraries are not on this board.");
            }
        };
        let title = if title.trim().is_empty() {
            format!("{} files", forum.title)
        } else {
            title.to_string()
        };
        if let Some(channel) = self.open_slot(SlotKind::Libraries, &title) {
            if let Some(slot) = self.slots.get_mut(&channel) {
                slot.forum = forum.id;
            }
            self.files_answer(channel, FileAsk::Libraries).await;
            // The board opens the first library: were the terminal to ask,
            // its answer could come after one the board chose (Search,
            // Upload) and replace it.
            let first = self.out.iter().rev().find_map(|(c, n)| match n {
                ToTerminal::Files(FileNews::Libraries(list)) if *c == channel => {
                    Some(list.first().map(|l| l.id))
                }
                _ => None,
            });
            if let Some(Some(library)) = first {
                self.files_answer(channel, FileAsk::Library { library }).await;
            }
        }
    }

    /// A screen's `Upload(library)`: a Files window on that library, ready
    /// to upload.
    async fn upload_here(&mut self, name: &str) {
        let store = self.board.store.clone();
        let Ok(Some(library)) = store.library_by_name(name).await else {
            warn!(library = %name, "Upload names a library that does not exist: \
                thea-admin library create {name} \"Title\" --writable yes");
            return self.message("That library is not on this board.");
        };
        let Ok(Some(forum)) = store.forum(library.forum_id).await else {
            return self.message("That library is not on this board.");
        };
        if let Some(channel) = self.open_slot(SlotKind::Libraries, &format!("{} files", forum.title)) {
            if let Some(slot) = self.slots.get_mut(&channel) {
                slot.forum = forum.id;
            }
            self.files_answer(channel, FileAsk::Libraries).await;
            self.files_answer(channel, FileAsk::Library { library: library.id })
                .await;
            // The form only for those who may send: say why at once
            // otherwise, not after it is filled in.
            if self.guest {
                return self.message("Guests cannot upload. Join the board to send files.");
            }
            let table = self.table().await;
            let who = crate::files::Who {
                user: self.user().map_or(0, |u| u.id),
                guest: false,
                table: &table,
            };
            if !crate::files::may(&store, &who, &library).await.upload {
                return self.message(&format!("{} does not take uploads from you.", library.title));
            }
            self.out.push((
                channel,
                ToTerminal::Files(FileNews::UploadHere { library: library.id }),
            ));
        }
    }

    /// Answers a Files window, with the board pictures a description shows.
    async fn files_answer(&mut self, channel: u32, ask: FileAsk) {
        let Some(u) = self.user().cloned() else { return };
        let Some(forum) = self.slots.get(&channel).map(|s| s.forum) else {
            return;
        };
        let table = self.table().await;
        let who = crate::files::Who {
            user: u.id,
            guest: self.guest,
            table: &table,
        };
        if let FileAsk::View { file } = ask {
            return self.view_picture(channel, file).await;
        }
        match ask {
            FileAsk::Approve { file, bonus_mib } => {
                return self
                    .moderate(channel, file, moderate::Verdict::Approve { bonus_mib })
                    .await;
            }
            FileAsk::Reject { file, reason } => {
                return self
                    .moderate(channel, file, moderate::Verdict::Reject { reason })
                    .await;
            }
            _ => {}
        }
        if matches!(
            ask,
            FileAsk::Stream { .. } | FileAsk::StreamAck { .. } | FileAsk::StreamStop { .. }
        ) {
            return self.stream_ask(channel, ask).await;
        }
        let opened = matches!(ask, FileAsk::Library { .. });
        let listed = matches!(ask, FileAsk::Libraries);
        let mut news = crate::files::answer(&self.board.store, &who, forum, ask).await;
        if let FileNews::Details {
            description,
            pictures,
            ..
        } = &mut news
            && let Ok(doc) = thea_rtext::Doc::from_cbor(description)
        {
            let names: Vec<String> = doc.pictures().into_iter().map(str::to_string).collect();
            *pictures = self.board_pictures(names).await;
        }
        // Moderators are told what a pending upload looks like (D-61).
        if let FileNews::Details {
            file,
            rights,
            looks_like,
            ..
        } = &mut news
            && file.pending
            && rights.manage
            && let Ok(Some(f)) = self.board.store.file(file.id).await
        {
            *looks_like = crate::files::looks_like(&self.board.store, &self.board.config, &f).await;
        }
        self.note_thumbnails(&news);
        if self.visitor.minor < 2 {
            older_media(&mut news);
        } else if !who.guest {
            self.own_stars(who.user, &mut news).await;
        }
        if let FileNews::Libraries(list) = &news
            && let Some(slot) = self.slots.get_mut(&channel)
        {
            slot.libraries = Some(list.clone());
        }
        self.out.push((channel, ToTerminal::Files(news)));
        if listed {
            let n = crate::files::new_files(&self.board.store, who.table, who.user, who.guest).await;
            let n = u32::try_from(n).unwrap_or(u32::MAX);
            self.out.push((channel, ToTerminal::Files(FileNews::NewTotal(n))));
        }
        if opened {
            // The library's new files are seen: the main screen's count drops.
            self.refresh().await;
        }
    }

    /// Lets `GetAsset` fetch the thumbnails of the files just listed.
    fn note_thumbnails(&mut self, news: &FileNews) {
        let files: &[thea_proto::files::FileInfo] = match news {
            FileNews::Files { files, .. } | FileNews::NewFiles(files) | FileNews::Waiting(files) => files,
            FileNews::Details { file, .. } => std::slice::from_ref(file),
            _ => &[],
        };
        if self.media.len() > MEDIA_LIMIT {
            self.media.clear();
        }
        for f in files {
            if let Some(h) = f.thumbnail {
                self.media
                    .insert(h, crate::media::cached(&self.board.config, &h.0));
            }
        }
    }

    /// Board pictures by name, kept to be sent when asked for.
    async fn board_pictures(&mut self, names: Vec<String>) -> Vec<(String, AssetHash)> {
        let cfg = &self.board.config;
        let dir = cfg.path(&cfg.paths.documents);
        let mut out = Vec::new();
        for name in names {
            if out.iter().any(|(n, _)| *n == name) {
                continue;
            }
            if let Some(data) = documents::picture(&dir, &name).await {
                let hash = AssetHash::of(&data);
                self.assets.insert(hash, data);
                out.push((name, hash));
            }
        }
        out
    }

    /// Opens a Forums window on a forum the member may read.
    async fn open_forums(&mut self, name: &str, title: &str) {
        let Some(u) = self.user().cloned() else { return };
        let store = &self.board.store;
        let forum = match store.forum_by_name(name).await {
            Ok(Some(c)) => c,
            Ok(None) => {
                warn!(forum = %name, "OpenForums names a forum that does not exist: \
                    thea-admin conference create {name} \"Title\"");
                return self.message("That forum is not on this board.");
            }
            Err(e) => {
                warn!("forum {name}: {e}");
                return self.message("That forum is not on this board.");
            }
        };
        let table = self.table().await;
        let who = forums::Who {
            connection: self.connection(),
            user: u.id,
            username: &u.username,
            guest: self.guest,
            table: &table,
            edit_minutes: self.board.config.forums.edit_minutes,
        };
        if !forums::may(store, &who, forum.id).await.read {
            return self.message("That forum is not open to you.");
        }
        let title = if title.trim().is_empty() {
            forum.title.clone()
        } else {
            title.to_string()
        };
        if let Some(channel) = self.open_slot(SlotKind::Forums, &title) {
            if let Some(slot) = self.slots.get_mut(&channel) {
                slot.forum = forum.id;
            }
            self.fill_forums(channel).await;
        }
    }

    async fn fill_forums(&mut self, channel: u32) {
        let Some(forum) = self.slots.get(&channel).map(|s| s.forum) else {
            return;
        };
        let Some(u) = self.user().cloned() else { return };
        let table = self.table().await;
        let who = forums::Who {
            connection: self.connection(),
            user: u.id,
            username: &u.username,
            guest: self.guest,
            table: &table,
            edit_minutes: self.board.config.forums.edit_minutes,
        };
        let news = forums::opening(&self.board.store, &who, forum).await;
        self.send_forum(channel, news).await;
    }

    /// Loads, resolves and sends a screen; a missing or broken one shows the
    /// board's `missing` or `error` screen instead.
    async fn show(&mut self, name: &str) {
        // Out of time: nowhere else to go but sign-out (accounts.md §5).
        let name = if self.clock.out { clock::OUT_OF_TIME } else { name };
        self.timers.clear();
        self.dialogs.clear();
        let mut table = self.table().await;
        if name == "totp_setup" {
            self.setup_facts(&mut table);
        }
        let form = std::mem::take(&mut self.form_values);
        let keep = std::mem::take(&mut self.keep);
        let mut name = name.to_string();
        let package = loop {
            match self.board.screens.load(&name) {
                Ok(p) => break p,
                Err(e) => {
                    warn!(screen = %name, "{e}");
                    let instead = if e.contains("not found") {
                        "missing"
                    } else {
                        "error"
                    };
                    if name == "missing" || name == "error" {
                        return self.end("This board's screens are being worked on. Please come back later.");
                    }
                    name = instead.to_string();
                }
            }
        };
        self.addon_facts(&mut table, &package.screen).await;
        let mut res = resolve(&name, &package, &table, &self.board.screens);
        if self.visitor.minor < 3 {
            older_videos(&mut res.screen.items);
        }
        if self.visitor.minor < 5 {
            older_boxes(&mut res);
        }
        for w in &res.warnings {
            if !w.starts_with("unknown placeholder") {
                warn!(screen = %name, "{w}");
            }
        }
        // A screen the terminal keeps is sent with its ticking text (the
        // clock, minutes on) left steady, and that text patched in at once:
        // so it is the same screen, kept once, whatever the minute (#143).
        let mut ticking_now: Vec<Patch> = Vec::new();
        if res.screen.cache != Cache::None {
            let mut unknown = Vec::new();
            for (item, text) in &res.ticking {
                if let Some(RItem::Text { text: shown, .. }) = res.screen.items.get_mut(*item)
                    && let Ok(i) = u32::try_from(*item)
                {
                    let steady = thea_screen::placeholder::fill_steady(text, &table, &mut unknown);
                    ticking_now.push(Patch::SetText {
                        item: i,
                        text: std::mem::replace(shown, steady),
                    });
                }
            }
        }
        let hash = match msg::screen_hash(&res.screen) {
            Ok(h) => h,
            Err(e) => {
                warn!(screen = %name, "{e}");
                return self.end("This screen could not be sent.");
            }
        };
        if self.assets.len() + res.assets.len() > ASSET_LIMIT {
            self.assets.clear();
        }
        self.assets
            .extend(res.assets.iter().map(|(h, d)| (*h, d.clone())));
        if res.screen.cache != Cache::None && self.sent.contains(&hash) {
            self.out.push((SCREEN, ToTerminal::ShowCached { hash }));
        } else {
            self.out.push((
                SCREEN,
                ToTerminal::ShowScreen {
                    hash,
                    screen: Box::new(res.screen.clone()),
                },
            ));
            self.sent.insert(hash);
            if res.screen.cache == Cache::Persistent
                && !self.guest
                && let Some(id) = self.user().map(|u| u.id)
            {
                self.board.screen_sent(id, hash, true);
            }
        }
        let keep_secrets = std::mem::take(&mut self.keep_secrets);
        let mut patches: Vec<Patch> = ticking_now;
        patches.extend(keep.into_iter().filter_map(|(id, value)| {
            let i = *res.ids.get(&id)?;
            match res.screen.items.get(i)? {
                RItem::Field { control, .. } => Some(Patch::Value {
                    control: *control,
                    value,
                }),
                _ => None,
            }
        }));
        if keep_secrets {
            patches.push(Patch::KeepSecrets);
        }
        if !patches.is_empty() {
            self.out.push((SCREEN, ToTerminal::PatchScreen { hash, patches }));
        }
        let now = Instant::now();
        self.timers = res
            .timers
            .iter()
            .map(|t| (now + Duration::from_secs(u64::from(t.after)), t.actions.clone()))
            .collect();
        self.tick = (!res.ticking.is_empty()).then(next_minute);
        debug!(screen = %name, "shown");
        if let Some(o) = &self.online {
            o.at(&name);
        }
        let boxes = res.boxes.clone();
        // A window moves into its box when the member comes to the screen,
        // not when the same screen is drawn again (one taken out stays out).
        let arrived = self.shown.as_ref().is_none_or(|s| s.name != name);
        self.shown = Some(Shown {
            name,
            res,
            hash,
            form,
        });
        self.place_boxes(&boxes, arrived).await;
    }

    pub fn screen_name(&self) -> Option<&str> {
        self.shown.as_ref().map(|s| s.name.as_str())
    }

    // ----- timers ------------------------------------------------------

    pub fn next_timer(&self) -> Option<Instant> {
        let page = self.chat_request.as_ref().map(|p| p.until);
        self.timers
            .iter()
            .map(|t| t.0)
            .chain(page)
            .chain(self.tick)
            .chain(self.clock.next_timer())
            .min()
    }

    /// Fills in the shown screen's ticking text again and sends it. All of
    /// it, changed or not: the terminal may have shown its cached copy.
    async fn tick_screen(&mut self) {
        self.tick = None;
        let Some(shown) = &self.shown else { return };
        if shown.res.ticking.is_empty() {
            return;
        }
        let (hash, ticking) = (shown.hash, shown.res.ticking.clone());
        let table = self.table().await;
        let mut unknown = Vec::new();
        let patches = ticking
            .iter()
            .filter_map(|(item, text)| {
                Some(Patch::SetText {
                    item: u32::try_from(*item).ok()?,
                    text: fill(text, &table, &mut unknown),
                })
            })
            .collect();
        self.out.push((SCREEN, ToTerminal::PatchScreen { hash, patches }));
        self.tick = Some(next_minute());
    }

    /// Runs the first timer that is due (its actions may change the screen,
    /// which clears the rest).
    pub async fn fire_timers(&mut self) {
        let now = Instant::now();
        if self.chat_request.as_ref().is_some_and(|p| p.until <= now) {
            self.chat_request_timed_out();
        }
        if self.tick.is_some_and(|t| t <= now) {
            self.tick_screen().await;
        }
        if self.clock.next_timer().is_some_and(|t| t <= now) {
            self.clock_due(now).await;
        }
        if let Some(i) = self.timers.iter().position(|t| t.0 <= now) {
            let (_, actions) = self.timers.remove(i);
            self.run(actions).await;
        }
    }
}

/// Download bytes carried over into this day, week and month (D-72): the
/// board's percent of what was left unused in the one before, up to its
/// cap. The last period is measured against today's allowance.
async fn carry_over(
    store: &thea_store::Store,
    files: &crate::config::FilesSection,
    user: i64,
    allowances: &[thea_store::templates::Allowance],
    starts: &[i64; 5],
    tz: &jiff::tz::TimeZone,
) -> [i64; 5] {
    let mut carried = [0i64; 5];
    let percent = i64::from(files.carry_over_percent.min(100));
    if percent == 0 {
        return carried;
    }
    let cap = i64::try_from(files.carry_over_cap_mib.saturating_mul(1024 * 1024)).unwrap_or(i64::MAX);
    for n in 1..=3 {
        let period = thea_store::templates::PERIODS[n];
        let Some(allowed) = allowances
            .iter()
            .find(|a| a.resource == "download_bytes" && a.period == period)
            .and_then(|a| a.amount)
        else {
            continue;
        };
        let before = facts::period_starts(starts[n] - 1, tz, 0)[n];
        let since_before = store.downloads_since(user, before).await.unwrap_or((0, 0)).0;
        let since_start = store.downloads_since(user, starts[n]).await.unwrap_or((0, 0)).0;
        carried[n] = carry(allowed, since_before - since_start, percent, cap);
    }
    carried
}

/// `percent` of what `used` left of `allowed`, at most `cap` (0: no cap).
fn carry(allowed: i64, used: i64, percent: i64, cap: i64) -> i64 {
    let c = (allowed - used).max(0).saturating_mul(percent) / 100;
    if cap > 0 { c.min(cap) } else { c }
}

/// Just after the clock's next whole minute.
fn next_minute() -> Instant {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let into = Duration::from_millis(u64::try_from(secs.as_millis() % 60_000).unwrap_or(0));
    Instant::now() + Duration::from_secs(60) - into + Duration::from_millis(200)
}

/// "a password has 10 to 1024 characters" → "A password has 10 to 1024 characters."
fn sentence(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => {
            let mut out: String = f.to_uppercase().chain(c).collect();
            if !out.ends_with('.') {
                out.push('.');
            }
            out
        }
        None => String::new(),
    }
}

impl Session {
    /// The stars the member gave the files listed (D-105).
    async fn own_stars(&self, user: i64, news: &mut FileNews) {
        let files: &mut [thea_proto::files::FileInfo] = match news {
            FileNews::Files { files, .. } | FileNews::NewFiles(files) | FileNews::Waiting(files) => files,
            FileNews::Details { file, .. } => std::slice::from_mut(&mut **file),
            _ => return,
        };
        if files.iter().all(|f| f.ratings == 0) {
            return;
        }
        let Ok(mine) = self.board.store.my_ratings(user).await else {
            return;
        };
        for f in files {
            f.mine = mine.get(&f.id).copied().unwrap_or(0);
        }
    }
}

/// A 1.0 or 1.1 terminal knows no music (D-103): its files are sent as
/// plain files, which it can still download.
fn older_media(news: &mut FileNews) {
    let files: &mut [thea_proto::files::FileInfo] = match news {
        FileNews::Files { files, .. } | FileNews::NewFiles(files) | FileNews::Waiting(files) => files,
        FileNews::Details { file, .. } => std::slice::from_mut(&mut **file),
        _ => &mut [],
    };
    for f in files {
        if f.media == Some(thea_proto::files::MediaKind::Music) {
            f.media = None;
        }
    }
}

/// A 1.4 terminal knows no add-on boxes (D-119): each becomes its empty
/// panel (in its place, so the items after it keep their numbers), and
/// nothing opens in it.
fn older_boxes(res: &mut thea_screen::resolve::Resolution) {
    for item in &mut res.screen.items {
        if let RItem::AddOn { rect, .. } = item {
            *item = RItem::Rect {
                rect: *rect,
                pen: None,
                fill: thea_screen::resolve::RFill::Solid(thea_screen::Rgba(0x10, 0x18, 0x28, 0x60)),
            };
        }
    }
    res.boxes.clear();
}

/// A 1.2 terminal knows no `Video` items (D-113): each becomes its poster,
/// as a still picture, or a dark box when it has none (in its place, so the
/// items after it keep their numbers).
fn older_videos(items: &mut [RItem]) {
    for item in items.iter_mut() {
        if let RItem::Video {
            rect,
            poster,
            fit,
            alt,
            ..
        } = item
        {
            *item = match poster {
                Some(asset) => RItem::Image {
                    rect: *rect,
                    asset: *asset,
                    fit: *fit,
                    radius: 0,
                    opacity: 1.0,
                    alt: alt.take(),
                    animate: Default::default(),
                },
                None => RItem::Rect {
                    rect: *rect,
                    pen: None,
                    fill: thea_screen::resolve::RFill::Solid(thea_screen::Rgba(0x12, 0x14, 0x1a, 0xff)),
                },
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{carry, next_minute};

    #[test]
    fn carry_over_is_a_share_of_what_was_left_up_to_the_cap() {
        assert_eq!(carry(100, 40, 50, 0), 30);
        assert_eq!(carry(100, 40, 50, 20), 20);
        assert_eq!(carry(100, 150, 50, 0), 0, "overspent: nothing carries");
        assert_eq!(carry(100, 0, 100, 0), 100);
    }

    use std::time::Duration;
    use tokio::time::Instant;

    #[test]
    fn the_tick_comes_just_after_the_next_whole_minute() {
        let wait = next_minute() - Instant::now();
        assert!(
            wait > Duration::from_millis(100) && wait <= Duration::from_millis(60_200),
            "{wait:?}"
        );
        let at = std::time::SystemTime::now() + wait;
        let ms = at
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            % 60_000;
        assert!((150..=300).contains(&ms), "{ms} ms past the minute");
    }
}
