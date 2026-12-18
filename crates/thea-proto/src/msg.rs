//! Messages, both directions (docs/protocol.md §4 to §10), encoded as CBOR.
//!
//! Evolution rules (§4): new fields are added only with `#[serde(default)]`,
//! so an older peer ignores them and a newer peer fills them in; new
//! variants come only with a new minor version, and each side sends only
//! what the lower minor version knows.

use serde::{Deserialize, Serialize};
use thea_screen::resolve::{AssetHash, ResolvedScreen};
use thiserror::Error;

/// This build's protocol version, `(major, minor)`.
pub const PROTOCOL: (u16, u16) = (1, 5);

/// Session control.
pub const CONTROL: u32 = 0;
/// The main window's screen.
pub const SCREEN: u32 = 1;

/// A screen's identity on the wire: BLAKE3 of its CBOR form.
pub type ScreenHash = AssetHash;

/// At most this many slots in a session, the main window included (§6).
pub const MAX_SLOTS: usize = 64;

/// The kinds of slot (§6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SlotKind {
    Screen,
    Document,
    Forums,
    Libraries,
    Mail,
    #[serde(rename = "WhoIsOn")]
    WhosOnline,
    Chat,
    /// A private chat between two members (M4 step 4.9).
    Private,
    Search,
    Transfers,
    Upload,
    AddOn,
    Dialog,
    #[serde(rename = "Sysop")]
    Admin,
    /// The About you window (#77 and after).
    Profile,
}

impl SlotKind {
    /// Kinds with one window a session: opening again brings it forward.
    pub fn single(self) -> bool {
        matches!(
            self,
            SlotKind::Mail
                | SlotKind::WhosOnline
                | SlotKind::Search
                | SlotKind::Transfers
                | SlotKind::Profile
        )
    }

    /// What a member with this window open is doing, for who's-online.
    pub fn doing(self) -> &'static str {
        match self {
            SlotKind::Screen => "on the menus",
            SlotKind::Document => "reading",
            SlotKind::Forums => "in the forums",
            SlotKind::Libraries | SlotKind::Upload => "in the files",
            SlotKind::Mail => "reading mail",
            SlotKind::WhosOnline => "looking at who's online",
            SlotKind::Chat | SlotKind::Private => "chatting",
            SlotKind::Search => "searching",
            SlotKind::Transfers => "moving files",
            SlotKind::AddOn => "playing",
            SlotKind::Dialog => "answering a question",
            SlotKind::Admin => "minding the board",
            SlotKind::Profile => "writing about themselves",
        }
    }
}

/// One member in the who's-online list (§6, content.md §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineVisitor {
    #[serde(rename = "node")]
    pub connection: u32,
    #[serde(rename = "handle")]
    pub username: String,
    /// The kinds of window they have open, never what is in them.
    pub doing: Vec<SlotKind>,
    pub minutes_on: u32,
    /// They turned "do not disturb" on: pages to them are refused.
    #[serde(default)]
    pub busy: bool,
    /// This entry is the member the list was sent to.
    #[serde(default)]
    pub you: bool,
}

/// The Go menu (§7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Nav {
    Back,
    Forward,
    Home,
    Bookmark,
    Bookmarks,
    Jump(String),
}

/// A form field's value as typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldValue {
    Text(String),
    On(bool),
}

/// A small change to the screen on display (`Select`, `SetText`, `Repaint`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Patch {
    Select {
        control: u32,
        on: bool,
    },
    SetText {
        item: u32,
        text: String,
    },
    Repaint,
    /// Fills in a field, as when a form comes back with an error (#15).
    /// Kept out of the screen itself so its hash stays the same.
    Value {
        control: u32,
        value: FieldValue,
    },
    /// Puts back the password fields as this terminal last sent them: the
    /// form was refused for another reason (a taken handle). The board
    /// never sends passwords itself.
    KeepSecrets,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DialogKind {
    Message(String),
    Confirm(String),
    /// A question with a line of text for an answer, at most `max`
    /// characters: answered with `Reply`, or `Answer { yes: false }` to
    /// cancel.
    Ask {
        text: String,
        max: u32,
    },
}

