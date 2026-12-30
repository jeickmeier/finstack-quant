//! Registry-backed JSON Schema access for every `*.schema` facade namespace.
//!
//! Each domain crate publishes its wire contracts through a `SchemaArtifact`
//! registry. The umbrella crate merges the domain registries. The schemas are
//! rendered from those registries on demand and cached in-process, so a schema
//! read here always describes the wire format this build accepts.
//!
//! wasm-bindgen exports share one flat namespace, so per-crate
//! `index` / `get` / `validate` share three domain-parameterized Rust exports
//! (`domainSchemaIndex`, `domainSchemaGet`, `domainSchemaValidate`) and the JS
//! facade sets the domain in `exports/domainSchema.js` for each dedicated
//! schema namespace. All domains, including `models`, are available through
//! the root `schema` namespace. Python returns JSON text and WASM returns
//! the same documents as plain objects.

use crate::utils::input::{js_opt_string, js_string, json_text};
use crate::utils::{contract_to_js_err, to_js_err, to_js_value};
use finstack_quant_core::schema::SchemaArtifact;
use wasm_bindgen::prelude::*;

/// Profile rendered when `get` is called without one.
const DEFAULT_PROFILE: &str = "canonical";

/// Render one artifact in the requested (or canonical) profile.
fn render(artifact: &SchemaArtifact, profile: Option<JsValue>) -> Result<JsValue, JsValue> {
    let profile = js_opt_string(profile.as_ref(), "profile")?;
    let document = finstack_quant::schema::render_profile(
        artifact,
        profile.as_deref().unwrap_or(DEFAULT_PROFILE),
    )
    .map_err(to_js_err)?;
    to_js_value(&document)
}

/// Validate a payload against one artifact and report its failures.
fn report(artifact: &SchemaArtifact, payload: &JsValue) -> Result<JsValue, JsValue> {
    let text = json_text(payload, "payload")?;
    let payload =
        finstack_quant_core::contract::parse_json_value(text.as_bytes(), &Default::default())
            .map_err(contract_to_js_err)?;
    let failures = finstack_quant::schema::validate(artifact, &payload).map_err(to_js_err)?;
    to_js_value(&failures)
}

// ---------------------------------------------------------------------------
// Per-domain registry (`<domain>.schema.*`, via `exports/domainSchema.js`)
// ---------------------------------------------------------------------------

/// List every JSON Schema published by one domain crate.
///
/// Each row carries `path`, `$id`, `title`, `type_name` (the Rust root type),
/// `summary`, `bytes` and `kind` (`input` for documents you author, `output`
/// for documents the library emits, `component` for shared definitions).
/// @param domain - Registered domain name from `schema.domains()`, e.g. `"core"`, `"valuations"`, or `"factor_model"`.
/// @returns `{ artifacts, schema_index_version }`, with one row per published schema.
/// @throws Error - Throws with kind `not_found` if `domain` is not a registered schema domain, kind `invalid_type` if `domain` is not a string, and kind `computation` if the registry cannot be rendered or compiled, or `validation` for invalid registry entries.
#[wasm_bindgen(js_name = domainSchemaIndex, unchecked_return_type = "SchemaIndex")]
pub fn domain_schema_index(
    #[wasm_bindgen(unchecked_param_type = "string")] domain: JsValue,
) -> Result<JsValue, JsValue> {
    let domain = js_string(&domain, "domain")?;
    to_js_value(&finstack_quant::schema::index_for_domain(&domain).map_err(to_js_err)?)
}

/// Fetch one published JSON Schema of a domain crate.
/// @param domain - Registered domain name from `schema.domains()`, e.g. `"core"`, `"valuations"`, or `"factor_model"`.
/// @param selector - Schema `$id`, registry path or trailing filename from `index()`, e.g. `"market_context_state.schema.json"`. Partial filenames do not match.
/// @param profile - "canonical" returns the published validation schema, "bundled" inlines external documents and "compact" preserves assertions with shorter descriptions.
/// @returns JSON Schema document.
/// @throws Error - Throws with kind `not_found` if `domain` is not a registered schema domain or no schema in that domain matches `selector`, kind `validation` for an unknown profile or a blank or ambiguous selector, kind `computation` if rendering fails, and kind `invalid_type` if any supplied argument is not a string.
#[wasm_bindgen(js_name = domainSchemaGet, unchecked_return_type = "Record<string, unknown>")]
pub fn domain_schema_get(
    #[wasm_bindgen(unchecked_param_type = "string")] domain: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] selector: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "SchemaProfile")] profile: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let domain = js_string(&domain, "domain")?;
    let selector = js_string(&selector, "selector")?;
    let registry = finstack_quant::schema::domain_registry(&domain).map_err(to_js_err)?;
    let artifact = finstack_quant_core::schema::find_schema_artifact(registry, &selector)
        .map_err(to_js_err)?;
    render(artifact, profile)
}

