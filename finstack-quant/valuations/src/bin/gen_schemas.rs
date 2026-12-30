//! Generate all valuations schemas, fixtures and index in one publication.

use finstack_quant_core::Result;
use finstack_quant_core::schema::{SchemaGenerationCommand, run_schema_publication};
use finstack_quant_valuations::instruments::json_loader::instrument_registry;
use std::collections::BTreeMap;
use std::path::Path;

fn main() -> Result<()> {
    let command = SchemaGenerationCommand::from_env()?;
    let fixtures = instrument_registry()
        .iter()
        .map(|entry| (entry.artifact.id, entry.fixture_path))
        .collect::<BTreeMap<_, _>>();
    run_schema_publication(
        Path::new(env!("CARGO_MANIFEST_DIR")),
        &["schemas/common", "schemas/instruments", "schemas/results"],
        finstack_quant_valuations::schema::artifacts_slice(),
        Some(Path::new("schemas/index.json")),
        &command,
        Some((Path::new("tests/instruments/json_examples"), &fixtures)),
    )
}
