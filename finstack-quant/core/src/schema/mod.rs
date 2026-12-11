//! Deterministic JSON Schema assembly helpers.

mod artifacts;
mod bundle;
/// Shared diagnostics for compiled JSON Schema validators.
pub mod diagnostics;
mod externalize;
mod generator;
mod llm;
mod registry;
#[cfg(test)]
mod tests;
mod validator;

pub use artifacts::ARTIFACTS;
pub use bundle::bundle;
pub use externalize::{ExternalSchemaDefinition, externalize_schema_definitions};
pub use generator::{
    SCHEMA_INDEX_VERSION, SchemaGenerationCommand, SchemaGenerationMode, build_schema_index,
    deterministic_json_bytes, run_schema_generator, schema_index_row, sync_generated_files,
};
pub use llm::{DEFAULT_MAX_INLINE_BYTES, LlmProfile, RESOLVES_FROM_KEYWORD, project_llm};
pub use registry::{
    COMMON_SCHEMA_DEFINITIONS, JSON_SCHEMA_DIALECT, SchemaArtifact, SchemaKind, SerdeSchema,
    example, example_from_json, find_schema_artifact,
};
pub use validator::{ValidatorCache, reachable_resource_ids};
