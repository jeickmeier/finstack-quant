//! Schema registry for the statements-analytics crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! `gen_statements_analytics_schemas` binary writes one JSON Schema per
//! entry, and the WASM package generates its TypeScript declarations from
//! them. Render an entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate).

mod analysis;
mod credit;
mod ecl;
mod fixtures;
mod registry;
mod review;
mod templates;
mod valuation;

pub use registry::{ARTIFACTS, package_schema};
