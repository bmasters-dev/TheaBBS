//! For writing TheaBBS add-ons in Rust.
//!
//! An add-on makes its bindings from the board's interface with
//! `wit_bindgen::generate!`, naming the capabilities it imports and the
//! hooks it exports in a small world of its own (see `addons/hello`).
//! This crate brings the generator, so an add-on needs only this one.

pub use wit_bindgen;
