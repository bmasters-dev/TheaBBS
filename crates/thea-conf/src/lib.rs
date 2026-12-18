//! `thea-conf`, the board's configuration app (plan-m6.md §6.5, D-64): the
//! parts that need no window, so tests can drive them. The window itself
//! is `main.rs`.

pub mod activity;
pub mod addons;
pub mod areas;
pub mod backups;
pub mod board;
pub mod board_settings;
pub mod documents;
pub mod jobs;
pub mod members;
pub mod messages;
pub mod pages;
pub mod profile_fields;
pub mod reports;
pub mod settings;
pub mod starter_bookmarks;
pub mod stats;
pub mod templates;
pub use thea_update::whats_new;
