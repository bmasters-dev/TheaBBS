//! Loading and running add-ons (`addons.md` §2, §4): WebAssembly
//! components run by Wasmtime (D-23), each call limited in memory and in
//! fuel, so a runaway loop stops instead of stalling the board.
//!
//! An add-on is loaded only if every interface it imports is a capability
//! the admin granted (and its manifest names), so no call is refused at
//! run time. WASI is there because Rust's standard library needs it, but
//! with nothing behind it: no files, no network, no environment, no
//! arguments, and output that goes nowhere.

use crate::capability::Capability;
use crate::files::Files;
use crate::manifest::Manifest;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use wasmtime::component::{Component, HasSelf, InstancePre, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

#[allow(missing_debug_implementations, clippy::all)]
mod bindings {
    wasmtime::component::bindgen!({ path: "../../addons/theabbs-addon/wit", world: "board" });
}

use bindings::exports::theabbs::addon as ex;
use bindings::theabbs::addon as ab;

/// Memory an add-on may use, at most.
pub const MEMORY: usize = 64 << 20;
/// Fuel for one call: roughly a few hundred milliseconds of work.
pub const FUEL: u64 = 2_000_000_000;

/// Why an add-on could not be loaded or run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Manifest(String),
    #[error("it asks for {}, which the admin has not granted", list(.0))]
    NotGranted(Vec<Capability>),
    #[error(
        "it uses {}, which its addon.toml does not ask for (add it to capabilities there)",
        list(.0)
    )]
    NotAsked(Vec<Capability>),
    #[error("it needs {0}, which TheaBBS does not offer")]
    Unknown(String),
    #[error("it could not be loaded: {0}")]
    Load(String),
    #[error("it does not have a {0}")]
    NoHook(&'static str),
    #[error("it ran too long and was stopped")]
    TooLong,
    #[error("it used more memory than add-ons may (64 MB) and was stopped")]
    TooBig,
    #[error("it stopped: {0}")]
    Stopped(String),
    #[error("it stopped earlier ({0}) and waits to be started again")]
    Broken(String),
    /// What the add-on itself said went wrong.
    #[error("{0}")]
    Said(String),
}

fn list(caps: &[Capability]) -> String {
    caps.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ")
}

/// A member, as add-ons see them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: i64,
    pub username: String,
    pub admin: bool,
}

/// Who is asking: a visit to the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visitor {
    pub session: u64,
    pub member: Option<Member>,
}

/// What a visitor did in an add-on's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Callback(String),
    Key(String),
}

/// A value in a screen's expressions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Number(i64),
    YesNo(bool),
}

/// What a form handler says to do after a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Goto(String),
    Say(String),
}

/// Something that happened on the board, for add-ons with `events`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    SignIn(Member),
    SignOut(Member),
    Joined(Member),
    /// A flag set (true) or cleared.
    Flag(Member, String, bool),
    /// Credits given (or taken, below zero), and the new balance.
    Credits(Member, i64, i64),
    /// A file uploaded: the library and the file's name.
    Upload(Member, String, String),
    /// A file downloaded: its name.
    Download(Member, String),
    /// A forum message: the forum and the topic.
    Post(Member, String, String),
    /// A member got a letter (nothing about it is told).
    Mail(Member),
    /// A member said something in a chat room (not what).
    Chat(Member, String),
}

/// What an add-on asked the board to do for members; the board does it
/// after the call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// Show this screen (RON, checked) in a member's window.
    Show {
        session: u64,
        screen: String,
    },
    Close {
        session: u64,
    },
    /// Play one of its sounds (`sound/deal.ogg`, checked) for a member
    /// whose window is open.
    PlaySound {
        session: u64,
        name: String,
    },
    Goto {
        session: u64,
        screen: String,
    },
    NotifyVisitor {
        session: u64,
        text: String,
    },
    NotifyMember {
        member: i64,
        text: String,
    },
    NotifyEveryone {
        text: String,
    },
}

/// The hooks an add-on can have, beyond `lifecycle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Hook {
    Window,
    Values,
    Generator,
    FormHandler,
    Events,
    Scheduled,
}