/// Terminal to server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToServer {
    Hello {
        protocol: (u16, u16),
        terminal: String,
        #[serde(default)]
        os: String,
        #[serde(default)]
        languages: Vec<String>,
        window: (u32, u32),
        #[serde(default = "one")]
        scale: f32,
        /// The stored remember-me token for this board.
        #[serde(default)]
        token: Option<String>,
        /// Set instead of `token` to resume a dropped session (D-12).
        #[serde(default)]
        resume: Option<String>,
    },
    Ping,
    Pong,
    Bye {
        reason: String,
    },
    Pressed {
        hash: ScreenHash,
        control: u32,
    },
    Key {
        hash: ScreenHash,
        key: String,
    },
    Menu {
        hash: ScreenHash,
        control: u32,
    },
    /// A form, sent by pressing `control` (a button with `Submit`).
    Submit {
        hash: ScreenHash,
        control: u32,
        fields: Vec<(u32, FieldValue)>,
    },
    Navigate(Nav),
    Resize {
        width: u32,
        height: u32,
        scale: f32,
    },
    GetAsset {
        hash: AssetHash,
    },
    /// The answer to a `Dialog`: OK or Yes is `true`.
    Answer {
        dialog: u32,
        yes: bool,
    },
    CloseSlot {
        channel: u32,
    },
    /// Protocol 1.5: the member takes an add-on's window out of its box on
    /// the screen into a window of its own (D-119). Answered by
    /// `PlaceSlot { place: None }`.
    PopOut {
        channel: u32,
    },
    /// The board's pictures, for the editor's picture picker; answered by
    /// `PictureList` on channel 0.
    ListPictures,
    /// A Forums window's request, on its channel.
    Forum(crate::forum::ForumAsk),
    /// A Chat window's request, on its channel.
    Chat(crate::chat::ChatAsk),
    /// A Mail window's request, on its channel.
    Mail(crate::mail::MailAsk),
    /// A private chat window's request, on its channel.
    Private(crate::chat::PrivateAsk),
    /// The answer to an `Ask` dialog.
    Reply {
        dialog: u32,
        text: String,
    },
    /// Asks the member on `connection` (from the who's-online list) to chat,
    /// with a short note.
    #[serde(rename = "Page")]
    ChatRequest {
        #[serde(rename = "node")]
        connection: u32,
        #[serde(default)]
        note: String,
    },
    /// The answer to `ChatRequested`.
    #[serde(rename = "PageAnswer")]
    ChatAnswer {
        page: u64,
        answer: crate::live::ChatAnswer,
    },
    /// Turns "do not disturb" on or off for this call.
    DoNotDisturb(bool),
    /// Asks for the member's own keys and backup; answered by `MyKeys`.
    GetMyKeys,
    /// The member's new public keys (made in the terminal); answered by `MyKeys`.
    PutKeys(crate::keys::PublicKeys),
    /// The member's locked key backup; answered by `MyKeys`.
    PutKeyBackup(#[serde(with = "serde_bytes")] Vec<u8>),
    /// Other members' public keys, by handle; answered by `Keys`.
    GetKeys {
        #[serde(rename = "handles")]
        usernames: Vec<String>,
    },
    /// A Files window's request, on its channel.
    Files(crate::files::FileAsk),
    /// The Search window's request, on its channel.
    Search(crate::search::SearchAsk),
    /// The About you window's request, on its channel.
    Profile(crate::profile::ProfileAsk),
    /// A report to the admin, on any channel; answered with a message.
    Report {
        what: crate::moderation::Reportable,
        reason: String,
    },
    /// Opens the Transfers window (single), when the terminal has
    /// something to transfer and no window for it.
    OpenTransfers,
    /// A transfer's request, on the Transfers window's channel.
    Transfer(crate::transfer::TransferAsk),
    /// Opens one of the Admin menu's windows (single each).
    #[serde(rename = "OpenSysop")]
    OpenAdmin(crate::admin::AdminPage),
    /// A Admin window's request, on its channel.
    #[serde(rename = "Sysop")]
    Admin(crate::admin::AdminAsk),
    /// Protocol 1.2: `ShowCached` named a screen this terminal no longer
    /// has; the board sends it whole (#22).
    GetScreen {
        hash: ScreenHash,
    },
    /// Protocol 1.4: the member's bookmarks (D-118), on channel 0 (or a
    /// window's own, for `Here`); answered by `Bookmarks`.
    Bookmarks(crate::bookmarks::BookmarkAsk),
}

