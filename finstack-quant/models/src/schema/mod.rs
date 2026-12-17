//! Schema registry for the models crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! umbrella crate's `gen_models_schemas` binary writes one JSON Schema per
//! entry into this crate's `schemas/` directory, together with the
//! factor-owned contracts of the same family
//! (`finstack_quant_factor::schema::MODELS_ARTIFACTS`), and the WASM package
//! generates its TypeScript declarations from them. Render an entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate).

mod credit;
mod lending;
mod market;
mod options;
mod process;
mod registry;
mod risk;
mod simulation;

pub use registry::ARTIFACTS;