impl Hook {
    pub fn words(self) -> &'static str {
        match self {
            Hook::Window => "a window",
            Hook::Values => "values for screens",
            Hook::Generator => "items for screens",
            Hook::FormHandler => "a form handler",
            Hook::Events => "events",
            Hook::Scheduled => "scheduled jobs",
        }
    }
}

/// How bad a log line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
}

/// The board's side of the capabilities. Each add-on instance has its
/// own; what is not offered says so (or finds nothing).
pub trait Services: Send {
    fn log(&mut self, level: Level, text: &str);
    fn activity(&mut self, _text: &str) {}
    fn now(&self) -> i64;
    fn zone(&self) -> String {
        "UTC".into()
    }
    /// The add-on's own notes: the board's (`member` none) or a member's.
    fn get(&mut self, member: Option<i64>, key: &str) -> Option<String>;
    /// Keeps a note; says why not (too big, or the add-on's notes full).
    fn set(&mut self, member: Option<i64>, key: &str, value: &str) -> Result<(), String>;
    fn delete(&mut self, member: Option<i64>, key: &str);
    /// The board's keys starting with `prefix`, in order.
    fn keys(&mut self, prefix: &str) -> Vec<String>;
    fn member(&mut self, _id: i64) -> Option<Member> {
        None
    }
    /// Whether that member has the add-on's window open.
    fn window_open(&mut self, _session: u64) -> bool {
        true
    }
    fn by_username(&mut self, _username: &str) -> Option<Member> {
        None
    }
    fn has_flag(&mut self, _member: i64, _flag: &str) -> bool {
        false
    }
    fn set_flag(&mut self, _member: i64, _flag: &str, _on: bool) -> Result<(), String> {
        Err("flags are not offered here".into())
    }
    fn balance(&mut self, _member: i64) -> i64 {
        0
    }
    fn give(&mut self, _member: i64, _amount: i64, _reason: &str) -> Result<i64, String> {
        Err("credits are not offered here".into())
    }
    fn mail(&mut self, _member: i64, _subject: &str, _body: &str) -> Result<(), String> {
        Err("mail is not offered here".into())
    }
}

/// What a running add-on's store holds.
struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
    services: Box<dyn Services>,
    out: Vec<Out>,
    /// Granted `screens.navigate`: its buttons may go to screens.
    navigate: bool,
    /// Its pictures and sounds.
    files: Arc<Files>,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

/// Runs add-ons: one per board.
#[derive(Clone)]
pub struct Host {
    engine: Engine,
    fuel: u64,
    /// Add-ons compiled, by their file's hash: a restart (after a runaway
    /// was stopped, every 30 seconds if it keeps running away) reuses the
    /// code instead of compiling it again, which left memory behind each
    /// time (#146, S26).
    compiled: Arc<Mutex<HashMap<[u8; 32], Component>>>,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host").field("fuel", &self.fuel).finish()
    }
}

/// An add-on compiled and checked, ready to start.
pub struct Loaded {
    pub manifest: Manifest,
    /// Its pictures and sounds (`img/`, `sound/`).
    pub files: Arc<Files>,
    /// The capabilities it uses, beyond those every add-on has.
    pub uses: Vec<Capability>,
    pub hooks: Vec<Hook>,
    pre: InstancePre<State>,
    indices: Indices,
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Loaded")
            .field("manifest", &self.manifest)
            .field("uses", &self.uses)
            .field("hooks", &self.hooks)
            .finish()
    }
}

struct Indices {
    lifecycle: ex::lifecycle::GuestIndices,
    window: Option<ex::window::GuestIndices>,
    values: Option<ex::values::GuestIndices>,
    generator: Option<ex::generator::GuestIndices>,
    form_handler: Option<ex::form_handler::GuestIndices>,
    events: Option<ex::events::GuestIndices>,
    scheduled: Option<ex::scheduled::GuestIndices>,
}

struct Exports {
    lifecycle: ex::lifecycle::Guest,
    window: Option<ex::window::Guest>,
    values: Option<ex::values::Guest>,
    generator: Option<ex::generator::Guest>,
    form_handler: Option<ex::form_handler::Guest>,
    events: Option<ex::events::Guest>,
    scheduled: Option<ex::scheduled::Guest>,
}

fn load_err(e: impl std::fmt::Display) -> Error {
    Error::Load(e.to_string())
}

