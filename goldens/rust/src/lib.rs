//! Shared support for the golden tests in this crate's `tests/` directory.
//!
//! A golden calls public API and compares the result with values produced
//! outside this repository. The rules are in ADR 0051 and `goldens/README.md`.

#![forbid(unsafe_code)]

use std::path::PathBuf;

/// Path of a fixture under `goldens/data/`.
///
/// # Arguments
///
/// * `relative` - Path below `goldens/data/` with forward slashes, starting
///   with the domain, such as `core/realized_variance.json`.
#[must_use]
pub fn data_path(relative: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../data")).join(relative)
}