fn one() -> f32 {
    1.0
}

/// Server to terminal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToTerminal {
    Welcome {
        protocol: (u16, u16),
        board: String,
        min_terminal: String,
        #[serde(default)]
        update_hint: Option<String>,
    },
    #[serde(rename = "LoggedIn")]
    SignedIn {
        user: String,
        #[serde(default)]
        token: Option<String>,
        resume: String,
    },
    Resumed {
        resume: String,
    },
    /// The member asked the board to forget this computer: drop the
    /// stored remember-me token for this board.
    #[serde(rename = "ForgetLogin")]
    ForgetSignIn,
    Ping,
    Pong,
    Bye {
        reason: String,
    },
    OpenSlot {
        channel: u32,
        kind: SlotKind,
        #[serde(default)]
        title: String,
        /// Protocol 1.5: an add-on's window opened in its box on the screen
        /// shown, by the add-on's name (D-119); `None`, a window of its own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<String>,
    },
    CloseSlot {
        channel: u32,
    },
    /// Bring an open slot's window to the front (a single-instance kind
    /// opened again).
    FocusSlot {
        channel: u32,
    },
    /// A `Document` slot's text: a rich-text document in its CBOR form,
    /// placeholders already filled. The terminal checks it before showing
    /// it (content.md §1.3).
    DocumentText {
        #[serde(with = "serde_bytes")]
        cbor: Vec<u8>,
        /// The board pictures it shows, by name; fetched with `GetAsset`.
        #[serde(default)]
        pictures: Vec<(String, AssetHash)>,
    },
    /// The board's pictures by name, for the picture picker; fetched with
    /// `GetAsset`.
    PictureList {
        pictures: Vec<(String, AssetHash)>,
    },
    /// A Forums window's answer, on its channel.
    Forum(crate::forum::ForumNews),
    /// What a Chat window hears, on its channel.
    Chat(crate::chat::ChatNews),
    /// A Mail window's answer, on its channel.
    Mail(crate::mail::MailNews),
    /// What a private chat window hears, on its channel.
    Private(crate::chat::PrivateNews),
    /// Unread letters in the member's inbox, on channel 0: at sign-in and
    /// whenever it changes.
    UnreadMail(u32),
    /// The `WhosOnline` slot's list, sent whole on every change.
    OnlineList {
        #[serde(rename = "callers")]
        visitors: Vec<OnlineVisitor>,
    },
    ShowScreen {
        hash: ScreenHash,
        screen: Box<ResolvedScreen>,
    },
    ShowCached {
        hash: ScreenHash,
    },
    PatchScreen {
        hash: ScreenHash,
        patches: Vec<Patch>,
    },
    /// Part of an asset. `offset` + data length = `total` on the last part.
    Asset {
        hash: AssetHash,
        offset: u64,
        total: u64,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    AssetMissing {
        hash: AssetHash,
    },
    /// Protocol 1.2: a `PlaySound` step ran. The sound is one of the shown
    /// screen's assets, fetched with `GetAsset` when not at hand (#121).
    PlaySound {
        hash: AssetHash,
    },
    Dialog {
        id: u32,
        kind: DialogKind,
    },
    /// Something to show without disturbing the screen (§9).
    Notify(crate::live::Notice),
    /// Someone pages the member; answered with `ChatAnswer`.
    #[serde(rename = "Paged")]
    ChatRequested {
        page: u64,
        from: String,
        #[serde(default)]
        note: String,
        /// A page for the admin: any member holding `admin.chat` may answer.
        #[serde(default)]
        #[serde(rename = "sysop")]
        admin: bool,
    },
    /// The page is over (answered elsewhere, or the pager gave up): close
    /// its question.
    #[serde(rename = "PageOver")]
    ChatRequestOver {
        page: u64,
    },
    /// Whether "do not disturb" is on, after the member or the board changed it.
    DoNotDisturb(bool),
    /// The member's own keys as the board has them.
    MyKeys(crate::keys::MyKeys),
    /// Members' public keys: each handle as the board spells it, and their
    /// keys (`None`: no such member, or no keys yet).
    Keys {
        keys: Vec<(String, Option<crate::keys::PublicKeys>)>,
    },
    /// A key request was refused, in plain words.
    KeysRefused(String),
    /// A Files window's answer, on its channel.
    Files(crate::files::FileNews),
    /// The Search window's answer, on its channel.
    Search(crate::search::SearchNews),
    /// The About you window's news, on its channel.
    Profile(crate::profile::ProfileNews),
    /// A transfer's news, on the Transfers window's channel.
    Transfer(crate::transfer::TransferNews),
    /// The Admin windows this member may open (empty: no Admin menu); sent
    /// after sign-in and whenever it changes.
    Powers(Vec<crate::admin::AdminPage>),
    /// A Admin window's news, on its channel.
    #[serde(rename = "Sysop")]
    Admin(crate::admin::AdminNews),
    /// Protocol 1.4: the member's bookmarks, whole (D-118), on channel 0:
    /// after sign-in and after every change. Unsorted comes first.
    Bookmarks(Vec<crate::bookmarks::Category>),
    /// Protocol 1.4: a screen's `Bookmarks` step: show the bookmarks.
    ShowBookmarks,
    /// Protocol 1.5: where an add-on's window shows (D-119), on channel 0:
    /// `Some(name)`, in the box for the add-on `name` on the screen shown;
    /// `None`, in a desktop window of its own. A slot is in a window until
    /// placed.
    PlaceSlot {
        channel: u32,
        place: Option<String>,
    },
}

