//! Generate checked-in JSON Schemas owned by the factor crate.

use std::path::Path;

use finstack_quant_core::schema::{SchemaGenerationCommand, run_schema_generator};
use finstack_quant_factor::schema::ARTIFACTS;

fn main() {
    let command = SchemaGenerationCommand::from_env()
        .unwrap_or_else(|error| panic!("parse schema generator arguments: {error}"));
    run_schema_generator(
        Path::new(env!("CARGO_MANIFEST_DIR")),
        &["schemas/factor_model"],
        ARTIFACTS,
        Some(Path::new("schemas/index.json")),
        &command,
    )
    .unwrap_or_else(|error| panic!("generate factor schemas: {error}"));
}
