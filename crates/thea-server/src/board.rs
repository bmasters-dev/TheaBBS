//! What every session shares: settings, database, screens, limits, and the
//! sessions waiting for their member to come back.

use crate::config::Config;
use crate::session::Session;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use thea_proto::live::{ChatAnswer, Notice};
use thea_proto::msg::ScreenHash;
use thea_proto::msg::{OnlineVisitor, SlotKind};
use thea_screen::Folder;
use thea_store::Store;
use thea_store::limiter::{Limiter, Limits};
use tokio::sync::{Notify, watch};
use tokio::time::Instant;
use tracing::{info, warn};

/// Sessions waiting for their member, by BLAKE3 of the resume token.
type Parked = HashMap<[u8; 32], (Instant, Box<Session>)>;

/// How long a dropped session waits for its member (D-12).
pub const RESUME_WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub struct Board {
    pub config: Config,
    pub store: Store,
    pub screens: Folder,
    pub tls: Arc<rustls_config::ServerConfig>,
    /// Seals two-step secrets (data-model.md §3.2).
    pub secret_key: crate::twostep::SecretKey,
    limiter: Mutex<Limiter>,
    /// The `Persistent` screens each member's terminal was sent, newest
    /// last, so a later visit sends `ShowCached` for them (#22). Kept
    /// while the board is open.
    screens_sent: Mutex<HashMap<i64, VecDeque<ScreenHash>>>,
    online: Arc<Who>,
    /// Only members on the local network may connect (D-40).
    local_only: AtomicBool,
    parked: Mutex<Parked>,
    /// Goes up when the screen files change.
    pub reload: watch::Sender<u64>,
    /// Goes up when flags, templates or allowances change, here or from
    /// `thea-admin`; sessions resolve their screen again.
    pub accounts: watch::Sender<i64>,
    /// The newest activity-log entry's id, here or from the admin tools:
    /// open Activity log windows follow it.
    pub activity: watch::Sender<i64>,
    /// The last page's number; each page gets the next.
    pages: AtomicU64,
    /// The newest broadcast delivered (`None` until the first look).
    broadcasts: Mutex<Option<i64>>,
    /// Who is in each chat room: room → connection → handle.
    rooms: Mutex<BTreeMap<i64, BTreeMap<u32, String>>>,
    /// The board is stopping: no more file bytes go out, so what was sent
    /// is charged before the database closes.
    stopping: AtomicBool,
    /// How long a minute of members' time is, in milliseconds: 60 000,
    /// except in tests that run a fast clock.
    minute_ms: AtomicU64,
    /// The add-ons running (M7).
    pub addons: crate::addons::Runtime,
    /// A newer version installed while this one runs (M9 step 9.2).
    update_waiting: Mutex<Option<String>>,
}

/// Re-exported so the server and tests name the same type.
pub mod rustls_config {
    pub use tokio_rustls::rustls::ServerConfig;
}

/// Who's online: one entry per logged-in session, by connection number.
#[derive(Debug, Default)]
pub struct Who {
    connections: Mutex<BTreeMap<u32, WhoEntry>>,
    /// Goes up on every change, so who's-online windows can follow.
    pub changed: watch::Sender<u64>,
}

#[derive(Debug, Clone)]
struct WhoEntry {
    username: String,
    /// The account (the guest account for guests).
    user: i64,
    guest: bool,
    doing: Vec<SlotKind>,
    since: Instant,
    /// Holds `admin.chat`: "Ask the admin to chat" rings here.
    chat_admin: bool,
    /// "Do not disturb": pages are refused.
    busy: bool,
    mailbox: Arc<Mailbox>,
    /// Where they called from, for the admin.
    address: String,
    /// The screen in their main window, for the admin.
    screen: String,
    /// Minutes left on the board; `None`: unlimited.
    left: Option<u32>,
}

