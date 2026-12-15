//! Generate checked-in JSON Schemas owned by the econ crate.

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
        Some(std::path::Path::new("schemas/index.json")),
        &command,
    )?;
    Ok(())
}
