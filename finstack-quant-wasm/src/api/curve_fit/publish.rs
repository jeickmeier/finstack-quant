//! The published curve: the stored and served form of a fit.

use crate::utils::date::date_to_iso;
use crate::utils::input::{from_js_json, json_text};
use crate::utils::{contract_to_js_err, to_js_err, to_js_value};
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_curve_fit::{CurveQuery, PublishedCurve};
use wasm_bindgen::prelude::*;

/// The curves of one fit, as served and as stored.
///
/// A published curve lists every cohort the spec declares, in declared
/// order, each with the fit's summary. A cohort that converged also carries
/// its base curve, tabulated at nodes, and the effect of every level of
/// every categorical term. The value embeds the spec that produced it, so it
/// is read on its own: `value` never needs the training data. It is the
/// persisted form of a fit, under the contract
/// `finstack_quant.curve_fit_published_curve/1`; equal fits published with
/// equal dates give equal JSON.
///
/// The nodes are every knot of the cohort (under `support` knots, the
/// candidates it kept), plus each end of the cohort's range of `x` that is
/// not within `1e-6` of the node span of a node already present.
/// In exact arithmetic, natural cubic interpolation through these nodes
/// reproduces the fitted spline inside the range. Outside it the curve is
/// flat. A range end just beyond the merge tolerance of a knot can amplify
/// rounding errors. The cohort's `tabulation_error` reports the largest
/// sampled difference between the served and fitted base curves in the
/// response's unit.
///
/// Build one with `FittedModel.publish` or load one with
/// `PublishedCurve.fromJson`, and release it with `free()`.
///
/// @example
/// ```typescript
/// import init, { curve_fit } from "finstack-quant-wasm";
/// await init();
/// const duration = [1, 2, 3, 5, 8, 10];
/// const currency = ["USD", "EUR", "USD", "EUR", "USD", "EUR"];
/// const model = curve_fit.fit(
///   {
///     schema: "finstack_quant.curve_fit_spec/1",
///     cohort: { mode: "pooled", label: "ALL" },
///     response: { column: "spread", transform: "identity", unit: "bp" },
///     weights: { kind: "raw", column: "weight" },
///     terms: [
///       {
///         kind: "spline",
///         name: "base",
///         x: "duration",
///         basis: "natural_cubic",
///         knots: { kind: "fixed", values: [1, 5, 10] },
///         scope: "per_cohort",
///         penalties: [{ kind: "curvature", weight: "lambda" }],
///       },
///       { kind: "categorical", name: "currency", column: "currency", unseen: "zero", scope: "per_cohort", penalties: [] },
///     ],
///     loss: { kind: "squared" },
///     search: { kind: "fixed", values: { lambda: { scalar: 1 } } },
///     control: {
///       tolerance: 1e-8, max_iterations: 50, min_pivot: 1e-10,
///       feasibility_tolerance: 1e-9,
///     },
///     constraints: [],
///   },
///   {
///     row_count: 6,
///     columns: [
///       { name: "duration", data: { type: "float64", values: duration } },
///       { name: "currency", data: { type: "string", values: currency } },
///       {
///         name: "spread",
///         data: { type: "float64", values: [48, 58, 52, 64, 62, 74] },
///       },
///       { name: "weight", data: { type: "float64", values: [1, 1, 1, 1, 1, 1] } },
///     ],
///   },
/// );
/// const curve = model.publish("2026-06-30");
/// model.free();
/// // The exact line fit has centered currency effects of +4 and -4 bp and flat tails.
/// if (!(Math.abs(curve.value({ cohort: "ALL", x: 4, levels: {} }) - 58) < 1e-9 &&
///       Math.abs(curve.value({ cohort: "ALL", x: 4, levels: { currency: "EUR" } }) - 62) < 1e-9 &&
///       Math.abs(curve.value({ cohort: "ALL", x: 4, levels: { currency: "USD" } }) - 54) < 1e-9 &&
///       Math.abs(curve.value({ cohort: "ALL", x: 25, levels: {} }) - 70) < 1e-9)) {
///   throw new Error("Unexpected published levels in bp");
/// }
/// console.log(curve.getCurveRows().row_count); // 3
/// console.log(curve.getEffectRows().row_count); // 2
/// console.log(curve.asOf, curve.cohorts[0].summary.outcome.status); // "2026-06-30" "converged"
/// const loaded = curve_fit.PublishedCurve.fromJson(curve.toJson());
/// console.log(loaded.toJson() === curve.toJson()); // true
/// loaded.free();
/// curve.free();
/// ```
#[wasm_bindgen(js_name = PublishedCurve)]
#[derive(Clone, Debug)]
pub struct JsPublishedCurve {
    pub(crate) inner: PublishedCurve,
}

