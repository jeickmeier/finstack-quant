//! JSON-Schema helpers for Finstack Quant types.
//!
//! Schemas are generated on demand from the crate's serde-friendly types and
//! cached in-process for validation, UI forms, and contract generation.

#[cfg(feature = "json-schema")]
mod common_examples;
#[cfg(feature = "json-schema")]
mod examples;
mod instrument_types;
#[cfg(feature = "json-schema")]
mod registry;
#[cfg(test)]
mod tests;
#[cfg(feature = "jsonschema-validate")]
mod validate;

pub use instrument_types::instrument_types;
#[cfg(feature = "json-schema")]
pub use registry::{artifacts, artifacts_slice};
#[cfg(feature = "jsonschema-validate")]
pub use validate::validate;
