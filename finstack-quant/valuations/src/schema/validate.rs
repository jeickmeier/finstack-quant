//! Runtime validation for the standalone valuations schema registry.

use super::registry::artifacts_slice;
use finstack_quant_core::Result;
use finstack_quant_core::{contract::ValidationReport, schema::find_schema_artifact};
use serde_json::Value;
use std::sync::OnceLock;

pub(super) fn validator_cache() -> &'static finstack_quant_core::schema::ValidatorCache {
    static CACHE: OnceLock<finstack_quant_core::schema::ValidatorCache> = OnceLock::new();
    CACHE.get_or_init(|| {
        finstack_quant_core::schema::ValidatorCache::new(
            artifacts_slice()
                .iter()
                .chain(finstack_quant_cashflows::schema::ARTIFACTS.iter())
                .chain(finstack_quant_core::schema::ARTIFACTS.iter()),
        )
    })
}

/// Report violations of one published valuations schema.
///
/// Select `instrument.schema.json` for any canonical instrument envelope or
/// a schema such as `bond.schema.json` to require a specific instrument type.
///
/// # Arguments
///
/// * `selector` - Published schema identifier, relative path or basename.
/// * `payload` - Parsed JSON instance in the shape the selected schema describes.
///
/// # Errors
///
/// Returns a not-found error if `selector` matches no valuations schema, or
/// an internal error if the schema or a referenced document cannot be rendered
/// or compiled.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations::schema::validate;
/// use serde_json::json;
///
/// let failures = validate("bond.schema.json", &json!({})).expect("validate");
/// assert!(failures.has_errors());
/// ```
pub fn validate(selector: &str, payload: &Value) -> Result<ValidationReport> {
    let artifact = find_schema_artifact(artifacts_slice(), selector)?;
    validator_cache().validate_artifact(artifact, payload)
}