impl Host {
    pub fn new() -> Result<Host, Error> {
        Host::with_fuel(FUEL)
    }

    /// With this much fuel for each call (tests use little).
    pub fn with_fuel(fuel: u64) -> Result<Host, Error> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(load_err)?;
        Ok(Host {
            engine,
            fuel,
            compiled: Arc::default(),
        })
    }

    /// The component in `bytes`, compiled once per content: an add-on
    /// replaced by another version is compiled anew, and the old code goes
    /// when nothing uses it.
    fn compile(&self, bytes: &[u8]) -> Result<Component, Error> {
        let key = *blake3::hash(bytes).as_bytes();
        let mut compiled = self
            .compiled
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(c) = compiled.get(&key) {
            return Ok(c.clone());
        }
        let component = Component::new(&self.engine, bytes).map_err(load_err)?;
        // Keep only what's in use: a few add-ons, a version or two each.
        if compiled.len() >= 32 {
            compiled.clear();
        }
        compiled.insert(key, component.clone());
        Ok(component)
    }

    /// Reads, compiles and checks the add-on in `dir`, with the
    /// capabilities the admin `granted`.
    pub fn load(&self, dir: &Path, granted: &[Capability]) -> Result<Loaded, Error> {
        let manifest = Manifest::load(dir).map_err(Error::Manifest)?;
        let file = dir.join(&manifest.wasm);
        let bytes = std::fs::read(&file).map_err(|e| Error::Load(format!("{}: {e}", file.display())))?;
        let component = self.compile(&bytes)?;
        let files = Arc::new(Files::load(dir).map_err(Error::Load)?);

        let mut uses = Vec::new();
        for (name, _) in component.component_type().imports(&self.engine) {
            let types = name
                .strip_prefix(crate::PACKAGE)
                .and_then(|r| r.strip_prefix("/types@"))
                .is_some_and(crate::capability::known_version);
            if name.starts_with("wasi:") || types {
                continue;
            }
            match Capability::of_import(name) {
                Some(c) if c.always() => {}
                Some(c) => {
                    if !uses.contains(&c) {
                        uses.push(c);
                    }
                }
                None => return Err(Error::Unknown(name.to_string())),
            }
        }
        uses.sort();
        let not_asked: Vec<_> = uses
            .iter()
            .copied()
            .filter(|c| !manifest.capabilities.contains(c))
            .collect();
        if !not_asked.is_empty() {
            return Err(Error::NotAsked(not_asked));
        }
        // Granting is all or nothing: what the manifest asks for, used yet
        // or not, so a new version asking more waits for the admin.
        let not_granted: Vec<_> = manifest
            .capabilities
            .iter()
            .copied()
            .filter(|c| !granted.contains(c))
            .collect();
        if !not_granted.is_empty() {
            return Err(Error::NotGranted(not_granted));
        }

        let linker = self.linker(&uses).map_err(load_err)?;
        let pre = linker.instantiate_pre(&component).map_err(load_err)?;
        let lifecycle = ex::lifecycle::GuestIndices::new(&pre).map_err(|_| Error::NoHook("lifecycle"))?;
        let indices = Indices {
            lifecycle,
            window: ex::window::GuestIndices::new(&pre).ok(),
            values: ex::values::GuestIndices::new(&pre).ok(),
            generator: ex::generator::GuestIndices::new(&pre).ok(),
            form_handler: ex::form_handler::GuestIndices::new(&pre).ok(),
            events: ex::events::GuestIndices::new(&pre).ok(),
            scheduled: ex::scheduled::GuestIndices::new(&pre).ok(),
        };
        let mut hooks = Vec::new();
        for (has, hook) in [
            (indices.window.is_some(), Hook::Window),
            (indices.values.is_some(), Hook::Values),
            (indices.generator.is_some(), Hook::Generator),
            (indices.form_handler.is_some(), Hook::FormHandler),
            (indices.events.is_some(), Hook::Events),
            (indices.scheduled.is_some(), Hook::Scheduled),
        ] {
            if has {
                hooks.push(hook);
            }
        }
        if !hooks.contains(&Hook::Values) && !(manifest.values.is_empty() && manifest.functions.is_empty()) {
            return Err(Error::Manifest(
                "it declares values or functions but does not give them (no values hook)".into(),
            ));
        }
        if !hooks.contains(&Hook::Scheduled) && !manifest.jobs.is_empty() {
            return Err(Error::Manifest(
                "it declares jobs but cannot run them (no scheduled hook)".into(),
            ));
        }
        if hooks.contains(&Hook::Events) && !manifest.capabilities.contains(&Capability::Events) {
            return Err(Error::NotAsked(vec![Capability::Events]));
        }
        if hooks.contains(&Hook::Window) && !uses.contains(&Capability::Ui) {
            return Err(Error::Manifest(
                "it has a window but does not draw in it (ui)".into(),
            ));
        }
        Ok(Loaded {
            manifest,
            files,
            uses,
            hooks,
            pre,
            indices,
        })
    }

    /// WASI with nothing behind it, the capabilities every add-on has, and
    /// those in `uses`.
    fn linker(&self, uses: &[Capability]) -> wasmtime::Result<Linker<State>> {
        let mut l = Linker::<State>::new(&self.engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut l)?;
        ab::types::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?;
        ab::log::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?;
        ab::clock::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?;
        ab::storage::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?;
        for c in uses {
            match c {
                Capability::Log | Capability::Clock | Capability::Storage | Capability::Events => {}
                Capability::Ui => ab::ui::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?,
                Capability::UsersRead => {
                    ab::users_read::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?
                }
                Capability::UsersFlags => {
                    ab::users_flags::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?
                }
                Capability::UsersCredits => {
                    ab::users_credits::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?
                }
                Capability::MailSend => ab::mail_send::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?,
                Capability::Notify => ab::notify::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?,
                Capability::ScreensNavigate => {
                    ab::screens_navigate::add_to_linker::<State, HasSelf<State>>(&mut l, |s| s)?
                }
            }
        }
        Ok(l)
    }
}

