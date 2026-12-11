//! JSON-Schema helpers for Finstack Quant types.
//!
//! Schemas are generated on demand from the crate's serde-friendly types and
//! cached in-process for validation, UI forms, and contract generation.

mod common_examples;
mod examples;
mod instrument_types;
mod registry;
#[cfg(test)]
mod tests;
mod validate;

pub use instrument_types::instrument_types;
pub use registry::{artifacts, artifacts_slice};
pub use validate::validate;
