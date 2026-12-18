//! Built for the board: the generated bindings, and the glue between them
//! and [`Addon`]. Not for add-ons to use directly.
//!
//! The imports (the board's calls) are generated once for every
//! capability; the build keeps only those an add-on calls, so the board
//! sees just those. Each hook's export is generated in a module of its own,
//! behind its feature, so an add-on exports only the hooks it turned on.

// What is used depends on the hooks turned on.
#[allow(unused_imports)]
use crate::{Addon, Event, Fields, Input, Member, Session, Value, Visitor};
use std::any::Any;
use std::cell::RefCell;

pub mod base {
    wit_bindgen::generate!({
        inline: "
            package theabbs-addon:base;
            world base {
                include theabbs:addon/base@1.1.0;
                import theabbs:addon/ui@1.1.0;
                import theabbs:addon/users-read@1.1.0;
                import theabbs:addon/users-flags@1.1.0;
                import theabbs:addon/users-credits@1.1.0;
                import theabbs:addon/mail-send@1.1.0;
                import theabbs:addon/notify@1.1.0;
                import theabbs:addon/screens-navigate@1.1.0;
            }
        ",
        path: "wit",
        world: "theabbs-addon:base/base",
        pub_export_macro: true,
        export_macro_name: "__export_base",
        default_bindings_module: "$crate::glue::base",
        generate_all,
    });
}

use base::theabbs::addon as wit;

/// One hook's bindings, behind its feature, and the `__export_<hook>`
/// macro that `export!` calls (empty without the feature).
macro_rules! hook {
    ($feature:literal, $module:ident, $package:literal, $world:literal, $wit:literal) => {
        #[cfg(feature = $feature)]
        pub mod $module {
            wit_bindgen::generate!({
                inline: $wit,
                path: "wit",
                world: $world,
                with: { "theabbs:addon/types@1.1.0": crate::glue::base::theabbs::addon::types },
                pub_export_macro: true,
                export_macro_name: "__export",
                default_bindings_module: $package,
            });
        }
    };
    // A hook that uses none of the shared types.
    ($feature:literal, $module:ident, $package:literal, $world:literal, $wit:literal, no_types) => {
        #[cfg(feature = $feature)]
        pub mod $module {
            wit_bindgen::generate!({
                inline: $wit,
                path: "wit",
                world: $world,
                pub_export_macro: true,
                export_macro_name: "__export",
                default_bindings_module: $package,
            });
        }
    };
}

hook!(
    "window",
    window,
    "$crate::glue::window",
    "theabbs-addon:window/window",
    "package theabbs-addon:window; world window { export theabbs:addon/window@1.1.0; }"
);
hook!(
    "values",
    values,
    "$crate::glue::values",
    "theabbs-addon:values/values",
    "package theabbs-addon:values; world values { export theabbs:addon/values@1.1.0; }"
);
hook!(
    "generator",
    generator,
    "$crate::glue::generator",
    "theabbs-addon:generator/generator",
    "package theabbs-addon:generator; world generator { export theabbs:addon/generator@1.1.0; }"
);
hook!(
    "form-handler",
    form_handler,
    "$crate::glue::form_handler",
    "theabbs-addon:form-handler/form-handler",
    "package theabbs-addon:form-handler; world form-handler { export theabbs:addon/form-handler@1.1.0; }"
);
hook!(
    "events",
    events,
    "$crate::glue::events",
    "theabbs-addon:events/events",
    "package theabbs-addon:events; world events { export theabbs:addon/events@1.1.0; }"
);
hook!(
    "scheduled",
    scheduled,
    "$crate::glue::scheduled",
    "theabbs-addon:scheduled/scheduled",
    "package theabbs-addon:scheduled; world scheduled { export theabbs:addon/scheduled@1.1.0; }",
    no_types
);

/// `export!` calls one per hook: the hook's export with its feature, and
/// nothing without it. (rustfmt indents a macro inside a macro further on
/// every run, so it is told to leave this one be.)
#[rustfmt::skip]
macro_rules! export_macro {
    ($feature:literal, $name:ident, $module:ident) => {
        #[cfg(feature = $feature)]
        #[doc(hidden)]
        #[macro_export]
        macro_rules! $name {
            ($t:ident) => {
                $crate::glue::$module::__export!($t with_types_in $crate::glue::$module);
            };
        }
        #[cfg(not(feature = $feature))]
        #[doc(hidden)]
        #[macro_export]
        macro_rules! $name {
            ($t:ident) => {};
        }
    };
}

export_macro!("window", __export_window, window);
export_macro!("values", __export_values, values);
export_macro!("generator", __export_generator, generator);
export_macro!("form-handler", __export_form_handler, form_handler);
export_macro!("events", __export_events, events);
export_macro!("scheduled", __export_scheduled, scheduled);

