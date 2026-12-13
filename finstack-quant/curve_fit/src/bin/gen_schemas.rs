//! Generate checked-in JSON Schemas owned by the curve-fit crate.

use std::path::Path;

use finstack_quant_core::schema::{SchemaGenerationCommand, run_schema_generator};
use finstack_quant_curve_fit::schema::ARTIFACTS;

fn main() {
    let command = SchemaGenerationCommand::from_env()
        .unwrap_or_else(|error| panic!("parse schema generator arguments: {error}"));
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    run_schema_generator(
        manifest_dir,
        &["schemas/curve_fit"],
        ARTIFACTS,
        Some(std::path::Path::new("schemas/index.json")),
        &command,
    )
    .unwrap_or_else(|error| panic!("generate curve-fit schemas: {error}"));
}