#[derive(Debug, Error)]
pub enum MsgError {
    #[error("could not encode: {0}")]
    Encode(String),
    /// Unknown message kind or bad data. On channel 0 this ends the session.
    #[error("could not decode: {0}")]
    Decode(String),
}

pub fn encode<T: Serialize>(m: &T) -> Result<Vec<u8>, MsgError> {
    let mut out = Vec::new();
    ciborium::into_writer(m, &mut out).map_err(|e| MsgError::Encode(e.to_string()))?;
    Ok(out)
}

pub fn decode<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, MsgError> {
    ciborium::from_reader(bytes).map_err(|e| MsgError::Decode(e.to_string()))
}

/// The hash a screen is known by: BLAKE3 of its CBOR form.
pub fn screen_hash(screen: &ResolvedScreen) -> Result<ScreenHash, MsgError> {
    Ok(AssetHash::of(&encode(screen)?))
}

/// Whether the peer's version can talk to this build: majors must match.
pub fn compatible(theirs: (u16, u16)) -> bool {
    theirs.0 == PROTOCOL.0
}

/// The minor version both sides use: the lower of the two.
pub fn agreed_minor(theirs: (u16, u16)) -> u16 {
    theirs.1.min(PROTOCOL.1)
}

impl ToServer {
    /// Messages that carry a password or token are never compressed (§3).
    pub fn secret(&self) -> bool {
        matches!(self, ToServer::Hello { .. } | ToServer::Submit { .. })
    }
}

impl ToTerminal {
    pub fn secret(&self) -> bool {
        matches!(self, ToTerminal::SignedIn { .. } | ToTerminal::Resumed { .. })
    }
}
