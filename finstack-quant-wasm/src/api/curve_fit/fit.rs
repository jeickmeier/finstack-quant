//! `fit`, and the fitted model it returns.

use super::publish::JsPublishedCurve;
use super::spec::load_model_spec;
use crate::utils::input::{from_js_json, invalid_type};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::Error;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::FittedModel;
use wasm_bindgen::prelude::*;

/// A table from a native `TableEnvelope` object or from its JSON text.
///
/// A native object is read directly, so a non-finite number reaches the Rust
/// check that names its column and row; the JSON walker would refuse it
/// first.
fn load_table(value: JsValue, label: &str) -> Result<TableEnvelope, JsValue> {
    if value.is_string() {
        return from_js_json(&value, label);
    }
    if !value.is_object() {
        return Err(invalid_type(
            label,
            "expected a TableEnvelope object or its JSON text",
        ));
    }
    serde_wasm_bindgen::from_value(value)
        .map_err(|error| to_js_err(Error::Validation(format!("{label}: {error}"))))
}

/// A model spec fitted to a table.
///
/// Holds, for every cohort that converged, the prepared terms and the
/// coefficients, and for every declared cohort its diagnostics. It predicts
/// rows of a converged cohort. It is an in-memory handle with no wire form:
/// build it with `fit` and release it with `free()`. `publish` gives the
/// form that is stored and served.
///
/// @example
/// ```typescript
/// import init, { curve_fit } from "finstack-quant-wasm";
/// await init();
/// const duration = [1, 2, 3, 5, 8, 10];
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
///       { name: "spread", data: { type: "float64", values: [52, 54, 56, 60, 66, 70] } },
///       { name: "weight", data: { type: "float64", values: [1, 1, 1, 1, 1, 1] } },
///     ],
///   },
/// );
/// console.log(model.getDiagnostics().cohorts[0].outcome.status); // "converged"
/// const predicted = model.predict({
///   row_count: 2,
///   columns: [{ name: "duration", data: { type: "float64", values: [4, 12] } }],
/// });
/// // A straight line has zero curvature cost. Outside the training range the level stays flat.
/// if (!(predicted.length === 2 && Math.abs(predicted[0] - 58) < 1e-9 && Math.abs(predicted[1] - 70) < 1e-9)) {
///   throw new Error("Unexpected fitted levels in bp");
/// }
/// model.free();
/// ```
#[wasm_bindgen(js_name = FittedModel)]
#[derive(Clone, Debug)]
pub struct JsFittedModel {
    pub(crate) inner: FittedModel,
}

#[wasm_bindgen(js_class = FittedModel)]
impl JsFittedModel {
    /// Predict one value per row, on the response's own scale.
    ///
    /// Each row is predicted from its own cohort's fit: the spline at the
    /// row's `x`, clamped to the range of `x` the cohort was fitted on, plus
    /// the effect of the row's level in each categorical term. A level the
    /// cohort's training rows did not hold contributes zero when the term's
    /// `unseen` policy is `"zero"`.
    ///
    /// @param data - Rows to predict, as a `TableEnvelope` object or its JSON text. The cohort column (when cohorts are independent or joint), the spline's `x` and each categorical's column are read, with the column types `fit` takes. The response and weight columns are not needed, and other columns are ignored.
    /// @returns One prediction per row of `data`, in row order, in the response's unit.
    /// @throws A `FinstackError` of kind `validation` when `data` does not have the shape of a table; a column is absent or has another type; a value is null, non-finite, an empty level or an undeclared cohort; a row's cohort has no converged fit; or a row holds a level its term did not see in training (the cohort's own rows, or the rows of every fitted cohort for a `"shared"` term) and the term's `unseen` policy is `"error"`. The message names the column and the first offending row, counted from zero. A `TypeError` (kind `invalid_type`) when `data` is neither an object nor a string.
    #[wasm_bindgen]
    pub fn predict(
        &self,
        #[wasm_bindgen(unchecked_param_type = "TableEnvelope | string")] data: JsValue,
    ) -> Result<Vec<f64>, JsValue> {
        let table = load_table(data, "data")?;
        self.inner.predict(&table).map_err(to_js_err)
    }

