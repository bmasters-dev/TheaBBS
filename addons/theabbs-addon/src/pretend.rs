//! The pretend board: an add-on's tests run it on the computer, in plain
//! `cargo test`, with no board and no WebAssembly. Built for the
//! computer, every call the add-on makes ([`log`](crate::log),
//! [`storage`](crate::storage), [`ui`](crate::ui) and the rest) reaches
//! an in-memory board that the test drives and inspects:
//!
//! ```ignore
//! use theabbs_addon::pretend::Board;
//!
//! #[test]
//! fn says_hello() {
//!     let mut board = Board::<Hello>::start(&[("greeting", "Howdy")]).expect("starts");
//!     let bob = board.member("Bob");
//!     let visit = board.visit(&bob);
//!     board.open(&visit, "").expect("opens");
//!     assert!(board.screen(&visit).expect("drawn").contains("Howdy, Bob!"));
//!     board.click(&visit, "again");
//!     assert_eq!(board.sounds(&visit), ["sound/bell.ogg"]);
//! }
//! ```
//!
//! It keeps the board's rules where they matter to an add-on: a window
//! must be open to be drawn in, pictures and sounds must be in the
//! add-on's `img/` and `sound/` folders, notes have the board's limits, and
//! credits cannot go below zero. It is close to a board, not one: try the
//! add-on on a real board too (`guides/addons.md`).
//!
//! Each test thread has a board of its own, so tests run side by side.

use crate::{Addon, Member, Session, Visitor};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// A letter the add-on sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    pub to: Member,
    pub subject: String,
    pub body: String,
}

/// A notice the add-on popped up: to a visitor, a member, or everyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Visitor(Session, String),
    Member(Member, String),
    Everyone(String),
}

/// What the board holds, for the thread's test.
#[derive(Debug, Default)]
struct World {
    now: i64,
    zone: String,
    members: Vec<Member>,
    flags: BTreeSet<(i64, String)>,
    credits: BTreeMap<i64, i64>,
    notes: BTreeMap<(Option<i64>, String), String>,
    log: Vec<String>,
    activity: Vec<String>,
    letters: Vec<Letter>,
    notices: Vec<Notice>,
    /// Sessions with the window open, and what each shows.
    windows: BTreeMap<Session, Option<String>>,
    sounds: BTreeMap<Session, Vec<String>>,
    went: BTreeMap<Session, String>,
    /// The add-on's pictures and sounds, from its folder.
    files: BTreeSet<String>,
    sessions: Session,
}

thread_local! {
    static WORLD: RefCell<World> = RefCell::new(World::default());
}

fn world<R>(f: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with(|w| f(&mut w.borrow_mut()))
}

/// The pretend board's side of the calls in [`crate::board`].
#[doc(hidden)]
pub mod sys {
    use super::{Letter, Notice, world};
    use crate::{Member, Session};