/// Validate a payload against one published JSON Schema of a domain crate.
///
/// Union errors retain their original instance paths from the root validator.
/// @param domain - Registered domain name from `schema.domains()`, e.g. `"core"`, `"valuations"`, or `"factor_model"`.
/// @param selector - Schema `$id`, registry path or trailing filename from `index()`.
/// @param payload - Document to check, as a plain object/array or as JSON text. Pass JSON text for a scalar payload (`'"USD"'`, `'1.5'`).
/// @returns A bounded validation report. Check has_errors even when diagnostics are truncated.
/// @throws Error - Throws with kind `not_found` if `domain` is not a registered schema domain or no schema in that domain matches `selector`, kind `validation` for a blank or ambiguous selector, malformed JSON, duplicate keys or exceeded limits, kind `computation` if compilation fails, and kind `invalid_type` if `domain` or `selector` is not a string or `payload` is neither JSON text nor a plain object/array.
#[wasm_bindgen(js_name = domainSchemaValidate, unchecked_return_type = "ValidationReport")]
pub fn domain_schema_validate(
    #[wasm_bindgen(unchecked_param_type = "string")] domain: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] selector: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string | object")] payload: JsValue,
) -> Result<JsValue, JsValue> {
    let domain = js_string(&domain, "domain")?;
    let selector = js_string(&selector, "selector")?;
    let registry = finstack_quant::schema::domain_registry(&domain).map_err(to_js_err)?;
    let artifact = finstack_quant_core::schema::find_schema_artifact(registry, &selector)
        .map_err(to_js_err)?;
    report(artifact, &payload)
}

// ---------------------------------------------------------------------------
// Whole-workspace registry (`schema.*`, Python `finstack_quant.schema`)
// ---------------------------------------------------------------------------

/// List every JSON Schema the workspace publishes, across all domains.
///
/// Each row carries `domain` alongside `path`, `$id`, `title`, `type_name`
/// (the Rust root type), `summary`, `bytes` and `kind`. Rows are sorted by
/// domain, then path.
/// @returns `{ artifacts, schema_index_version }`, with one row per published schema.
/// @throws Error - Throws with kind `computation` if the registry cannot be rendered or compiled, or `validation` for invalid registry entries.
#[wasm_bindgen(js_name = schemaIndex, unchecked_return_type = "SchemaIndex")]
pub fn schema_index() -> Result<JsValue, JsValue> {
    to_js_value(&finstack_quant::schema::index().map_err(to_js_err)?)
}

/// Fetch one published JSON Schema from any domain.
/// @param selector - Schema `$id`, registry path or trailing filename from `index()`, e.g. `"bond.schema.json"`. Partial filenames do not match.
/// @param profile - "canonical" returns the published validation schema, "bundled" inlines external documents and "compact" preserves assertions with shorter descriptions.
/// @returns JSON Schema document.
/// @throws Error - Throws with kind `not_found` if no schema matches `selector`, kind `validation` for an unknown profile or a blank or ambiguous selector, kind `computation` if rendering fails, and kind `invalid_type` if either argument is not a string.
#[wasm_bindgen(js_name = schemaGet, unchecked_return_type = "Record<string, unknown>")]
pub fn schema_get(
    #[wasm_bindgen(unchecked_param_type = "string")] selector: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "SchemaProfile")] profile: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let selector = js_string(&selector, "selector")?;
    render(
        finstack_quant::schema::find(&selector).map_err(to_js_err)?,
        profile,
    )
}

/// Validate a payload against one published JSON Schema from any domain.
///
/// Union errors retain their original instance paths from the root validator.
/// @param selector - Schema `$id`, registry path or trailing filename from `index()`.
/// @param payload - Document to check, as a plain object/array or as JSON text. Pass JSON text for a scalar payload (`'"USD"'`, `'1.5'`).
/// @returns A bounded validation report. Check has_errors even when diagnostics are truncated.
/// @throws Error - Throws with kind `not_found` if no schema matches `selector`, kind `validation` for a blank or ambiguous selector, malformed JSON, duplicate keys or exceeded limits, kind `computation` if compilation fails, and kind `invalid_type` if `selector` is not a string or `payload` is neither JSON text nor a plain object/array.
#[wasm_bindgen(js_name = schemaValidate, unchecked_return_type = "ValidationReport")]
pub fn schema_validate(
    #[wasm_bindgen(unchecked_param_type = "string")] selector: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string | object")] payload: JsValue,
) -> Result<JsValue, JsValue> {
    let selector = js_string(&selector, "selector")?;
    report(
        finstack_quant::schema::find(&selector).map_err(to_js_err)?,
        &payload,
    )
}

/// Domains that publish schemas, sorted.
/// @returns Domain names, each a `domain` value of the `index()` rows, e.g. `"core"`, `"valuations"`.
#[wasm_bindgen(js_name = schemaDomains)]
pub fn schema_domains() -> Vec<String> {
    finstack_quant::schema::domains()
        .into_iter()
        .map(str::to_string)
        .collect()
}