/// A running add-on: one instance serves every member.
pub struct Instance {
    store: Store<State>,
    ex: Exports,
    fuel: u64,
    broken: Option<String>,
}

impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Instance").field("broken", &self.broken).finish()
    }
}

fn why(e: &wasmtime::Error) -> Error {
    if matches!(e.downcast_ref::<Trap>(), Some(Trap::OutOfFuel)) {
        return Error::TooLong;
    }
    // Growing past the limit traps (`trap_on_grow_failure`); say so, not
    // the first line of a wasm backtrace (the guide test's A17).
    let all = format!("{e:#}").to_ascii_lowercase();
    if all.contains("memory") && (all.contains("grow") || all.contains("limit")) {
        return Error::TooBig;
    }
    let root = e.root_cause().to_string();
    let line = root
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("it failed");
    Error::Stopped(crate::manifest::plain(line, 200))
}

fn failed(e: wasmtime::Error) -> Error {
    why(&e)
}

impl Instance {
    /// Starts `loaded` with the board's `services`, and runs its `init`
    /// with `settings`.
    pub fn start(
        host: &Host,
        loaded: &Loaded,
        services: Box<dyn Services>,
        settings: &[(String, String)],
    ) -> Result<Instance, Error> {
        let state = State {
            wasi: WasiCtx::builder()
                .allow_tcp(false)
                .allow_udp(false)
                .allow_ip_name_lookup(false)
                .build(),
            table: ResourceTable::new(),
            limits: StoreLimitsBuilder::new()
                .memory_size(MEMORY)
                .trap_on_grow_failure(true)
                .build(),
            services,
            out: Vec::new(),
            navigate: loaded.uses.contains(&Capability::ScreensNavigate),
            files: loaded.files.clone(),
        };
        let mut store = Store::new(&host.engine, state);
        store.limiter(|s| &mut s.limits);
        store.set_fuel(host.fuel).map_err(load_err)?;
        let instance = loaded.pre.instantiate(&mut store).map_err(|e| why(&e))?;
        let i = &loaded.indices;
        let ex = Exports {
            lifecycle: i.lifecycle.load(&mut store, &instance).map_err(failed)?,
            window: i
                .window
                .as_ref()
                .map(|x| x.load(&mut store, &instance))
                .transpose()
                .map_err(failed)?,
            values: i
                .values
                .as_ref()
                .map(|x| x.load(&mut store, &instance))
                .transpose()
                .map_err(failed)?,
            generator: i
                .generator
                .as_ref()
                .map(|x| x.load(&mut store, &instance))
                .transpose()
                .map_err(failed)?,
            form_handler: i
                .form_handler
                .as_ref()
                .map(|x| x.load(&mut store, &instance))
                .transpose()
                .map_err(failed)?,
            events: i
                .events
                .as_ref()
                .map(|x| x.load(&mut store, &instance))
                .transpose()
                .map_err(failed)?,
            scheduled: i
                .scheduled
                .as_ref()
                .map(|x| x.load(&mut store, &instance))
                .transpose()
                .map_err(failed)?,
        };
        let mut me = Instance {
            store,
            ex,
            fuel: host.fuel,
            broken: None,
        };
        let settings = settings.to_vec();
        me.call(|ex, s| ex.lifecycle.call_init(s, &settings))?
            .map_err(Error::Said)?;
        Ok(me)
    }

