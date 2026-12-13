//! `ModelSpec`: the declarative model specification.

use crate::utils::input::from_js_json;
use crate::utils::{contract_to_js_err, to_js_err, to_js_value};
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_curve_fit::ModelSpec;
use wasm_bindgen::prelude::*;

/// A checked model spec from JSON text (the strict loader) or from a plain
/// object (the wire shape, then `ModelSpec::validate`).
pub(crate) fn load_model_spec(value: &JsValue, label: &str) -> Result<ModelSpec, JsValue> {
    if let Some(text) = value.as_string() {
        return ModelSpec::from_slice_strict(text.as_bytes(), &LoadLimits::default())
            .map_err(contract_to_js_err);
    }
    let spec: ModelSpec = from_js_json(value, label)?;
    spec.validate().map_err(to_js_err)?;
    Ok(spec)
}

/// Check a model specification and return it in canonical form.
///
/// Mirrors the Python `ModelSpec(...)` constructor for an object (the wire
/// shape, then Rust `ModelSpec::validate`) and `ModelSpec.from_json` for JSON
/// text (Rust `ModelSpec::from_slice_strict` under the default limits of
/// 64 MiB, 96 nested containers and 256 retained findings). Either way the
/// `schema` marker must be exactly `"finstack_quant.curve_fit_spec/1"`, no
/// field is defaulted, and an unknown field is rejected at every level.
///
/// A spec breaks a rule when it has: an empty name; duplicate cohort levels
/// or term names; no spline term or more than one; fixed knots that are not
/// strictly increasing or fewer than three; a penalty kind its term does not
/// take; a hyperparameter that is negative, named but not supplied, or
/// supplied but not named; per-cohort values whose keys are not exactly the
/// declared cohorts; a Huber `multiple` or `floor` that is not positive;
/// `burn_in` not below `max_iterations`; `max_iterations` of zero; or a
/// `tolerance` or `min_pivot` outside `(0, 1)`.
///
/// @param spec - `ModelSpec` wire object, or the same as JSON text.
/// @returns The checked `ModelSpec`, with maps in key order.
/// @throws For an object: a `FinstackError` of kind `validation` when it does
/// not match the wire shape or breaks a rule. For JSON text: a
/// `ContractValidationError` carrying a `report` of findings when the text is
/// malformed, the marker is missing, malformed or unsupported, the document
/// does not match the wire shape, or the spec breaks a rule (code
/// `contract/semantic-invalid`). A `TypeError` (kind `invalid_type`) when
/// `spec` is neither a string nor a plain object.
#[wasm_bindgen(js_name = modelSpecNew, unchecked_return_type = "generated.curve_fit.ModelSpec")]
pub fn model_spec_new(
    #[wasm_bindgen(unchecked_param_type = "generated.curve_fit.ModelSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&load_model_spec(&spec, "spec")?)
}
