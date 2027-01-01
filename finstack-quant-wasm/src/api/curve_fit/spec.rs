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
/// or term names; no spline term or more than one; fixed or candidate knots
/// that are not strictly increasing or fewer than three; a `min_count` of
/// zero; support knots on a `"shared"` spline; a penalty kind its term does
/// not take; a `"shared"` term under a cohort mode other than `"joint"`; a
/// hyperparameter that is negative, named but not supplied, or supplied but
/// not named; per-cohort values whose keys are not exactly the declared
/// cohorts, or that weight a penalty of a `"shared"` term; a Huber
/// `multiple` or `floor` that is not positive;
/// `burn_in` not below `max_iterations`; `max_iterations` of zero; a
/// `tolerance` or `min_pivot` outside `(0, 1)`; a `feasibility_tolerance`
/// that is not positive; or a constraint with an empty or repeated name, two
/// constant sides, a cohort the spec does not declare, two different cohorts
/// under a cohort mode other than `"joint"`, a side or ladder that does not
/// state every categorical term exactly once, an empty level, shares that
/// are negative or do not sum to one within `1e-9`, a grid column that is
/// not the spline's `x`, fixed points that are not strictly increasing or
/// are fewer than the pairing needs, a step that is not positive, or a
/// ladder that repeats a cohort or a level or orders nothing.
///
/// The spline's `knots` are `{ kind: "fixed", values }`, the same knots for
/// every cohort, or `{ kind: "support", candidates, min_count }`, which
/// chooses them for each cohort from where its training rows lie. Each
/// candidate owns the cell of `x` from the midpoint with the candidate below
/// it up to, not including, the midpoint with the one above; the first and
/// last cells are open-ended. A cohort keeps a candidate that lies inside
/// the range of `x` of its rows, ends included, and whose cell holds at
/// least `min_count` of its rows, counted as rows whatever their weights. A
/// cohort that keeps fewer than three is `unidentified` with the check
/// `"knots"`. Support knots need the scope `"per_cohort"`.
/// A tie at a rounded midpoint goes to the upper candidate. A midpoint
/// rounded onto the lower candidate moves to the next binary64 value
/// so that each candidate retains its own coordinate.
///
/// A constraint compares two hypothetical observations on the fitting
/// scale. A side is `{ kind: "row", cohort, effects }`, with one effect per
/// categorical term (`average`, `level` or `mix`), or `{ kind: "constant",
/// value }`. `compare` asks that `high - low` be at least `gap` (`relation`
/// `"ge"`) or equal to it (`"eq"`) at every point of its `grid`, whose
/// points are `fixed` or `stepped` over the `overlap` or the `union` of the
/// two sides' supported ranges (both ends of the span, each end of a side's
/// range and each knot of either side's cohort inside it, and a point every
/// `step`), read at the
/// `same` point on both sides or at `consecutive` points. `ordered_ladder` stands for the `"ge"`
/// comparisons of an order across the cohorts in `across` and, inside each,
/// across the levels in `within` (`null` for cohorts alone, and still
/// written), both lists lowest first.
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