    pub(crate) fn log_info(text: &str) {
        world(|w| w.log.push(format!("info: {text}")));
    }
    pub(crate) fn log_warn(text: &str) {
        world(|w| w.log.push(format!("warn: {text}")));
    }
    pub(crate) fn log_activity(text: &str) {
        world(|w| w.activity.push(text.to_string()));
    }
    pub(crate) fn clock_now() -> i64 {
        world(|w| w.now)
    }
    pub(crate) fn clock_zone() -> String {
        world(|w| w.zone.clone())
    }
    pub(crate) fn storage_get(member: Option<i64>, key: &str) -> Option<String> {
        world(|w| w.notes.get(&(member, key.to_string())).cloned())
    }
    pub(crate) fn storage_set(member: Option<i64>, key: &str, value: &str) -> Result<(), String> {
        if key.is_empty() || key.len() > 200 {
            return Err("a key is 1 to 200 bytes".into());
        }
        if value.len() > 64 * 1024 {
            return Err("a value is at most 64 KB".into());
        }
        world(|w| {
            let total: usize = w
                .notes
                .iter()
                .filter(|((m, k), _)| !(*m == member && k == key))
                .map(|((_, k), v)| k.len() + v.len())
                .sum();
            if total + key.len() + value.len() > 16 << 20 {
                return Err("the add-on's notes would come to more than 16 MB".into());
            }
            w.notes.insert((member, key.to_string()), value.to_string());
            Ok(())
        })
    }
    pub(crate) fn storage_delete(member: Option<i64>, key: &str) {
        world(|w| w.notes.remove(&(member, key.to_string())));
    }
    pub(crate) fn storage_keys(prefix: &str) -> Vec<String> {
        world(|w| {
            w.notes
                .keys()
                .filter(|(m, k)| m.is_none() && k.starts_with(prefix))
                .map(|(_, k)| k.clone())
                .collect()
        })
    }
    pub(crate) fn ui_show(session: Session, screen: &str) -> Result<(), String> {
        world(|w| {
            if !w.windows.contains_key(&session) {
                return Err(format!("session {session} has no window of this add-on open"));
            }
            if !screen.starts_with("Screen(") {
                return Err("that is not a screen: it starts Screen(format: 1, ...)".into());
            }
            for src in pictures(screen) {
                if !w.files.contains(&src) {
                    return Err(format!("{src:?} is not in the add-on's img folder"));
                }
            }
            w.windows.insert(session, Some(screen.to_string()));
            Ok(())
        })
    }
    pub(crate) fn ui_play_sound(session: Session, name: &str) -> Result<(), String> {
        world(|w| {
            if !(name.starts_with("sound/") && w.files.contains(name)) {
                return Err(format!(
                    "{name:?} is not one of the add-on's sounds, named like \"sound/deal.ogg\""
                ));
            }
            if !w.windows.contains_key(&session) {
                return Err(format!("session {session} has no window of this add-on open"));
            }
            w.sounds.entry(session).or_default().push(name.to_string());
            Ok(())
        })
    }
    pub(crate) fn ui_close(session: Session) {
        world(|w| w.windows.remove(&session));
    }
    pub(crate) fn member_by_id(id: i64) -> Option<Member> {
        world(|w| w.members.iter().find(|m| m.id == id).cloned())
    }
    pub(crate) fn member_by_username(username: &str) -> Option<Member> {
        world(|w| {
            w.members
                .iter()
                .find(|m| m.username.eq_ignore_ascii_case(username))
                .cloned()
        })
    }
    fn known(w: &super::World, m: i64) -> Result<(), String> {
        if w.members.iter().any(|x| x.id == m) {
            Ok(())
        } else {
            Err(format!("there is no member #{m}"))
        }
    }
    pub(crate) fn flag_has(m: i64, flag: &str) -> bool {
        world(|w| w.flags.contains(&(m, flag.to_string())))
    }
    pub(crate) fn flag_set(m: i64, flag: &str, on: bool) -> Result<(), String> {
        world(|w| {
            known(w, m)?;
            if on {
                w.flags.insert((m, flag.to_string()));
            } else {
                w.flags.remove(&(m, flag.to_string()));
            }
            Ok(())
        })
    }
    pub(crate) fn credits_balance(m: i64) -> i64 {
        world(|w| w.credits.get(&m).copied().unwrap_or(0))
    }
    pub(crate) fn credits_give(m: i64, amount: i64, reason: &str) -> Result<i64, String> {
        world(|w| {
            known(w, m)?;
            if reason.trim().is_empty() {
                return Err("credits need a reason".into());
            }
            let balance = w.credits.entry(m).or_insert(0);
            let new = balance.checked_add(amount).ok_or("too many credits")?;
            if new < 0 {
                return Err(format!("only {balance} credits to take from"));
            }
            *balance = new;
            Ok(new)
        })
    }
    pub(crate) fn mail_send(m: i64, subject: &str, body: &str) -> Result<(), String> {
        world(|w| {
            known(w, m)?;
            let to = w.members.iter().find(|x| x.id == m).cloned().ok_or("no member")?;
            w.letters.push(Letter {
                to,
                subject: subject.into(),
                body: body.into(),
            });
            Ok(())
        })
    }
    pub(crate) fn notify_visitor(session: Session, text: &str) {
        world(|w| w.notices.push(Notice::Visitor(session, text.into())));
    }
    pub(crate) fn notify_member(m: i64, text: &str) {
        world(|w| {
            if let Some(to) = w.members.iter().find(|x| x.id == m).cloned() {
                w.notices.push(Notice::Member(to, text.into()));
            }
        });
    }
    pub(crate) fn notify_everyone(text: &str) {
        world(|w| w.notices.push(Notice::Everyone(text.into())));
    }
    pub(crate) fn screens_goto(session: Session, screen: &str) -> Result<(), String> {
        world(|w| {
            w.went.insert(session, screen.to_string());
            Ok(())
        })
    }

    /// The add-on's pictures a screen names: every `"img/..."` string.
    fn pictures(screen: &str) -> Vec<String> {
        screen
            .match_indices("\"img/")
            .filter_map(|(at, _)| {
                let rest = &screen[at + 1..];
                rest.find('"').map(|end| rest[..end].to_string())
            })
            .collect()
    }
}