#[wasm_bindgen(js_class = PublishedCurve)]
impl JsPublishedCurve {
    /// Strictly load a published curve from its JSON.
    ///
    /// Runs the Rust `PublishedCurve::from_slice_strict` contract loader
    /// under the default limits of 64 MiB, 96 nested containers and 256
    /// retained findings. The `schema` marker must be exactly
    /// `"finstack_quant.curve_fit_published_curve/1"`, an unknown field is
    /// rejected at every level, and the value must be one a fit can have
    /// published.
    ///
    /// @param json - A `PublishedCurve` wire object, or the same as JSON text.
    /// @returns The loaded, checked curve. Release it with `free()`.
    /// @throws A `ContractValidationError` carrying a `report` of findings when the JSON is malformed; the marker is missing, malformed or unsupported; the document does not match the wire shape; or (code `contract/semantic-invalid`) the embedded spec breaks one of its rules, the cohorts are not the spec's declared cohorts in declared order, a cohort has a curve without having converged or has converged without a curve, a range is not finite with `x_min` below `x_max`, a curve has fewer than three nodes or nodes that are not finite and strictly ascending in `x`, or an effect names no categorical term of the spec, has an empty level or a non-finite value, or is out of term and level order. The same error with code `limit_exceeded` when the input exceeds the byte or depth limit. A `TypeError` (kind `invalid_type`) when `json` is neither a string nor a plain object, or holds a value JSON cannot represent.
    #[wasm_bindgen(js_name = fromJson)]
    pub fn from_json(
        #[wasm_bindgen(unchecked_param_type = "generated.curve_fit.PublishedCurve | string")]
        json: JsValue,
    ) -> Result<JsPublishedCurve, JsValue> {
        let text = json_text(&json, "json")?;
        PublishedCurve::from_slice_strict(text.as_bytes(), &LoadLimits::default())
            .map(|inner| Self { inner })
            .map_err(contract_to_js_err)
    }

