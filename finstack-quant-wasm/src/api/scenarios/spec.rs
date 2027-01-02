//! Scenario specification parsing, composition, validation, and template builders.

use crate::utils::input::{invalid_type, js_string, json_text, opt_json_text};
use crate::utils::to_js_err;
use wasm_bindgen::prelude::*;

/// Parse and validate a `ScenarioSpec` argument (object or JSON text).
pub(super) fn scenario_spec(
    value: &JsValue,
    name: &str,
) -> Result<finstack_quant_scenarios::ScenarioSpec, JsValue> {
    finstack_quant_scenarios::ScenarioSpec::from_json(&json_text(value, name)?).map_err(to_js_err)
}

/// Parse an optional configuration for a scenario or horizon calculation.
pub(super) fn parse_config(
    config_json: Option<&JsValue>,
) -> Result<Option<finstack_quant_core::config::FinstackConfig>, JsValue> {
    opt_json_text(config_json, "configJson")?
        .as_deref()
        .map(|json| finstack_quant_core::wire::parse_json(json, "configJson"))
        .transpose()
        .map_err(to_js_err)
}

/// Parse and validate a scenario specification from JSON.
///
/// Returns the validated scenario as a plain JavaScript object.
/// @param jsonStr - `ScenarioSpec` object or JSON text to deserialize and validate; the result is returned as a plain object.
/// @returns Validated structured scenario specification.
/// @throws FinstackError for malformed or schema-incompatible `jsonStr`, a blank scenario ID, multiple time-roll operations, invalid operation identifiers or numeric fields, variant-specific operation violations, or serialization failure.
#[wasm_bindgen(js_name = parseScenarioSpec, unchecked_return_type = "ScenarioSpec")]
pub fn parse_scenario_spec(
    #[wasm_bindgen(js_name = "jsonStr", unchecked_param_type = "JsonInput")] json_str: JsValue,
) -> Result<JsValue, JsValue> {
    crate::utils::to_js_value(&scenario_spec(&json_str, "jsonStr")?)
}

/// Compute the scoped c2 identity of the validated scenario instructions.
/// @param scenarioJson - Scenario object or exact JSON text, including executable operation order.
/// @returns SHA-256 digest scoped to the scenario schema, independent of the opening market.
/// @throws FinstackError for malformed, inadmissible or noncanonicalizable scenario inputs.
#[wasm_bindgen(js_name = scenarioSpecSpecificationIdText)]
pub fn scenario_spec_specification_id_text(
    #[wasm_bindgen(
        js_name = "scenarioJson",
        unchecked_param_type = "ScenarioSpec | string"
    )]
    scenario_json: JsValue,
) -> Result<String, JsValue> {
    scenario_spec(&scenario_json, "scenarioJson")?
        .specification_id()
        .map_err(to_js_err)
}