/// The add-on's pictures and sounds: the files in `img/` and `sound/`
/// beside its `Cargo.toml`.
fn files() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") else {
        return found;
    };
    fn walk(dir: PathBuf, name: String, found: &mut BTreeSet<String>) {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let inner = format!("{name}/{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(e.path(), inner, found);
            } else {
                found.insert(inner);
            }
        }
    }
    for folder in ["img", "sound"] {
        walk(PathBuf::from(&dir).join(folder), folder.to_string(), &mut found);
    }
    found
}

/// A pretend board running one add-on. Make one per test.
pub struct Board<A: Addon> {
    addon: A,
}

impl<A: Addon> Board<A> {
    /// A fresh board, its clock at 2026-01-01 00:00 UTC in "America/Denver",
    /// with the add-on started with these settings.
    pub fn start(settings: &[(&str, &str)]) -> Result<Board<A>, String> {
        WORLD.with(|w| {
            *w.borrow_mut() = World {
                now: 1_767_225_600,
                zone: "America/Denver".into(),
                files: files(),
                ..World::default()
            }
        });
        let settings = settings.iter().map(|(k, v)| (*k, *v)).collect();
        Ok(Board {
            addon: A::init(&settings)?,
        })
    }

    /// The add-on itself, to look at what it keeps.
    pub fn addon(&mut self) -> &mut A {
        &mut self.addon
    }

    /// Stops the add-on, as the board does before replacing it.
    pub fn stop(mut self) {
        self.addon.shutdown();
    }

    // ---- The board's members and the time ----

    /// A new member.
    pub fn member(&mut self, username: &str) -> Member {
        self.new_member(username, false)
    }

    /// A new member with the admin's powers.
    pub fn admin(&mut self, username: &str) -> Member {
        self.new_member(username, true)
    }

    fn new_member(&mut self, username: &str, admin: bool) -> Member {
        world(|w| {
            let m = Member {
                id: w.members.len() as i64 + 1,
                username: username.into(),
                admin,
            };
            w.members.push(m.clone());
            m
        })
    }

    /// A visit by a member: a new session.
    pub fn visit(&mut self, member: &Member) -> Visitor {
        self.new_visit(Some(member.clone()))
    }

    /// A visit by a guest.
    pub fn guest(&mut self) -> Visitor {
        self.new_visit(None)
    }

    fn new_visit(&mut self, member: Option<Member>) -> Visitor {
        world(|w| {
            w.sessions += 1;
            Visitor {
                session: w.sessions,
                member,
            }
        })
    }

    /// Seconds since 1970 on the board's clock.
    pub fn now(&self) -> i64 {
        world(|w| w.now)
    }

    /// Sets the board's clock.
    pub fn set_now(&mut self, now: i64) {
        world(|w| w.now = now);
    }

    /// Gives a member credits, as the admin would.
    pub fn set_credits(&mut self, member: &Member, balance: i64) {
        world(|w| w.credits.insert(member.id, balance));
    }

    /// Sets or clears a member's flag, as the admin would.
    pub fn set_flag(&mut self, member: &Member, flag: &str, on: bool) {
        world(|w| {
            if on {
                w.flags.insert((member.id, flag.into()));
            } else {
                w.flags.remove(&(member.id, flag.to_string()));
            }
        });
    }

    // ---- What the board saw ----

    /// What the visitor's window shows: the screen as the add-on sent
    /// it, or `None` while nothing is drawn or the window is closed.
    pub fn screen(&self, visitor: &Visitor) -> Option<String> {
        world(|w| w.windows.get(&visitor.session).cloned().flatten())
    }

    /// Whether the visitor's window is open.
    pub fn is_open(&self, visitor: &Visitor) -> bool {
        world(|w| w.windows.contains_key(&visitor.session))
    }

    /// The sounds played for the visitor so far, in order.
    pub fn sounds(&self, visitor: &Visitor) -> Vec<String> {
        world(|w| w.sounds.get(&visitor.session).cloned().unwrap_or_default())
    }

    /// The screen the add-on sent the visitor to, if any.
    pub fn went_to(&self, visitor: &Visitor) -> Option<String> {
        world(|w| w.went.get(&visitor.session).cloned())
    }

    pub fn credits(&self, member: &Member) -> i64 {
        world(|w| w.credits.get(&member.id).copied().unwrap_or(0))
    }

    pub fn has_flag(&self, member: &Member, flag: &str) -> bool {
        world(|w| w.flags.contains(&(member.id, flag.to_string())))
    }

    /// The letters sent, in order.
    pub fn letters(&self) -> Vec<Letter> {
        world(|w| w.letters.clone())
    }

    /// The notices popped up, in order.
    pub fn notices(&self) -> Vec<Notice> {
        world(|w| w.notices.clone())
    }

