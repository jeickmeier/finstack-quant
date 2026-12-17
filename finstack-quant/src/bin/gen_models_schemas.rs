//! Generate the checked-in JSON Schemas under `finstack-quant/models/schemas`.
//!
//! Two families: `schemas/factor_model` (factor-model configuration and
//! calibration contracts) and `schemas/models` (every other model contract
//! the bindings exchange). One index covers both.
//!
//! The directory belongs to `finstack-quant-models`, but some of its artifacts
//! are owned by `finstack-quant-factor`, which `finstack-quant-models` must not
//! depend on. This umbrella crate is the one place that sees both registries,
//! so the generator lives here and writes into the models crate's directory.

use std::path::Path;

use finstack_quant::schema::domain_registry;
use finstack_quant_core::schema::{SchemaGenerationCommand, run_schema_generator};

fn main() -> finstack_quant_core::Result<()> {
    let command = SchemaGenerationCommand::from_env()?;
    let models_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("models");
    let all = [domain_registry("factor_model")?, domain_registry("models")?].concat();
    run_schema_generator(
        &models_dir,
        &["schemas/factor_model", "schemas/models"],
        &all,
        Some(Path::new("schemas/index.json")),
        &command,
    )
}