    /// Whether it stopped (ran too long, or failed) and must be started
    /// again.
    pub fn broken(&self) -> Option<&str> {
        self.broken.as_deref()
    }

    /// What the add-on asked the board to do since this was last asked.
    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.store.data_mut().out)
    }

    fn call<R>(
        &mut self,
        f: impl FnOnce(&Exports, &mut Store<State>) -> wasmtime::Result<R>,
    ) -> Result<R, Error> {
        if let Some(b) = &self.broken {
            return Err(Error::Broken(b.clone()));
        }
        self.store.set_fuel(self.fuel).map_err(load_err)?;
        match f(&self.ex, &mut self.store) {
            Ok(r) => Ok(r),
            Err(e) => {
                let e = why(&e);
                self.broken = Some(e.to_string());
                self.store.data_mut().out.clear();
                Err(e)
            }
        }
    }

    fn window(&self) -> Result<&ex::window::Guest, Error> {
        self.ex.window.as_ref().ok_or(Error::NoHook("window"))
    }

    /// A member opens the add-on's window with `args`.
    pub fn open(&mut self, visitor: &Visitor, args: &str) -> Result<(), Error> {
        self.window()?;
        let visitor = to_visitor(visitor);
        let r = self.call(|ex, s| ex.window.as_ref().expect("window").call_open(s, &visitor, args))?;
        r.map_err(Error::Said)
    }

    pub fn input(&mut self, session: u64, input: &Input) -> Result<(), Error> {
        self.window()?;
        let input = match input {
            Input::Callback(c) => ab::types::Input::Callback(c.clone()),
            Input::Key(k) => ab::types::Input::Key(k.clone()),
        };
        self.call(|ex, s| {
            ex.window
                .as_ref()
                .expect("window")
                .call_on_input(s, session, &input)
        })
    }

    pub fn close(&mut self, session: u64) -> Result<(), Error> {
        self.window()?;
        self.call(|ex, s| ex.window.as_ref().expect("window").call_close(s, session))
    }

    pub fn tick(&mut self, now: i64) -> Result<(), Error> {
        self.window()?;
        self.call(|ex, s| ex.window.as_ref().expect("window").call_tick(s, now))
    }

    /// A value for screens: `{name.value}`. Nothing when it has none.
    pub fn value(&mut self, visitor: &Visitor, name: &str) -> Result<Option<Value>, Error> {
        if self.ex.values.is_none() {
            return Ok(None);
        }
        let visitor = to_visitor(visitor);
        let v = self.call(|ex, s| ex.values.as_ref().expect("values").call_get(s, &visitor, name))?;
        Ok(v.map(from_value))
    }

    /// An add-on function in an expression: `name.f(args)`.
    pub fn function(&mut self, visitor: &Visitor, name: &str, args: &[Value]) -> Result<Value, Error> {
        if self.ex.values.is_none() {
            return Err(Error::NoHook("values"));
        }
        let visitor = to_visitor(visitor);
        let args: Vec<_> = args.iter().map(to_value).collect();
        let r = self.call(|ex, s| {
            ex.values
                .as_ref()
                .expect("values")
                .call_call(s, &visitor, name, &args)
        })?;
        r.map(from_value).map_err(Error::Said)
    }

    /// Items for `Generated(plugin, args)`, as RON.
    pub fn generate(&mut self, visitor: &Visitor, args: &str) -> Result<String, Error> {
        if self.ex.generator.is_none() {
            return Err(Error::NoHook("generator"));
        }
        let visitor = to_visitor(visitor);
        let r = self.call(|ex, s| {
            ex.generator
                .as_ref()
                .expect("generator")
                .call_generate(s, &visitor, args)
        })?;
        r.map_err(Error::Said)
    }

    /// A form sent with `Submit(to: name)`.
    pub fn submit(&mut self, visitor: &Visitor, fields: &[(String, String)]) -> Result<Reply, Error> {
        if self.ex.form_handler.is_none() {
            return Err(Error::NoHook("form handler"));
        }
        let visitor = to_visitor(visitor);
        let r = self.call(|ex, s| {
            ex.form_handler
                .as_ref()
                .expect("form handler")
                .call_submit(s, &visitor, fields)
        })?;
        match r {
            Ok(ex::form_handler::Reply::Goto(screen)) => Ok(Reply::Goto(screen)),
            Ok(ex::form_handler::Reply::Say(text)) => Ok(Reply::Say(text)),
            Err(e) => Err(Error::Said(e)),
        }
    }

    /// Tells it what happened, if it listens.
    pub fn event(&mut self, event: &Event) -> Result<(), Error> {
        if self.ex.events.is_none() {
            return Ok(());
        }
        let e = match event {
            Event::SignIn(m) => ex::events::Event::SignIn(to_member(m)),
            Event::SignOut(m) => ex::events::Event::SignOut(to_member(m)),
            Event::Joined(m) => ex::events::Event::Joined(to_member(m)),
            Event::Flag(m, f, on) => ex::events::Event::Flag((to_member(m), f.clone(), *on)),
            Event::Credits(m, n, b) => ex::events::Event::Credits((to_member(m), *n, *b)),
            Event::Upload(m, l, f) => ex::events::Event::Upload((to_member(m), l.clone(), f.clone())),
            Event::Download(m, f) => ex::events::Event::Download((to_member(m), f.clone())),
            Event::Post(m, c, t) => ex::events::Event::Post((to_member(m), c.clone(), t.clone())),
            Event::Mail(m) => ex::events::Event::Mail(to_member(m)),
            Event::Chat(m, r) => ex::events::Event::Chat((to_member(m), r.clone())),
        };
        self.call(|ex, s| ex.events.as_ref().expect("events").call_happened(s, &e))
    }

    /// Runs one of its scheduled jobs; says what it did.
    pub fn run_job(&mut self, job: &str) -> Result<String, Error> {
        if self.ex.scheduled.is_none() {
            return Err(Error::NoHook("scheduled job"));
        }
        let r = self.call(|ex, s| ex.scheduled.as_ref().expect("scheduled").call_run(s, job))?;
        r.map_err(Error::Said)
    }

    /// Before the add-on is unloaded or replaced.
    pub fn shutdown(&mut self) -> Result<(), Error> {
        self.call(|ex, s| ex.lifecycle.call_shutdown(s))
    }
}