// ---- The board's calls ----

pub(crate) fn log_info(text: &str) {
    wit::log::info(text);
}
pub(crate) fn log_warn(text: &str) {
    wit::log::warn(text);
}
pub(crate) fn log_activity(text: &str) {
    wit::log::activity(text);
}
pub(crate) fn clock_now() -> i64 {
    wit::clock::now()
}
pub(crate) fn clock_zone() -> String {
    wit::clock::zone()
}
pub(crate) fn storage_get(member: Option<i64>, key: &str) -> Option<String> {
    match member {
        Some(m) => wit::storage::get_member(m, key),
        None => wit::storage::get(key),
    }
}
pub(crate) fn storage_set(member: Option<i64>, key: &str, value: &str) -> Result<(), String> {
    match member {
        Some(m) => wit::storage::set_member(m, key, value),
        None => wit::storage::set(key, value),
    }
}
pub(crate) fn storage_delete(member: Option<i64>, key: &str) {
    match member {
        Some(m) => wit::storage::delete_member(m, key),
        None => wit::storage::delete(key),
    }
}
pub(crate) fn storage_keys(prefix: &str) -> Vec<String> {
    wit::storage::keys(prefix)
}
pub(crate) fn ui_show(session: Session, screen: &str) -> Result<(), String> {
    wit::ui::show(session, screen)
}
pub(crate) fn ui_play_sound(session: Session, name: &str) -> Result<(), String> {
    wit::ui::play_sound(session, name)
}
pub(crate) fn ui_close(session: Session) {
    wit::ui::close(session);
}
pub(crate) fn member_by_id(id: i64) -> Option<Member> {
    wit::users_read::by_id(id).map(member)
}
pub(crate) fn member_by_username(username: &str) -> Option<Member> {
    wit::users_read::by_username(username).map(member)
}
pub(crate) fn flag_has(m: i64, flag: &str) -> bool {
    wit::users_flags::has(m, flag)
}
pub(crate) fn flag_set(m: i64, flag: &str, on: bool) -> Result<(), String> {
    if on {
        wit::users_flags::set(m, flag)
    } else {
        wit::users_flags::clear(m, flag)
    }
}
pub(crate) fn credits_balance(m: i64) -> i64 {
    wit::users_credits::balance(m)
}
pub(crate) fn credits_give(m: i64, amount: i64, reason: &str) -> Result<i64, String> {
    wit::users_credits::give(m, amount, reason)
}
pub(crate) fn mail_send(m: i64, subject: &str, body: &str) -> Result<(), String> {
    wit::mail_send::send(m, subject, body)
}
pub(crate) fn notify_visitor(session: Session, text: &str) {
    wit::notify::visitor(session, text);
}
pub(crate) fn notify_member(m: i64, text: &str) {
    wit::notify::member(m, text);
}
pub(crate) fn notify_everyone(text: &str) {
    wit::notify::everyone(text);
}
pub(crate) fn screens_goto(session: Session, screen: &str) -> Result<(), String> {
    wit::screens_navigate::goto(session, screen)
}

// ---- Plain types from the bindings' ----

fn member(m: wit::types::Member) -> Member {
    Member {
        id: m.id,
        username: m.username,
        admin: m.admin,
    }
}

#[allow(dead_code)]
fn visitor(v: wit::types::Visitor) -> Visitor {
    Visitor {
        session: v.session,
        member: v.member.map(member),
    }
}

#[allow(dead_code)]
fn value(v: wit::types::Value) -> Value {
    match v {
        wit::types::Value::Text(t) => Value::Text(t),
        wit::types::Value::Number(n) => Value::Number(n),
        wit::types::Value::YesNo(b) => Value::YesNo(b),
    }
}

#[allow(dead_code)]
fn to_value(v: Value) -> wit::types::Value {
    match v {
        Value::Text(t) => wit::types::Value::Text(t),
        Value::Number(n) => wit::types::Value::Number(n),
        Value::YesNo(b) => wit::types::Value::YesNo(b),
    }
}

// ---- The add-on, kept between calls ----

thread_local! {
    /// The add-on, once `init` made it.
    static ADDON: RefCell<Option<Box<dyn Any>>> = const { RefCell::new(None) };
}

/// Runs `f` on the add-on; `None` if it is not started.
fn with<T: Addon, R>(f: impl FnOnce(&mut T) -> R) -> Option<R> {
    ADDON.with(|a| {
        let mut a = a.borrow_mut();
        a.as_mut().and_then(|b| b.downcast_mut::<T>()).map(f)
    })
}

#[allow(dead_code)]
const NOT_STARTED: &str = "the add-on did not start";

/// The hooks, for `export!`.
pub struct Hooks<T>(std::marker::PhantomData<T>);

