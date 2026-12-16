//! Screen packages: RON types, loading, checking and resolving
//! (docs/screen-format.md, docs/protocol.md §7.1).
//!
//! - [`types`]: the format as written in `screen.ron`.
//! - [`folder`]: a folder of packages, with includes and shared assets.
//! - [`package`]: loading packed (zip) and unpacked (folder) `.screen` packages.
//! - [`check`]: every rule a screen must follow, reported with its location.
//! - [`placeholder`]: `{name}` placeholders and `&` hot keys.
//! - [`patterns`]: the named fill patterns.
//! - [`resolve`]: what one member sees, with control numbers and asset hashes.

pub mod check;
pub mod color;
pub mod describe;
pub mod folder;
pub mod names;
pub mod package;
pub mod patterns;
pub mod placeholder;
pub mod resolve;
pub mod samples;
pub mod shared;
pub mod spoken;
pub mod types;
pub mod uses;
pub mod write;

pub use check::{Board, Problem, check};

/// Built-in form handlers that take nothing from the form: their buttons
/// skip the form's required fields (`Submit(to: "guest")` on a sign-in screen).
pub const FORMLESS: [&str; 1] = ["guest"];
pub use color::{Rgba, parse_color};
pub use folder::Folder;
pub use package::{LoadError, Package};
pub use resolve::{AssetHash, Facts, Library, Resolution, ResolvedScreen, resolve};
pub use types::Screen;