/// Something one session tells another (protocol.md §9).
#[derive(Debug, Clone, PartialEq)]
pub enum Live {
    Notice(Notice),
    /// A page for this member from the member on `from_connection`.
    ChatRequested {
        page: u64,
        from_connection: u32,
        from: String,
        note: String,
        admin: bool,
    },
    /// The answer to a page this member sent.
    Answered {
        page: u64,
        connection: u32,
        by: String,
        answer: ChatAnswer,
    },
    /// A page this member was asked is over.
    Over {
        page: u64,
    },
    /// A private chat with the member on `from_connection` begins: this member
    /// accepted their page.
    PrivateOpen {
        chat: u64,
        from_connection: u32,
        from: String,
    },
    /// News for this member's window on a private chat.
    Private {
        chat: u64,
        news: thea_proto::chat::PrivateNews,
    },
    /// A letter arrived for this member.
    Mail {
        from: String,
    },
    /// News for this member's window on a chat room.
    Chat {
        room: i64,
        news: thea_proto::chat::ChatNews,
    },
    /// An admin ends this call (plan-m6.md 6.4); the member sees why.
    Kicked {
        by: String,
        reason: String,
    },
    /// Something an add-on asked for this member's window on it.
    AddOn {
        addon: String,
        out: thea_addon::Out,
    },
}

/// A session's incoming live events. The session's loop waits on `bell`.
#[derive(Debug, Default)]
pub struct Mailbox {
    queue: Mutex<VecDeque<Live>>,
    pub bell: Notify,
}

/// More than this many waiting events and the oldest are dropped: a
/// session that is gone for a minute does not hoard them.
const MAILBOX_SIZE: usize = 100;

impl Mailbox {
    fn post(&self, l: Live) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= MAILBOX_SIZE {
            q.pop_front();
        }
        q.push_back(l);
        drop(q);
        self.bell.notify_one();
    }

    /// Everything waiting, oldest first.
    pub fn take(&self) -> Vec<Live> {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.drain(..).collect()
    }
}

/// Another member as paging sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Callee {
    pub username: String,
    pub busy: bool,
    pub guest: bool,
}

impl Who {
    fn connections(&self) -> MutexGuard<'_, BTreeMap<u32, WhoEntry>> {
        self.connections.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn bump(&self) {
        self.changed.send_modify(|v| *v += 1);
    }
}

/// A logged-in session's place in the who's-online list, given up when the
/// session ends.
#[derive(Debug)]
pub struct Online {
    who: Arc<Who>,
    pub connection: u32,
    pub mailbox: Arc<Mailbox>,
}

impl Online {
    /// Whether this member holds `admin.chat` (from their latest facts).
    pub fn chat_admin(&self, on: bool) {
        if let Some(e) = self.who.connections().get_mut(&self.connection) {
            e.chat_admin = on;
        }
    }

    /// Turns "do not disturb" on or off.
    pub fn busy(&self, on: bool) {
        let mut connections = self.who.connections();
        if let Some(e) = connections.get_mut(&self.connection)
            && e.busy != on
        {
            e.busy = on;
            drop(connections);
            self.who.bump();
        }
    }

    pub fn is_busy(&self) -> bool {
        self.who
            .connections()
            .get(&self.connection)
            .is_some_and(|e| e.busy)
    }

    /// The screen in the member's main window, for the admin's list.
    pub fn at(&self, screen: &str) {
        let mut connections = self.who.connections();
        if let Some(e) = connections.get_mut(&self.connection)
            && e.screen != screen
        {
            e.screen = screen.to_string();
            drop(connections);
            self.who.bump();
        }
    }

    /// The member's minutes left, for the admin's list.
    pub fn left(&self, minutes: Option<u32>) {
        let mut connections = self.who.connections();
        if let Some(e) = connections.get_mut(&self.connection)
            && e.left != minutes
        {
            e.left = minutes;
            drop(connections);
            self.who.bump();
        }
    }

    /// The kinds of window the member has open (never what is in them).
    pub fn doing(&self, kinds: Vec<SlotKind>) {
        let mut connections = self.who.connections();
        if let Some(e) = connections.get_mut(&self.connection)
            && e.doing != kinds
        {
            e.doing = kinds;
            drop(connections);
            self.who.bump();
        }
    }
}

impl Drop for Online {
    fn drop(&mut self) {
        self.who.connections().remove(&self.connection);
        self.who.bump();
    }
}