    /// What the fit recorded about each declared cohort and each constraint.
    ///
    /// A comparison that could not be made is listed as skipped with its
    /// reason; it is never dropped silently and never thrown. A constraint
    /// holds at its grid points only. For a `ge` comparison `max_violation`
    /// is the largest miss on a finer grid, made of the comparison's own
    /// points and both ends of each side's supported range, which span the
    /// union of the two ranges, with every interval cut into eight equal
    /// steps. For an `eq` comparison it is the largest miss at the
    /// comparison's own points: an equality says nothing about the curve
    /// away from them, and nothing is measured there.
    ///
    /// @returns `Diagnostics` with one summary per declared cohort, in declared order: its outcome (`converged`, `not_converged`, `unidentified` with the failed check (`distinct_x`: fewer than two distinct `x`; `knots`: under `support` knots, the rows support fewer than three candidates; `pivot`: a solve was rejected), `no_data`, or `solve_failed` with the `failure` (`stopped`: the solver of the constrained fit ended without a fit and without a proof that the constraints cannot hold; `row_outside_tolerance`: its fit left a constraint row outside `control.feasibility_tolerance`, which is absolute and can be below what the arithmetic resolves); a cohort with the outcome `solve_failed` converged without the constraints, is not predicted or published, and the comparisons that name it are skipped), row count, weight sum, Kish effective sample size, `knots` (the knots the cohort's rows give its spline, ascending: the spec's `fixed` knots, or the `support` candidates the rows support; empty for a cohort with no rows), iteration count, effective degrees of freedom, `binding_rows` (the constraint rows that bind at the fit of the cohort's problem, which the degrees of freedom do not subtract; zero when the spec has no constraint), Huber scale and threshold, and smallest scaled Cholesky pivot. A field that does not apply to the cohort is `null`. Beside the summaries, `shared_degrees_of_freedom` is the part of a joint fit's degrees of freedom on the coefficients of its `"shared"` terms, which no cohort's own number counts: zero when no term is shared, and `null` unless the cohort mode is `"joint"` and the fit converged. `constraints` has one summary per plain comparison, in declared order, with every ladder replaced by the comparisons it stands for: the `comparison` itself; its `outcome` (`{ status: "enforced" }`, or `{ status: "skipped", reason }` with the reason `"cohort_not_fitted"`, `"unseen_level"` or `"empty_grid"`); `rows`, one per grid row, each with `high_x` and `low_x` (where the two sides are read, in the units of the spline's `x`), `slack` (`high - low - gap` on the fitting scale), `binding` (the slack is within `control.feasibility_tolerance` of zero and the row holds at least one coefficient) and `multiplier` (the row's Lagrange multiplier at the weights of the final solve; zero for a row that does not bind, and not unique when binding rows depend on one another); and `max_violation` on the fitting scale, `null` when skipped.
    /// @throws If the diagnostics cannot be serialized.
    #[wasm_bindgen(js_name = getDiagnostics, unchecked_return_type = "generated.curve_fit.Diagnostics")]
    pub fn get_diagnostics(&self) -> Result<JsValue, JsValue> {
        to_js_value(self.inner.get_diagnostics())
    }