fn to_value(v: &Value) -> ab::types::Value {
    match v {
        Value::Text(t) => ab::types::Value::Text(t.clone()),
        Value::Number(n) => ab::types::Value::Number(*n),
        Value::YesNo(b) => ab::types::Value::YesNo(*b),
    }
}

fn from_value(v: ab::types::Value) -> Value {
    match v {
        ab::types::Value::Text(t) => Value::Text(t),
        ab::types::Value::Number(n) => Value::Number(n),
        ab::types::Value::YesNo(b) => Value::YesNo(b),
    }
}

fn to_member(m: &Member) -> ab::types::Member {
    ab::types::Member {
        id: m.id,
        username: m.username.clone(),
        admin: m.admin,
    }
}

fn to_visitor(c: &Visitor) -> ab::types::Visitor {
    ab::types::Visitor {
        session: c.session,
        member: c.member.as_ref().map(to_member),
    }
}

// ---- The capabilities, on the board's side ----

impl ab::types::Host for State {}

impl ab::log::Host for State {
    fn info(&mut self, text: String) {
        self.services.log(Level::Info, &text);
    }
    fn warn(&mut self, text: String) {
        self.services.log(Level::Warn, &text);
    }
    fn activity(&mut self, text: String) {
        self.services.activity(&text);
    }
}