impl<T: Addon> base::exports::theabbs::addon::lifecycle::Guest for Hooks<T> {
    fn init(settings: Vec<(String, String)>) -> Result<(), String> {
        let addon = T::init(&Fields(settings))?;
        ADDON.with(|a| *a.borrow_mut() = Some(Box::new(addon)));
        Ok(())
    }

    fn shutdown() {
        with::<T, _>(|a| a.shutdown());
        ADDON.with(|a| *a.borrow_mut() = None);
    }
}

#[cfg(feature = "window")]
impl<T: Addon> window::exports::theabbs::addon::window::Guest for Hooks<T> {
    fn open(v: wit::types::Visitor, args: String) -> Result<(), String> {
        with::<T, _>(|a| a.open(&visitor(v), &args)).unwrap_or_else(|| Err(NOT_STARTED.into()))
    }

    fn on_input(session: u64, input: wit::types::Input) {
        let input = match input {
            wit::types::Input::Callback(c) => Input::Click(c),
            wit::types::Input::Key(k) => Input::Key(k),
        };
        with::<T, _>(|a| a.input(session, input));
    }

    fn close(session: u64) {
        with::<T, _>(|a| a.close(session));
    }

    fn tick(now: i64) {
        with::<T, _>(|a| a.tick(now));
    }
}

#[cfg(feature = "values")]
impl<T: Addon> values::exports::theabbs::addon::values::Guest for Hooks<T> {
    fn get(v: wit::types::Visitor, name: String) -> Option<wit::types::Value> {
        with::<T, _>(|a| a.value(&visitor(v), &name))
            .flatten()
            .map(to_value)
    }

    fn call(
        v: wit::types::Visitor,
        name: String,
        args: Vec<wit::types::Value>,
    ) -> Result<wit::types::Value, String> {
        let args: Vec<Value> = args.into_iter().map(value).collect();
        with::<T, _>(|a| a.call(&visitor(v), &name, &args))
            .unwrap_or_else(|| Err(NOT_STARTED.into()))
            .map(to_value)
    }
}

#[cfg(feature = "generator")]
impl<T: Addon> generator::exports::theabbs::addon::generator::Guest for Hooks<T> {
    fn generate(v: wit::types::Visitor, args: String) -> Result<String, String> {
        with::<T, _>(|a| a.generate(&visitor(v), &args))
            .unwrap_or_else(|| Err(NOT_STARTED.into()))
            .map(|items| items.to_string())
    }
}

#[cfg(feature = "form-handler")]
impl<T: Addon> form_handler::exports::theabbs::addon::form_handler::Guest for Hooks<T> {
    fn submit(
        v: wit::types::Visitor,
        fields: Vec<(String, String)>,
    ) -> Result<form_handler::exports::theabbs::addon::form_handler::Reply, String> {
        use form_handler::exports::theabbs::addon::form_handler::Reply as R;
        with::<T, _>(|a| a.submit(&visitor(v), &Fields(fields)))
            .unwrap_or_else(|| Err(NOT_STARTED.into()))
            .map(|r| match r {
                crate::Reply::Goto(s) => R::Goto(s),
                crate::Reply::Say(s) => R::Say(s),
            })
    }
}

#[cfg(feature = "events")]
impl<T: Addon> events::exports::theabbs::addon::events::Guest for Hooks<T> {
    fn happened(event: events::exports::theabbs::addon::events::Event) {
        use events::exports::theabbs::addon::events::Event as E;
        let event = match event {
            E::SignIn(m) => Event::SignIn(member(m)),
            E::SignOut(m) => Event::SignOut(member(m)),
            E::Joined(m) => Event::Joined(member(m)),
            E::Flag((m, flag, on)) => Event::Flag {
                member: member(m),
                flag,
                on,
            },
            E::Credits((m, change, balance)) => Event::Credits {
                member: member(m),
                change,
                balance,
            },
            E::Upload((m, library, file)) => Event::Upload {
                member: member(m),
                library,
                file,
            },
            E::Download((m, file)) => Event::Download {
                member: member(m),
                file,
            },
            E::Post((m, forum, topic)) => Event::Post {
                member: member(m),
                forum,
                topic,
            },
            E::Mail(m) => Event::Mail(member(m)),
            E::Chat((m, room)) => Event::Chat {
                member: member(m),
                room,
            },
        };
        with::<T, _>(|a| a.event(event));
    }
}

#[cfg(feature = "scheduled")]
impl<T: Addon> scheduled::exports::theabbs::addon::scheduled::Guest for Hooks<T> {
    fn run(job: String) -> Result<String, String> {
        with::<T, _>(|a| a.job(&job)).unwrap_or_else(|| Err(NOT_STARTED.into()))
    }
}
