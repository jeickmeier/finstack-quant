//! Deterministic JSON Schema assembly helpers.

mod artifacts;
mod bundle;
mod compact;
mod generator;
mod registry;
#[cfg(test)]
mod tests;
mod validator;

pub use artifacts::ARTIFACTS;
pub use bundle::bundle;
pub use compact::compact_schema;
pub use generator::{
    SCHEMA_INDEX_VERSION, SchemaGenerationCommand, SchemaGenerationMode, build_schema_index,
    deterministic_json_bytes, run_schema_generator, run_schema_publication, schema_index_row,
    sync_generated_files,
};
pub use registry::{
    JSON_SCHEMA_DIALECT, SchemaArtifact, SchemaKind, SerdeSchema, example, example_from_json,
    example_value, find_schema_artifact,
};
pub use validator::ValidatorCache;
