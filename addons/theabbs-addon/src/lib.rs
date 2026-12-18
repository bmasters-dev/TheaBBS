//! Write TheaBBS add-ons in Rust (`guides/addons.md`).
//!
//! An add-on is one type that implements [`Addon`], named once with
//! [`export!`]:
//!
//! ```ignore
//! use theabbs_addon::{Addon, Input, Session, Settings, Visitor, export, log, screen::Screen, ui};
//!
//! struct Hello {
//!     greeting: String,
//! }
//!
//! impl Addon for Hello {
//!     fn init(settings: &Settings) -> Result<Hello, String> {
//!         Ok(Hello { greeting: settings.text("greeting", "Hello") })
//!     }
//!
//!     fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
//!         let mut s = Screen::new("Hello", 640, 200);
//!         s.text((20, 20, 600, 40), &format!("{}, {}!", self.greeting, visitor.name()), 28, "white");
//!         ui::show(visitor.session, &s)
//!     }
//! }
//!
//! export!(Hello);
//! ```
//!
//! **Hooks** are what the board calls: [`Addon::init`] and
//! [`Addon::shutdown`] always, and the methods of each hook the add-on
//! turns on as a feature of this crate in its `Cargo.toml`
//! (`features = ["window"]`): `window`, `values`, `generator`,
//! `form-handler`, `events` and `scheduled`. A hook's methods exist only
//! with its feature, so a hook implemented but not turned on does not
//! build, rather than never being called.
//!
//! **Capabilities** are what the add-on asks of the board: the modules
//! [`log`], [`clock`], [`storage`], [`ui`], [`members`], [`flags`],
//! [`credits`], [`mail`], [`notify`] and [`screens`]. `addon.toml` asks
//! for each one it calls beyond `log`, `clock` and `storage`.
//!
//! **Tests** run on the computer, not in the board: built that way, the
//! same calls reach the [`pretend`] board, which a test drives and
//! inspects.
//!
//! One instance serves every visitor, and the board calls it one hook at a
//! time, so `&mut self` is all the state there is.

mod board;
pub mod screen;
mod types;

#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod glue;
#[cfg(not(target_arch = "wasm32"))]
pub mod pretend;

pub use board::{clock, credits, flags, log, mail, members, notify, screens, storage, ui};
pub use types::{Event, Fields, Input, Member, Reply, Session, Settings, Value, Visitor};

/// A TheaBBS add-on. Only [`init`](Addon::init) is needed by every one; each
/// hook turned on as a feature brings its methods, and those without a
/// default must be written.
pub trait Addon: Sized + 'static {
    /// Starts the add-on with its settings (`addon.toml`, as the admin set
    /// them). An error keeps it from running, and the admin sees why.
    fn init(settings: &Settings) -> Result<Self, String>;

    /// Called before the add-on stops or is replaced by a new version.
    fn shutdown(&mut self) {}

    /// Feature `window`: a visitor opened the add-on's window with
    /// `Plugin(name, args)` on a screen. Draw in it with [`ui::show`]; an
    /// error closes it and tells them why.
    #[cfg(feature = "window")]
    fn open(&mut self, visitor: &Visitor, args: &str) -> Result<(), String>;

    /// Feature `window`: they clicked a button with `Callback(name)`, or
    /// pressed a key.
    #[cfg(feature = "window")]
    fn input(&mut self, _session: Session, _input: Input) {}

    /// Feature `window`: they closed the window or left the board.
    #[cfg(feature = "window")]
    fn close(&mut self, _session: Session) {}

    /// Feature `window`: once a second while any window is open, with the
    /// time ([`clock::now`]).
    #[cfg(feature = "window")]
    fn tick(&mut self, _now: i64) {}

    /// Feature `values`: a value for screens, `{name.value}`, declared in
    /// `addon.toml` (`[values.<name>]`). None leaves it blank.
    #[cfg(feature = "values")]
    fn value(&mut self, _visitor: &Visitor, _name: &str) -> Option<Value> {
        None
    }

    /// Feature `values`: a function for screens, `name.f(x)`, declared in
    /// `addon.toml` (`[functions.<name>]`).
    #[cfg(feature = "values")]
    fn call(&mut self, _visitor: &Visitor, name: &str, _args: &[Value]) -> Result<Value, String> {
        Err(format!("there is no function {name}"))
    }

    /// Feature `generator`: items for a board's screen,
    /// `Generated(plugin: "<name>", args: "...")`, made for this visitor.
    #[cfg(feature = "generator")]
    fn generate(&mut self, visitor: &Visitor, args: &str) -> Result<screen::Items, String>;

    /// Feature `form-handler`: a form sent with `Submit(to: "<name>")`.
    /// An error shows on the form, with what was typed kept.
    #[cfg(feature = "form-handler")]
    fn submit(&mut self, visitor: &Visitor, fields: &Fields) -> Result<Reply, String>;

    /// Feature `events`: something a member did. Needs the `events`
    /// capability in `addon.toml`.
    #[cfg(feature = "events")]
    fn event(&mut self, _event: Event) {}

    /// Feature `scheduled`: a job of `addon.toml` (`[jobs.<name>]`) is
    /// due. Say what it did, for its last run and the activity log.
    #[cfg(feature = "scheduled")]
    fn job(&mut self, job: &str) -> Result<String, String>;
}

/// Names the add-on's type, once, at the top level of the crate:
/// `export!(Trivia);`. Built for the board, it connects the type's hooks;
/// in tests it does nothing, as the pretend board takes the type itself.
#[macro_export]
macro_rules! export {
    ($t:ty) => {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            type TheaHooks = $crate::glue::Hooks<$t>;
    $crate::glue::base::__export_base!(TheaHooks with_types_in $crate::glue::base);
            $crate::__export_window!(TheaHooks);
            $crate::__export_values!(TheaHooks);
            $crate::__export_generator!(TheaHooks);
            $crate::__export_form_handler!(TheaHooks);
            $crate::__export_events!(TheaHooks);
            $crate::__export_scheduled!(TheaHooks);
        };
    };
}