    /// The server log's lines, `info: ...` and `warn: ...`.
    pub fn log(&self) -> Vec<String> {
        world(|w| w.log.clone())
    }

    /// The activity log's lines.
    pub fn activity(&self) -> Vec<String> {
        world(|w| w.activity.clone())
    }

    /// The board's note under `key`, as the add-on kept it (JSON).
    pub fn note(&self, key: &str) -> Option<String> {
        world(|w| w.notes.get(&(None, key.to_string())).cloned())
    }

    /// A member's note under `key`.
    pub fn member_note(&self, member: &Member, key: &str) -> Option<String> {
        world(|w| w.notes.get(&(Some(member.id), key.to_string())).cloned())
    }
}

#[cfg(feature = "window")]
impl<A: Addon> Board<A> {
    /// The visitor opens the add-on's window, `Plugin(name, args)`. An
    /// error closes it again, as on the board.
    pub fn open(&mut self, visitor: &Visitor, args: &str) -> Result<(), String> {
        world(|w| w.windows.insert(visitor.session, None));
        let r = self.addon.open(visitor, args);
        if r.is_err() {
            world(|w| w.windows.remove(&visitor.session));
        }
        r
    }

    /// The visitor clicks a button with `Callback(name)`. Its window must
    /// be open, and show a button with that callback.
    pub fn click(&mut self, visitor: &Visitor, name: &str) {
        let screen = self.screen(visitor).unwrap_or_default();
        assert!(
            screen.contains(&format!("Callback({})", crate::screen::quote(name))),
            "the window shows no button with Callback({name:?}): {screen}"
        );
        self.addon
            .input(visitor.session, crate::Input::Click(name.into()));
    }

    /// The visitor presses a key in the window.
    pub fn key(&mut self, visitor: &Visitor, key: &str) {
        assert!(
            self.is_open(visitor),
            "no window open for session {}",
            visitor.session
        );
        self.addon.input(visitor.session, crate::Input::Key(key.into()));
    }

    /// The visitor closes the window (or leaves the board).
    pub fn close(&mut self, visitor: &Visitor) {
        world(|w| w.windows.remove(&visitor.session));
        self.addon.close(visitor.session);
    }

    /// Lets `seconds` pass: the clock moves on, and while any window is
    /// open the add-on's `tick` comes once a second.
    pub fn wait(&mut self, seconds: u32) {
        for _ in 0..seconds {
            let (now, open) = world(|w| {
                w.now += 1;
                (w.now, !w.windows.is_empty())
            });
            if open {
                self.addon.tick(now);
            }
        }
    }
}

#[cfg(not(feature = "window"))]
impl<A: Addon> Board<A> {
    /// Lets `seconds` pass on the board's clock.
    pub fn wait(&mut self, seconds: u32) {
        world(|w| w.now += i64::from(seconds));
    }
}

#[cfg(feature = "values")]
impl<A: Addon> Board<A> {
    /// A screen asks for `{name.value}`.
    pub fn value(&mut self, visitor: &Visitor, name: &str) -> Option<crate::Value> {
        self.addon.value(visitor, name)
    }

    /// A screen calls `name.f(args)`.
    pub fn call(
        &mut self,
        visitor: &Visitor,
        name: &str,
        args: &[crate::Value],
    ) -> Result<crate::Value, String> {
        self.addon.call(visitor, name, args)
    }
}

#[cfg(feature = "generator")]
impl<A: Addon> Board<A> {
    /// A board's screen asks for `Generated(plugin, args)`: the items, as
    /// the screen format writes a list.
    pub fn generate(&mut self, visitor: &Visitor, args: &str) -> Result<String, String> {
        self.addon.generate(visitor, args).map(|i| i.to_string())
    }
}

#[cfg(feature = "form-handler")]
impl<A: Addon> Board<A> {
    /// The visitor sends a form to the add-on.
    pub fn submit(&mut self, visitor: &Visitor, fields: &[(&str, &str)]) -> Result<crate::Reply, String> {
        let fields = fields.iter().map(|(k, v)| (*k, *v)).collect();
        self.addon.submit(visitor, &fields)
    }
}

#[cfg(feature = "events")]
impl<A: Addon> Board<A> {
    /// Something happens on the board.
    pub fn event(&mut self, event: crate::Event) {
        self.addon.event(event);
    }
}

#[cfg(feature = "scheduled")]
impl<A: Addon> Board<A> {
    /// A job of the add-on's comes due.
    pub fn job(&mut self, job: &str) -> Result<String, String> {
        self.addon.job(job)
    }
}