impl ab::clock::Host for State {
    fn now(&mut self) -> i64 {
        self.services.now()
    }
    fn zone(&mut self) -> String {
        self.services.zone()
    }
}

/// Notes are kept small: a key of at most 200 bytes, a value of 64 KB.
fn fits(key: &str, value: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > 200 {
        Err("a note's key is 1 to 200 bytes".into())
    } else if value.len() > 65_536 {
        Err("a note's value is at most 64 KB".into())
    } else {
        Ok(())
    }
}

impl ab::storage::Host for State {
    fn get(&mut self, key: String) -> Option<String> {
        self.services.get(None, &key)
    }
    fn set(&mut self, key: String, value: String) -> Result<(), String> {
        fits(&key, &value)?;
        self.services.set(None, &key, &value)
    }
    fn delete(&mut self, key: String) {
        self.services.delete(None, &key);
    }
    fn keys(&mut self, prefix: String) -> Vec<String> {
        self.services.keys(&prefix)
    }
    fn get_member(&mut self, member: i64, key: String) -> Option<String> {
        self.services.get(Some(member), &key)
    }
    fn set_member(&mut self, member: i64, key: String, value: String) -> Result<(), String> {
        fits(&key, &value)?;
        self.services.set(Some(member), &key, &value)
    }
    fn delete_member(&mut self, member: i64, key: String) {
        self.services.delete(Some(member), &key);
    }
}

impl ab::ui::Host for State {
    fn show(&mut self, session: u64, screen: String) -> Result<(), String> {
        crate::items::check_with(&screen, self.navigate, &self.files)?;
        if !self.services.window_open(session) {
            return Err(format!("session {session} has no window of this add-on open"));
        }
        self.out.push(Out::Show { session, screen });
        Ok(())
    }
    fn close(&mut self, session: u64) {
        self.out.push(Out::Close { session });
    }
    fn play_sound(&mut self, session: u64, name: String) -> Result<(), String> {
        if !self.files.sound(&name) {
            return Err(format!(
                "{name:?} is not one of the add-on's sounds, named like \"sound/deal.ogg\""
            ));
        }
        if !self.services.window_open(session) {
            return Err(format!("session {session} has no window of this add-on open"));
        }
        self.out.push(Out::PlaySound { session, name });
        Ok(())
    }
}

fn from_member(m: Member) -> ab::types::Member {
    to_member(&m)
}

impl ab::users_read::Host for State {
    fn by_id(&mut self, id: i64) -> Option<ab::types::Member> {
        self.services.member(id).map(from_member)
    }
    fn by_username(&mut self, username: String) -> Option<ab::types::Member> {
        self.services.by_username(&username).map(from_member)
    }
}

impl ab::users_flags::Host for State {
    fn has(&mut self, member: i64, flag: String) -> bool {
        self.services.has_flag(member, &flag)
    }
    fn set(&mut self, member: i64, flag: String) -> Result<(), String> {
        self.services.set_flag(member, &flag, true)
    }
    fn clear(&mut self, member: i64, flag: String) -> Result<(), String> {
        self.services.set_flag(member, &flag, false)
    }
}

impl ab::users_credits::Host for State {
    fn balance(&mut self, member: i64) -> i64 {
        self.services.balance(member)
    }
    fn give(&mut self, member: i64, amount: i64, reason: String) -> Result<i64, String> {
        self.services.give(member, amount, &reason)
    }
}

impl ab::mail_send::Host for State {
    fn send(&mut self, member: i64, subject: String, body: String) -> Result<(), String> {
        self.services.mail(member, &subject, &body)
    }
}

impl ab::notify::Host for State {
    fn visitor(&mut self, session: u64, text: String) {
        self.out.push(Out::NotifyVisitor { session, text });
    }
    fn member(&mut self, member: i64, text: String) {
        self.out.push(Out::NotifyMember { member, text });
    }
    fn everyone(&mut self, text: String) {
        self.out.push(Out::NotifyEveryone { text });
    }
}

impl ab::screens_navigate::Host for State {
    fn goto(&mut self, session: u64, screen: String) -> Result<(), String> {
        self.out.push(Out::Goto { session, screen });
        Ok(())
    }
}