/// Compose multiple scenario specifications into a single scenario.
///
/// Each input is an intact block, ordered by ascending priority and then
/// input position. An empty array produces a named reference scenario.
/// @param resultId - Exact nonblank identifier for the composed specification.
/// @param specs - Array of ScenarioSpec objects or JSON documents to validate and compose in priority order.
/// @returns Structured composed scenario specification.
/// @throws FinstackError for a blank result identifier, a non-array argument, malformed or schema-incompatible specs, any input spec that fails `ScenarioSpec` validation (blank ID, non-finite numbers, invalid identifiers, tenors or operations; the message identifies the offending item), input specs with mixed `resolution_mode` values, composition that contains more than one time-roll operation, or serialization failure.
#[wasm_bindgen(js_name = composeScenarios, unchecked_return_type = "ScenarioSpec")]
pub fn compose_scenarios(
    #[wasm_bindgen(js_name = "resultId", unchecked_param_type = "string")] result_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly (ScenarioSpec | string)[]")] specs: JsValue,
) -> Result<JsValue, JsValue> {
    let result_id = js_string(&result_id, "resultId")?;
    let specs = specs
        .dyn_into::<js_sys::Array>()
        .map_err(|_| invalid_type("specs", "expected an array of scenario specifications"))?;
    let specs = specs
        .iter()
        .enumerate()
        .map(|(index, spec)| {
            let label = format!("specs[{index}]");
            let json = json_text(&spec, &label)?;
            finstack_quant_scenarios::ScenarioSpec::from_json(&json).map_err(|error| {
                to_js_err(finstack_quant_scenarios::Error::Validation(format!(
                    "{label}: {error}"
                )))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let composed =
        finstack_quant_scenarios::compose_scenarios(&result_id, specs).map_err(to_js_err)?;
    crate::utils::to_js_value(&composed)
}

/// Check scenario structure and return diagnostics without applying market effects.
/// @param json - JSON text in the canonical ScenarioSpec shape.
/// @returns Structural errors, instrument requirements and operation count.
/// @throws FinstackError if the input cannot be decoded into the canonical shape or the report cannot be serialized.
#[wasm_bindgen(js_name = validateScenarioSpecJson, unchecked_return_type = "generated.scenarios.ScenarioValidationReport")]
pub fn validate_scenario_spec_json(
    #[wasm_bindgen(unchecked_param_type = "string")] json: JsValue,
) -> Result<JsValue, JsValue> {
    let json = js_string(&json, "json")?;
    let report = finstack_quant_scenarios::validate_scenario_spec_json(&json).map_err(to_js_err)?;
    crate::utils::to_js_value(&report)
}

/// List stylized event-inspired stress metadata in registry order. Magnitudes do not carry empirical probabilities.
/// @returns Metadata objects in deterministic registry order.
/// @throws FinstackError if the embedded template registry cannot be parsed and validated, or if its metadata cannot be serialized to JSON.
#[wasm_bindgen(js_name = listBuiltinTemplateMetadata, unchecked_return_type = "TemplateMetadata[]")]
pub fn list_builtin_template_metadata() -> Result<JsValue, JsValue> {
    let metadata = finstack_quant_scenarios::list_builtin_template_metadata().map_err(to_js_err)?;
    crate::utils::to_js_value(&metadata)
}

/// Build a scenario spec from a built-in template.
///
/// Returns a structured `ScenarioSpec` object.
/// @param templateId - Identifier of a built-in scenario template in the embedded registry.
/// @returns Validated scenario specification with its ordered component list, document identity and effective market bindings in template_lineage.
/// @throws FinstackError with kind `"not_found"` for an unknown `templateId`, or for a failure to load the embedded registry, a template whose resolved scenario fails validation, or failure to serialize the scenario.
#[wasm_bindgen(js_name = buildFromTemplate, unchecked_return_type = "ScenarioSpec")]
pub fn build_from_template(
    #[wasm_bindgen(js_name = "templateId", unchecked_param_type = "string")] template_id: JsValue,
) -> Result<JsValue, JsValue> {
    let template_id: &str = &js_string(&template_id, "templateId")?;
    let spec = finstack_quant_scenarios::build_from_template(template_id).map_err(to_js_err)?;
    crate::utils::to_js_value(&spec)
}

/// Build a specific component from a built-in composite template.
/// @param templateId - Identifier of a built-in scenario template in the embedded registry.
/// @param componentId - Identifier of a component within the selected composite template.
/// @returns Validated structured scenario specification for the selected component.
/// @throws FinstackError with kind `"not_found"` for an unknown `templateId` or `componentId`, or for a failure to load the embedded registry, a component scenario that fails validation, or failure to serialize the scenario.
#[wasm_bindgen(js_name = buildTemplateComponent, unchecked_return_type = "ScenarioSpec")]
pub fn build_template_component(
    #[wasm_bindgen(js_name = "templateId", unchecked_param_type = "string")] template_id: JsValue,
    #[wasm_bindgen(js_name = "componentId", unchecked_param_type = "string")] component_id: JsValue,
) -> Result<JsValue, JsValue> {
    let template_id: &str = &js_string(&template_id, "templateId")?;
    let component_id: &str = &js_string(&component_id, "componentId")?;
    let spec = finstack_quant_scenarios::build_template_component(template_id, component_id)
        .map_err(to_js_err)?;
    crate::utils::to_js_value(&spec)
}
