//! Add-ons (M7, `docs/addons.md`): WebAssembly components the board runs in
//! a sandbox, with only the capabilities the admin granted.

pub mod capability;
pub mod files;
pub mod host;
pub mod items;
pub mod manifest;

pub use capability::{Capability, PACKAGE, WIT_OLDER, WIT_VERSION, known_version};
pub use files::Files;
pub use host::{
    Error, Event, Hook, Host, Input, Instance, Level, Loaded, Member, Out, Reply, Services, Value, Visitor,
};
pub use manifest::{Declared, Function, JobDecl, Manifest, ValueKind};