    /// Serialize to the canonical JSON that `PublishedCurve.fromJson` loads.
    ///
    /// @returns JSON text with the keys `schema`, `as_of` (an ISO `YYYY-MM-DD` date), `spec`, `cohorts`, `shared_degrees_of_freedom` and `constraints`. Maps are written in key order and floats in their shortest exact form, so equal curves give equal text and loading it gives an equal curve.
    /// @throws If the curve cannot be serialized.
    #[wasm_bindgen(js_name = toJson)]
    pub fn to_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.inner).map_err(to_js_err)
    }

    /// Date of the fitted universe, as given to `FittedModel.publish`.
    ///
    /// @returns The date as an ISO `YYYY-MM-DD` string. It is a label carried on the curve: nothing is computed from it. (Python returns a `datetime.date`.)
    #[wasm_bindgen(getter, js_name = asOf)]
    pub fn as_of(&self) -> String {
        date_to_iso(self.inner.as_of)
    }

    /// The spec the curves were fitted from.
    ///
    /// @returns The embedded `ModelSpec`. Reading a value takes the response transform, the unit label and each term's `unseen` policy from it.
    /// @throws If the spec cannot be serialized.
    #[wasm_bindgen(getter, unchecked_return_type = "generated.curve_fit.ModelSpec")]
    pub fn spec(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.spec)
    }

    /// One entry per declared cohort, in the order the spec declares them.
    ///
    /// @returns `PublishedCohort` wire objects: each has `summary` (the cohort's diagnostics entry, with the label under `cohort`) and `curve`, which is `null` unless the cohort converged. A curve has `x_min` and `x_max` (the range of `x` the cohort was fitted on, outside which the curve is flat), `nodes` (`{ x, value }` in ascending `x`: the base curve in the response's unit at the weighted-average mix of the rows each categorical term was fitted on) and `effects` (`{ term, level, value }` in term order and then level order: each level's offset from the base curve on the fitting scale).
    /// @throws If the cohorts cannot be serialized.
    #[wasm_bindgen(
        getter,
        unchecked_return_type = "generated.curve_fit.PublishedCohort[]"
    )]
    pub fn cohorts(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.cohorts)
    }

    /// Degrees of freedom of a joint fit that lie on its shared terms.
    ///
    /// @returns The number the fit's `Diagnostics` report as `shared_degrees_of_freedom`: the part of the effective degrees of freedom on the coefficients of `shared` terms, which no cohort's summary counts, and zero when the spec shares no term. `undefined` unless the cohort mode is `joint` and the fit converged; the JSON form holds `null` there. It is a diagnostic: reading a value does not use it. (Python returns `None` where this returns `undefined`.)
    #[wasm_bindgen(getter, js_name = sharedDegreesOfFreedom)]
    pub fn shared_degrees_of_freedom(&self) -> Option<f64> {
        self.inner.shared_degrees_of_freedom
    }

    /// Whether the fit was held to each comparison of the spec's constraints.
    ///
    /// @returns `PublishedConstraint` wire objects, one per plain comparison of the spec's constraints in declared order, with each ladder replaced by the comparisons it stands for; empty when the spec has no constraint. Each has `comparison` (the comparison itself: `name`, `high`, `low`, `grid`, `relation`, `gap`), `outcome` (`{ status: "enforced" }`, or `{ status: "skipped", reason }` with the reason `cohort_not_fitted`, `unseen_level` or `empty_grid`) and `max_violation`. This is the largest miss of the served curves on the fitting scale, measured on a finer grid over the union of the two ranges under `ge` and as an absolute difference at the comparison's own pairs under `eq`. It can exceed the solver's feasibility tolerance even at a grid point due to interpolation error. It is `null` for a skipped comparison. A comparison requires local observations of every named level, even for shared effects.
    /// @throws If the entries cannot be serialized.
    #[wasm_bindgen(
        getter,
        unchecked_return_type = "generated.curve_fit.PublishedConstraint[]"
    )]
    pub fn constraints(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.constraints)
    }

    /// Read the curve at one point, in the response's own unit.
    ///
    /// The cohort's base curve is read at `x`, clamped to the range of `x`
    /// the cohort was fitted on, by natural cubic interpolation through the
    /// nodes. The effect of each level the query names is added, and the
    /// result is taken back to the response's scale. A shared term includes
    /// levels observed in any fitted cohort. Interpolation through the
    /// published nodes can differ numerically from `FittedModel.predict`,
    /// which uses the fitted coefficients.
    ///
    /// Every call rebuilds the interpolation from the cohort's nodes, at a
    /// cost that grows with the cube of the node count: about a microsecond
    /// for ten nodes and a tenth of a millisecond for sixty.
    ///
    /// @param query - `CurveQuery` wire object `{ cohort, x, levels }` with all three keys present, or the same as JSON text. A term `levels` omits contributes zero, so the value is at the weighted-average mix of the rows that term was fitted on; `{}` asks for the base curve. A level the cohort's curve lists no effect for contributes zero when its term's `unseen` policy is `"zero"`.
    /// @returns The curve's value, in the response's unit.
    /// @throws A `FinstackError` of kind `not_found` when the curve lists no cohort of that label; the query names a term that is not a categorical term of the spec; or it names a level the cohort's curve lists no effect for, in a term whose `unseen` policy is `"error"`. A `FinstackError` of kind `validation` when the cohort is listed without a curve because it did not converge, with its outcome in the message; or `query` does not have the `CurveQuery` shape, an unknown key included. A `TypeError` (kind `invalid_type`) when `query` is neither a string nor a plain object, or holds a value JSON cannot carry, a non-finite `x` included.
    #[wasm_bindgen]
    pub fn value(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.curve_fit.CurveQuery | string")]
        query: JsValue,
    ) -> Result<f64, JsValue> {
        let query: CurveQuery = from_js_json(&query, "query")?;
        self.inner.value(&query).map_err(to_js_err)
    }

    /// Every node of every published cohort as rows.
    ///
    /// The rows are a view for stores that keep rows. They do not hold the
    /// range of `x`, the transform or the `unseen` policies, so a
    /// `PublishedCurve` is not rebuilt from them: store `toJson()` for that.
    ///
    /// @returns `TableEnvelope` with columns `cohort` (string), `x` and `value` (float64, the value in the response's unit), in cohort order and then ascending `x`. A cohort that did not converge has no rows. (Python returns an `ArrowTable`.)
    /// @throws If the table cannot be assembled or serialized, which a curve built by a fit or loaded by `fromJson` does not cause.
    #[wasm_bindgen(js_name = getCurveRows, unchecked_return_type = "TableEnvelope")]
    pub fn get_curve_rows(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.get_curve_rows().map_err(to_js_err)?)
    }

    /// Every categorical effect of every published cohort as rows.
    ///
    /// @returns `TableEnvelope` with columns `cohort`, `term` and `level` (string), `value` (float64, the level's offset from the base curve on the fitting scale) and `unit` (string, the response's unit label on every row), in cohort order, then term order, then level order. A cohort that did not converge has no rows, and a spec with no categorical term gives an empty table. (Python returns an `ArrowTable`.)
    /// @throws If the table cannot be assembled or serialized, which a curve built by a fit or loaded by `fromJson` does not cause.
    #[wasm_bindgen(js_name = getEffectRows, unchecked_return_type = "TableEnvelope")]
    pub fn get_effect_rows(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.get_effect_rows().map_err(to_js_err)?)
    }
}
