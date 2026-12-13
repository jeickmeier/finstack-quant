//! Integration tests for this crate.
//!
//! Every `tests/*.rs` file is a module of this one target, so the crate
//! links once instead of once per file.

#[path = "spec.rs"]
mod spec;
