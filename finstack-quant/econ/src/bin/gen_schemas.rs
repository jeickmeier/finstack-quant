//! Generate checked-in JSON Schemas owned by the econ crate.
//!
//! The registry supplies each root type, metadata and example. Core renders
//! the documents beneath `schemas/econ` and the catalogue in `schemas/index.json`.
//! After changing a contract or its field docs, run `mise run gen-write` from
//! the workspace root so downstream declarations see the same descriptions.

use std::path::Path;

use finstack_quant_core::schema::{SchemaGenerationCommand, run_schema_generator};
use finstack_quant_econ::schema::ARTIFACTS;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let command = SchemaGenerationCommand::from_env()?;
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    run_schema_generator(
        manifest_dir,
        &["schemas/econ"],
        ARTIFACTS,
        Some(Path::new("schemas/index.json")),
        &command,
    )?;
    Ok(())
}