    /// Publish the fit: the form that is stored and served.
    ///
    /// The result lists every declared cohort in declared order with its
    /// summary, and carries the tabulated curve and the categorical effects
    /// of each cohort that converged. It embeds the spec, so it is read and
    /// stored on its own. Equal fits published with equal dates give equal
    /// JSON.
    ///
    /// @param asOf - Date of the fitted universe, as an ISO `YYYY-MM-DD` string. It is a label carried on the curve: nothing is computed from it. (Python also takes a `datetime.date`.)
    /// @returns The published curve. Release it with `free()`.
    /// @throws A `FinstackError` of kind `validation` when `asOf` is not an ISO calendar date, and a `TypeError` (kind `invalid_type`) when it is not a string.
    #[wasm_bindgen]
    pub fn publish(
        &self,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsPublishedCurve, JsValue> {
        Ok(JsPublishedCurve {
            inner: self.inner.publish(js_date(&as_of, "asOf")?),
        })
    }
}

/// Fit a model spec to a table, one cohort at a time.
///
/// The spec and the whole table are checked before any cohort is fitted.
/// Under the `"independent"` and `"pooled"` cohort modes the cohorts are then
/// fitted one at a time, in the order the spec declares them. Under `"joint"`
/// every cohort with at least two distinct `x` and, under `support` knots, at
/// least three kept knots is fitted in one problem: a
/// `"per_cohort"` term has one set of coefficients per cohort and a
/// `"shared"` term one set for all, estimated from the rows of every fitted
/// cohort, while the Huber scale and threshold stay one per cohort. The fit
/// is a deterministic function of the rows as given, row order included.
/// Nothing is dropped: clean the data before fitting.
///
/// What the data of one cohort cannot support is not an error. A cohort with
/// no rows, a cohort the data cannot identify and a cohort that runs out of
/// iterations each get an outcome in `FittedModel.getDiagnostics()`, and the
/// other cohorts are fitted as usual. So does a cohort whose solve under the
/// constraints does not finish or leaves a constraint row outside
/// `control.feasibility_tolerance`: its outcome is `solve_failed`. The
/// cohorts of a joint fit share one solve, so a rejected pivot, an exhausted
/// iteration budget or a failed solve is the outcome of all of them.
///
/// The spec's constraints are held at their grid points. A problem is first
/// fitted without them. When that fit already satisfies every row it is the
/// result, unchanged to the last bit. Otherwise the fit is the minimizer
/// among the coefficients the rows allow; under the Huber loss the scale and
/// threshold stay the ones the first fit froze, and the reweighted solves of
/// both stages count against the one `max_iterations`. A comparison that
/// names a cohort with no converged fit, a level that cannot be served for
/// its cohort, or a grid with no point gives no rows and is reported as
/// skipped in the diagnostics.
///
/// (Python takes a pandas or Polars DataFrame and converts the columns the
/// spec names; here the caller supplies the typed table.)
///
/// @param spec - `ModelSpec` wire object, or the same as JSON text, checked as `modelSpecNew` checks it.
/// @param data - Training rows, as a `TableEnvelope` object or its JSON text. The spec names every column read: the cohort column (when cohorts are independent or joint), the response, the weights, the spline's `x` and each categorical's column. A numeric column has type `float64` or `nullable_float64`; a cohort or categorical column has type `string` or `nullable_string`. Other columns are ignored. Units are never converted: the response is fitted in the unit it is given in.
/// @returns The fitted model, with one outcome per declared cohort. Release it with `free()`.
/// @throws What `modelSpecNew` throws for `spec`. A `FinstackError` of kind `validation` when `data` does not have the shape of a table; a column the spec names is absent or has another type; or a value is null, non-finite, a weight that is not positive, an empty level or an undeclared cohort. The message names the column and the first offending row, counted from zero. Also of kind `validation` when no coefficients satisfy the constraints or an equality repeats the other equalities and contradicts them, naming the constraint, its two sides and the grid point, and when a stepped grid would have more than 10,000 points; two equalities repeat one another when their rows differ by less than one part in 100,000, as two pins at points a ten-millionth apart do. A `FinstackError` of kind `computation` when the solver's library rejects the program it is handed, which no input is known to cause. A `TypeError` (kind `invalid_type`) when `data` is neither an object nor a string.
#[wasm_bindgen(js_name = curveFit)]
pub fn fit(
    #[wasm_bindgen(unchecked_param_type = "generated.curve_fit.ModelSpec | string")] spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TableEnvelope | string")] data: JsValue,
) -> Result<JsFittedModel, JsValue> {
    let spec = load_model_spec(&spec, "spec")?;
    let table = load_table(data, "data")?;
    finstack_quant_curve_fit::fit(&spec, &table)
        .map(|inner| JsFittedModel { inner })
        .map_err(to_js_err)
}

/// Load fit diagnostics from a native object or its JSON text.
fn load_diagnostics(value: &JsValue) -> Result<finstack_quant_curve_fit::Diagnostics, JsValue> {
    from_js_json(value, "diagnostics")
}

/// One row per declared cohort of a fit's diagnostics, in declared order.
///
/// @param diagnostics - The `Diagnostics` object `FittedModel.getDiagnostics()` returns, or its JSON text.
/// @returns A `TableEnvelope` with `cohort` and `status` (`converged`, `not_converged`, `unidentified`, `no_data` or `solve_failed`); `check` (`distinct_x`, `knots` or `pivot` for an unidentified cohort, else null); `failure` (`stopped` or `row_outside_tolerance` for a failed constrained solve, else null); `observations`; `weight_sum`; `effective_sample_size`; `knots` (the cohort's knots as comma-separated text, ascending); `iterations`; and the nullable `degrees_of_freedom`, `binding_rows`, `scale`, `threshold`, `min_pivot`, `min_curve_value` and `tabulation_error`. (Python: `Diagnostics.get_cohort_rows`, returning an `ArrowTable`.)
/// @throws A `FinstackError` of kind `validation` when `diagnostics` does not match the `Diagnostics` schema, and a `TypeError` (kind `invalid_type`) when it is neither an object nor JSON text.
/// @example
/// ```typescript
/// import init, { curve_fit } from "finstack-quant-wasm";
/// await init();
/// const table = curve_fit.diagnosticsCohortRows({ cohorts: [], shared_degrees_of_freedom: null, constraints: [] });
/// console.log(table.row_count); // 0
/// ```
#[wasm_bindgen(js_name = diagnosticsCohortRows, unchecked_return_type = "TableEnvelope")]
pub fn diagnostics_cohort_rows(
    #[wasm_bindgen(unchecked_param_type = "generated.curve_fit.Diagnostics | string")]
    diagnostics: JsValue,
) -> Result<JsValue, JsValue> {
    let diagnostics = load_diagnostics(&diagnostics)?;
    to_js_value(&diagnostics.get_cohort_rows().map_err(to_js_err)?)
}

/// One row per comparison of the spec's constraints in a fit's diagnostics.
///
/// @param diagnostics - The `Diagnostics` object `FittedModel.getDiagnostics()` returns, or its JSON text.
/// @returns A `TableEnvelope` in the order of `diagnostics.constraints` with `name`; `high` and `low` (the cohort each side reads, null for a constant side); `relation` (`ge` or `eq`); `gap` on the fitting scale; `status` (`enforced` or `skipped`); `reason` (`cohort_not_fitted`, `unseen_level` or `empty_grid` when skipped, else null); `grid_points` and `binding_points` (grid rows and how many bind); and `max_violation` on the fitting scale, null when skipped. (Python: `Diagnostics.get_constraint_rows`, returning an `ArrowTable`.)
/// @throws A `FinstackError` of kind `validation` when `diagnostics` does not match the `Diagnostics` schema, and a `TypeError` (kind `invalid_type`) when it is neither an object nor JSON text.
/// @example
/// ```typescript
/// import init, { curve_fit } from "finstack-quant-wasm";
/// await init();
/// const table = curve_fit.diagnosticsConstraintRows({ cohorts: [], shared_degrees_of_freedom: null, constraints: [] });
/// console.log(table.row_count); // 0
/// ```
#[wasm_bindgen(js_name = diagnosticsConstraintRows, unchecked_return_type = "TableEnvelope")]
pub fn diagnostics_constraint_rows(
    #[wasm_bindgen(unchecked_param_type = "generated.curve_fit.Diagnostics | string")]
    diagnostics: JsValue,
) -> Result<JsValue, JsValue> {
    let diagnostics = load_diagnostics(&diagnostics)?;
    to_js_value(&diagnostics.get_constraint_rows().map_err(to_js_err)?)
}

/// Every grid row of every comparison in a fit's diagnostics.
///
/// @param diagnostics - The `Diagnostics` object `FittedModel.getDiagnostics()` returns, or its JSON text.
/// @returns A `TableEnvelope` in comparison order and then grid order with `name`; `high` and `low` (the cohort each side reads, null for a constant side); `high_x` and `low_x` (where each side is read, in the units of the spline's `x`); `slack` (`high - low - gap` on the fitting scale); `binding`; and `multiplier`. A skipped comparison has no rows. (Python: `Diagnostics.get_constraint_grid_rows`, returning an `ArrowTable`.)
/// @throws A `FinstackError` of kind `validation` when `diagnostics` does not match the `Diagnostics` schema, and a `TypeError` (kind `invalid_type`) when it is neither an object nor JSON text.
/// @example
/// ```typescript
/// import init, { curve_fit } from "finstack-quant-wasm";
/// await init();
/// const table = curve_fit.diagnosticsConstraintGridRows({ cohorts: [], shared_degrees_of_freedom: null, constraints: [] });
/// console.log(table.row_count); // 0
/// ```
#[wasm_bindgen(js_name = diagnosticsConstraintGridRows, unchecked_return_type = "TableEnvelope")]
pub fn diagnostics_constraint_grid_rows(
    #[wasm_bindgen(unchecked_param_type = "generated.curve_fit.Diagnostics | string")]
    diagnostics: JsValue,
) -> Result<JsValue, JsValue> {
    let diagnostics = load_diagnostics(&diagnostics)?;
    to_js_value(&diagnostics.get_constraint_grid_rows().map_err(to_js_err)?)
}