impl Board {
    pub fn new(
        config: Config,
        store: Store,
        tls: Arc<rustls_config::ServerConfig>,
        secret_key: crate::twostep::SecretKey,
    ) -> Board {
        let screens = Folder::new(&config.path(&config.paths.screens));
        Board {
            config,
            store,
            screens,
            tls,
            secret_key,
            limiter: Mutex::new(Limiter::new(Limits::default())),
            screens_sent: Mutex::default(),
            online: Arc::new(Who::default()),
            local_only: AtomicBool::new(false),
            parked: Mutex::new(HashMap::new()),
            reload: watch::Sender::new(0),
            accounts: watch::Sender::new(0),
            activity: watch::Sender::new(0),
            pages: AtomicU64::new(0),
            broadcasts: Mutex::new(None),
            rooms: Mutex::new(BTreeMap::new()),
            stopping: AtomicBool::new(false),
            minute_ms: AtomicU64::new(60_000),
            addons: crate::addons::Runtime::default(),
            update_waiting: Mutex::new(None),
        }
    }

    /// The version installed over this running one, if any (M9 step 9.2).
    pub fn update_waiting(&self) -> Option<String> {
        self.update_waiting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Notes a newer version installed, once: in the log (the board's
    /// window), the activity log (which wakes admins' sessions), and the
    /// setting `thea-conf` reads.
    pub async fn note_update(&self, version: String) {
        {
            let mut waiting = self.update_waiting.lock().unwrap_or_else(|e| e.into_inner());
            if waiting.as_ref() == Some(&version) {
                return;
            }
            *waiting = Some(version.clone());
        }
        let text = crate::update::message(&version);
        warn!("{text}");
        let json = serde_json::to_string(&version).unwrap_or_default();
        if let Err(e) = self.store.set_setting(crate::update::WAITING, &json).await {
            warn!("noting the update: {e}");
        }
        crate::activity::log(
            &self.store,
            crate::activity::Entry::new(crate::activity::Kind::Setting, None, text),
        )
        .await;
    }

    /// How long a minute of members' time is (accounts.md §5).
    pub fn minute(&self) -> Duration {
        Duration::from_millis(self.minute_ms.load(Ordering::Relaxed))
    }

    /// Runs members' clocks faster, for tests: calls that start after
    /// this count a minute every `minute`.
    pub fn set_minute(&self, minute: Duration) {
        let ms = u64::try_from(minute.as_millis()).unwrap_or(u64::MAX).max(1);
        self.minute_ms.store(ms, Ordering::Relaxed);
    }

    /// Stops sending file bytes (downloads, streams) before the board
    /// stops; members' terminals resume them later.
    pub fn stop_sending(&self) {
        self.stopping.store(true, Ordering::Relaxed);
    }

    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    pub fn local_only(&self) -> bool {
        self.local_only.load(Ordering::Relaxed)
    }

    /// Reads the access setting again; logs when it changes.
    pub async fn refresh_access(&self) {
        match self.store.setting(crate::access::LOCAL_ONLY).await {
            Ok(v) => {
                let now = crate::access::parse(v.as_deref());
                if self.local_only.swap(now, Ordering::Relaxed) != now {
                    info!("{}", access_words(now));
                    if now {
                        self.end_outside();
                    }
                }
            }
            Err(e) => warn!("reading the access setting: {e}"),
        }
    }

    /// Ends every connection from outside the board's own network, once
    /// the board takes only local ones (#27); how many.
    pub fn end_outside(&self) -> usize {
        let boxes: Vec<(u32, Arc<Mailbox>)> = self
            .online
            .connections()
            .iter()
            .filter(|(_, e)| !may_stay(&e.address))
            .map(|(c, e)| (*c, e.mailbox.clone()))
            .collect();
        for (connection, m) in &boxes {
            info!(
                connection,
                "ending a connection from outside: the board takes only local ones now"
            );
            m.post(local_only_kick());
        }
        boxes.len()
    }

    /// The screens a member's terminal was sent on earlier visits.
    pub fn screens_sent(&self, user: i64) -> Vec<ScreenHash> {
        let sent = self.screens_sent.lock().unwrap_or_else(|e| e.into_inner());
        sent.get(&user)
            .map(|q| q.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Notes a `Persistent` screen sent to a member (or, `keep` false,
    /// one their terminal turned out not to have).
    pub fn screen_sent(&self, user: i64, hash: ScreenHash, keep: bool) {
        /// The most remembered per member.
        const MAX: usize = 512;
        let mut sent = self.screens_sent.lock().unwrap_or_else(|e| e.into_inner());
        let q = sent.entry(user).or_default();
        q.retain(|h| *h != hash);
        if keep {
            q.push_back(hash);
            while q.len() > MAX {
                q.pop_front();
            }
        }
    }

    pub fn limiter(&self) -> MutexGuard<'_, Limiter> {
        self.limiter.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Puts a logged-in member on the lowest free connection.
    pub fn online(&self, username: &str, user: i64, guest: bool, address: &str) -> Online {
        let mailbox = Arc::new(Mailbox::default());
        let mut connections = self.online.connections();
        let connection = (1..).find(|n| !connections.contains_key(n)).unwrap_or(u32::MAX);
        connections.insert(
            connection,
            WhoEntry {
                username: username.to_string(),
                user,
                guest,
                doing: vec![SlotKind::Screen],
                since: Instant::now(),
                chat_admin: false,
                busy: false,
                mailbox: mailbox.clone(),
                address: address.to_string(),
                screen: String::new(),
                left: None,
            },
        );
        drop(connections);
        self.online.bump();
        // The switch may have gone on while this member was signing in.
        if self.local_only() && !may_stay(address) {
            mailbox.post(local_only_kick());
        }
        Online {
            who: self.online.clone(),
            connection,
            mailbox,
        }
    }

    /// The member on `connection`, if anyone is.
    pub fn callee(&self, connection: u32) -> Option<Callee> {
        self.online.connections().get(&connection).map(|e| Callee {
            username: e.username.clone(),
            busy: e.busy,
            guest: e.guest,
        })
    }

    /// Members holding `admin.chat` who are not busy, other than `except`.
    /// Whether the member on `connection` holds `admin.chat` (busy or not).
    pub fn is_chat_admin(&self, connection: u32) -> bool {
        self.online
            .connections()
            .get(&connection)
            .is_some_and(|e| e.chat_admin)
    }

    pub fn chat_admins(&self, except: Option<u32>) -> Vec<u32> {
        self.online
            .connections()
            .iter()
            .filter(|(n, e)| e.chat_admin && !e.busy && !e.guest && Some(**n) != except)
            .map(|(n, _)| *n)
            .collect()
    }

    fn rooms(&self) -> MutexGuard<'_, BTreeMap<i64, BTreeMap<u32, String>>> {
        self.rooms.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Who is in a room: handles in order, each once.
    pub fn room_people(&self, room: i64) -> Vec<String> {
        let mut people: Vec<String> = self
            .rooms()
            .get(&room)
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        people.sort_by_key(|h| h.to_lowercase());
        people.dedup();
        people
    }

    /// Puts the member on `connection` in a room; whether they were not in it.
    pub fn enter_room(&self, room: i64, connection: u32, username: &str) -> bool {
        self.rooms()
            .entry(room)
            .or_default()
            .insert(connection, username.to_string())
            .is_none()
    }

    /// Takes the member on `connection` out of a room; whether they were in it.
    pub fn leave_room(&self, room: i64, connection: u32) -> bool {
        let mut rooms = self.rooms();
        let Some(m) = rooms.get_mut(&room) else {
            return false;
        };
        let was = m.remove(&connection).is_some();
        if m.is_empty() {
            rooms.remove(&room);
        }
        was
    }

    /// Tells everyone in a room.
    pub fn tell_room(&self, room: i64, news: &thea_proto::chat::ChatNews) {
        let connections: Vec<u32> = self
            .rooms()
            .get(&room)
            .map(|m| m.keys().copied().collect())
            .unwrap_or_default();
        for n in connections {
            self.post(
                n,
                Live::Chat {
                    room,
                    news: news.clone(),
                },
            );
        }
    }

    /// The connections of members whose handle `text` mentions as `@username`
    /// (any case, not part of a longer word), other than `except`.
    pub fn mentioned(&self, text: &str, except: u32) -> Vec<u32> {
        let lower = text.to_lowercase();
        self.online
            .connections()
            .iter()
            .filter(|(n, e)| **n != except && !e.guest && mentions(&lower, &e.username.to_lowercase()))
            .map(|(n, _)| *n)
            .collect()
    }

    /// A new page number.
    pub fn next_page(&self) -> u64 {
        self.pages.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Tells the member on `connection`; whether anyone is there.
    pub fn post(&self, connection: u32, l: Live) -> bool {
        let mailbox = self
            .online
            .connections()
            .get(&connection)
            .map(|e| e.mailbox.clone());
        mailbox.map(|m| m.post(l)).is_some()
    }

    /// Tells every session of one account (`None`: everyone on); how many.
    pub fn post_user(&self, user: Option<i64>, l: &Live) -> usize {
        let boxes: Vec<Arc<Mailbox>> = self
            .online
            .connections()
            .values()
            .filter(|e| user.is_none_or(|u| e.user == u && !e.guest))
            .map(|e| e.mailbox.clone())
            .collect();
        for m in &boxes {
            m.post(l.clone());
        }
        boxes.len()
    }

    /// Delivers broadcasts written since the last look. The first look
    /// only notes where the record stands: old broadcasts are not shown
    /// again when the server starts.
    pub async fn deliver_broadcasts(&self) {
        let seen = *self.broadcasts.lock().unwrap_or_else(|e| e.into_inner());
        let Some(after) = seen else {
            match self.store.last_broadcast().await {
                Ok(n) => *self.broadcasts.lock().unwrap_or_else(|e| e.into_inner()) = Some(n),
                Err(e) => warn!("reading broadcasts: {e}"),
            }
            return;
        };
        match self.store.broadcasts_after(after).await {
            Ok(list) => {
                for b in list {
                    let notice = Notice::new(thea_proto::live::NoticeKind::Broadcast, b.text);
                    let n = self.post_user(b.to_user_id, &Live::Notice(notice));
                    info!(broadcast = b.id, visitors = n, "broadcast delivered");
                    *self.broadcasts.lock().unwrap_or_else(|e| e.into_inner()) = Some(b.id);
                }
            }
            Err(e) => warn!("reading broadcasts: {e}"),
        }
    }

    pub fn online_count(&self) -> usize {
        self.online.connections().len()
    }

    /// The who's-online list, by connection, as the member on `you` sees it.
    pub fn who(&self, you: Option<u32>) -> Vec<OnlineVisitor> {
        self.online
            .connections()
            .iter()
            .map(|(connection, e)| OnlineVisitor {
                connection: *connection,
                username: e.username.clone(),
                doing: e.doing.clone(),
                minutes_on: (e.since.elapsed().as_secs() / 60).min(u64::from(u32::MAX)) as u32,
                busy: e.busy,
                you: Some(*connection) == you,
            })
            .collect()
    }

    /// The who's-online list as an admin sees it (plan-m6.md 6.4).
    pub fn admin_who(&self, you: Option<u32>) -> Vec<thea_proto::admin::ConnectionLine> {
        self.online
            .connections()
            .iter()
            .map(|(connection, e)| thea_proto::admin::ConnectionLine {
                connection: *connection,
                username: e.username.clone(),
                guest: e.guest,
                address: e.address.clone(),
                screen: e.screen.clone(),
                doing: e.doing.clone(),
                minutes_on: (e.since.elapsed().as_secs() / 60).min(u64::from(u32::MAX)) as u32,
                minutes_left: e.left,
                busy: e.busy,
                you: Some(*connection) == you,
            })
            .collect()
    }

    /// Fires whenever someone comes, goes, or opens or closes a window.
    pub fn who_changed(&self) -> watch::Receiver<u64> {
        self.online.changed.subscribe()
    }

    fn parked(&self) -> MutexGuard<'_, Parked> {
        self.parked.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Keeps a session whose connection dropped, for [`RESUME_WINDOW`].
    pub fn park(&self, session: Session) {
        if let Some(h) = session.resume_hash {
            info!(address = %session.visitor.address, "connection lost; session kept for a minute");
            self.parked()
                .insert(h, (Instant::now() + RESUME_WINDOW, Box::new(session)));
        }
    }

    /// The parked session a resume token belongs to, if it is still waiting.
    /// The token works once.
    pub fn unpark(&self, token: &str) -> Option<Session> {
        let h = *blake3::hash(token.as_bytes()).as_bytes();
        let (until, s) = self.parked().remove(&h)?;
        (until > Instant::now()).then_some(*s)
    }

    /// Drops parked sessions whose minute is up.
    pub fn sweep(&self) {
        self.sweep_at(Instant::now());
    }

    /// [`Board::sweep`] as if it were `now`: tests look past the minute.
    pub fn sweep_at(&self, now: Instant) {
        self.parked().retain(|_, (until, s)| {
            let keep = *until > now;
            if !keep {
                if let Some(e) = s.activity(
                    crate::activity::Kind::LostConnection,
                    "the line dropped and they did not come back",
                ) {
                    crate::activity::log_later(self.store.clone(), e);
                }
                info!(
                    address = %s.visitor.address,
                    user = s.user().map_or("-", |u| u.username.as_str()),
                    "session ended: member did not come back"
                );
            }
            keep
        });
    }

    /// Checks every screen against the board and logs what is wrong, so
    /// a broken screen shows in the log before a member meets it.
    pub(crate) async fn check_screens(self: Arc<Board>) {
        let known = crate::screen_check::Known::read(&self.store, &self.config).await;
        // A folder of its own: the board's cache is what members are
        // served from, and stays as the board loads it.
        let folder = Folder::new(self.screens.root());
        let Ok(checked) =
            tokio::task::spawn_blocking(move || crate::screen_check::check_all(&folder, known.as_ref()))
                .await
        else {
            return;
        };
        for c in checked {
            for p in &c.problems {
                warn!(screen = %c.name, "screen problem: {p}");
            }
        }
    }

    /// Watches the screen folder and bumps [`Board::reload`] on a change.
    pub async fn watch_screens(self: Arc<Board>) {
        let fingerprint = |b: &Arc<Board>| {
            let b = b.clone();
            tokio::task::spawn_blocking(move || b.screens.fingerprint())
        };
        let mut last = fingerprint(&self).await.ok();
        self.clone().check_screens().await;
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        // A board that starts is the version installed: nothing waits.
        if let Err(e) = self.store.set_setting(crate::update::WAITING, "null").await {
            warn!("clearing the update notice: {e}");
        }
        let mut seconds: u64 = 0;
        loop {
            tick.tick().await;
            seconds += 1;
            // Once a minute: has an update replaced the program file?
            if seconds.is_multiple_of(60)
                && self.update_waiting().is_none()
                && let Ok(Some(version)) = tokio::task::spawn_blocking(crate::update::waiting).await
            {
                self.note_update(version).await;
            }
            self.sweep();
            self.refresh_access().await;
            self.deliver_broadcasts().await;
            match self.store.accounts_version().await {
                Ok(v) => {
                    self.accounts.send_if_modified(|old| {
                        let changed = *old != v;
                        *old = v;
                        changed
                    });
                }
                Err(e) => warn!("reading the accounts version: {e}"),
            }
            match self.store.last_activity_id().await {
                Ok(id) => {
                    self.activity.send_if_modified(|old| {
                        let changed = *old != id;
                        *old = id;
                        changed
                    });
                }
                Err(e) => warn!("reading the activity log: {e}"),
            }
            let now = fingerprint(&self).await.ok();
            if now != last {
                last = now;
                info!("screens changed: reloading");
                self.screens.forget();
                self.reload.send_modify(|g| *g += 1);
                self.clone().check_screens().await;
            }
            if self.reload.is_closed() && Arc::strong_count(&self) == 1 {
                warn!("board dropped; screen watcher stops");
                return;
            }
        }
    }
}

/// Whether a connection from `address` (an IP address) may stay once the
/// board takes only local connections. An address that doesn't parse stays.
fn may_stay(address: &str) -> bool {
    address
        .parse::<std::net::IpAddr>()
        .map_or(true, crate::access::is_local)
}

/// What a member from outside is told when local-only goes on.
fn local_only_kick() -> Live {
    Live::Kicked {
        by: "the access setting".to_string(),
        reason: "the board now takes connections only from its own network".to_string(),
    }
}

pub fn access_words(local_only: bool) -> &'static str {
    if local_only {
        "access: local network only"
    } else {
        "access: open to the internet"
    }
}

/// Whether lower-cased `text` has `@username` not followed by a letter or digit.
fn mentions(text: &str, username: &str) -> bool {
    let at = format!("@{username}");
    text.match_indices(&at).any(|(i, m)| {
        text[i + m.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

#[cfg(test)]
mod tests {
    use super::mentions;

    #[test]
    fn mentions_need_the_whole_username() {
        assert!(mentions("hi @pat!", "pat"));
        assert!(mentions("@night owl, hello", "night owl"));
        assert!(!mentions("hi @patrick", "pat"));
        assert!(!mentions("hi pat", "pat"));
    }
}
