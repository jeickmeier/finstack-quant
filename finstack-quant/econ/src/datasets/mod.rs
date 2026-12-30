//! Offline catalogue and validated model-ready extracts.
//!
//! Query the catalogue for a release layout before submitting normalized
//! bytes. The caller supplies data, provenance and usage declarations.
//! Loading verifies shape and digest and leaves transformations to preparation.

mod catalogue;
mod loader;
mod types;
mod validation;
mod variables;

pub use loader::dataset;
pub use types::*;
