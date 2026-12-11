//! Table envelope integration tests.
//!
//! - [`envelope`]: `TableEnvelope` construction, validation, JSON projection and serde
//! - [`exports`]: `to_table` exports of core dates and market-data primitives

#[path = "table/envelope.rs"]
mod envelope;

#[path = "table/exports.rs"]
mod exports;
