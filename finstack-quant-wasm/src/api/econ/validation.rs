//! Ordered validation, predictive calibration and regularized regression.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Test whether residuals from one forecast contain information from another.
/// @param spec - Set `evaluation` to an `evaluateForecasts` archive with at least two distinct models in comparison order, scheduled predictions and actuals in common target units. Release policy and inclusive `as_of` day since 1970-01-01 determine the response. Identify base releases known at issue for inference. All pairs use the dates matched across every model, independent of loss choice and cohort bootstrap.
/// @returns For each ordered pair, regress actual minus baseline on a constant and challenger minus baseline. The slope test uses Bartlett HAC with verified depth minus one lags and reports raw and within-group Holm probabilities. Inspect `unavailable` for unsupported tests even when coefficients exist.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for malformed forecast records, inconsistent dates or release references, excessive work or overflow in matched errors.
/// @see Harvey, Leybourne and Newbold (1998). Tests for Forecast Encompassing. https://doi.org/10.1080/07350015.1998.10524759
/// @see Holm (1979). Step-down procedure. https://www.jstor.org/stable/4615733
#[wasm_bindgen(js_name = encompassing, unchecked_return_type = "generated.econ.EncompassingFit")]
pub fn encompassing(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EncompassingSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::encompassing(&specification(&spec)?).map_err(to_js_err)?)
}

/// Build chronological training and validation folds with an issuer holdout.
/// @param spec - Supply nonempty `rows` with unique entity and decision period pairs on one integer grid. Set `through` to the last outcome period and `available` to its release period or null if pending. List strictly increasing `origins` through the inclusive scoring cutoff `as_of`, or [] for refit alone. Training ends at origin minus one minus `gap` (default zero). Optional positive `window` limits history in periods. Optional `holdouts` exclude named entities from training and validation.
/// @returns Zero-based input indices for training, purged, validation and pending rows per origin, plus all reserved rows and a final refit partition through `as_of` without the gap. Empty partitions are allowed.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for empty or duplicate decisions, dates violating period <= through <= available, unknown or repeated holdouts, invalid origins, gap or window, or excessive workspace.
/// @see Hyndman and Athanasopoulos (2021). Forecasting: Principles and Practice, 3rd ed. https://otexts.com/fpp3/
#[wasm_bindgen(js_name = folds, unchecked_return_type = "generated.econ.FoldsFit")]
pub fn folds(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FoldsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::folds(&specification(&spec)?).map_err(to_js_err)?)
}

/// Identify models retained by a range test for equal predictive accuracy.
/// @param spec - Set coverage `level` in (0, 1) and supply an `evaluateForecasts` archive in `evaluation` with at least two models, absolute (default) or squared loss and a mandatory moving-block `bootstrap`. Use an unsigned 32-bit seed, at least two replications and positive `block_length` in fiscal periods covering the common verified depth. Require consecutive matched origins spanning at least two blocks per group.
/// @returns Sequential studentized range tests and surviving names in input order. Every step uses the same dates. Ties follow input pair order. Gaps, unsupported depth, too few blocks or unresolved losses yield an empty retained list and an `unavailable` reason.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid forecast archives, missing or invalid bootstrap settings, invalid coverage, excessive work or arithmetic overflow.
/// @see Hansen, Lunde and Nason (2011). The Model Confidence Set. https://doi.org/10.3982/ECTA5771
#[wasm_bindgen(js_name = modelConfidenceSet, unchecked_return_type = "generated.econ.ModelConfidenceSetFit")]
pub fn model_confidence_set(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ModelConfidenceSetSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::model_confidence_set(&specification(&spec)?).map_err(to_js_err)?)
}

/// Select a ridge, lasso or elastic net regression on ordered validation folds.
/// @param spec - Supply a `folds` specification in `splits` with one `x` row and `y` value per split record, including holdouts. List distinct predictor names in column order and omit the intercept. Use original units. Only unused responses may be null. Set `impute` (default false) to fill null predictors with training means. Set `alpha` from zero (ridge) to one (lasso) and supply strictly decreasing positive `lambdas` on standardized slopes with the response unscaled. Use one penalty without validation origins.
/// @returns Partitions and refitted path with zero-based `selected` index minimizing equal-fold average validation MSE, preferring stronger penalties on ties. The selected model stores original-unit coefficients and any fitted imputation means.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid splits, labels, shapes, missing required values, empty training columns, fewer than two training outcomes, empty validation folds, invalid penalties, nonconvergence or numerical failure.
/// @see Friedman, Hastie and Tibshirani (2010). Regularization Paths for Generalized Linear Models via Coordinate Descent. https://doi.org/10.18637/jss.v033.i01
#[wasm_bindgen(js_name = penalized, unchecked_return_type = "generated.econ.PenalizedFit")]
pub fn penalized(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PenalizedSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::penalized(&specification(&spec)?).map_err(to_js_err)?)
}

/// Apply a fitted penalized regression to new observations.
/// @param spec - Supply the selected `model` from `penalized`, its `names` in exact training order and one or more `x` rows in original predictor units without an intercept. Null predictors require saved training means.
/// @returns One conditional mean per row in `mean`, in response units and input order. Saved imputation means stay fixed.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid model coefficients or means, mismatched names or row widths, empty observations, missing predictors without imputation or arithmetic overflow.
#[wasm_bindgen(js_name = predictPenalized, unchecked_return_type = "generated.econ.PredictPenalizedFit")]
pub fn predict_penalized(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictPenalizedSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_penalized(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate asymmetric forecast bounds from comparable earlier errors.
/// @param spec - Supply a one-model `archive` without bootstrap, `as_of` equal to the current cutoff in days since 1970-01-01, the current `schedule_id`, one `vintages` record per schedule and `2 <= min_errors <= window`. Prior outcomes must match issuer, target, units, scenario, slot, cohort, horizon and post-close status. Require verified base releases at equal step depth, matching feed names, three-month masks and positive quarterly lags, and uncrossed quantiles with matching tail availability. Without P10 and P90 the point supplies both endpoints.
/// @returns Original forecast, optional central 80% adjusted bounds in target units, and paired zero-based schedule `rows` and `actual_rows`, oldest first. An ineligible current forecast, insufficient support or a crossing adjustment yields null `adjusted` and an `unavailable` reason.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for malformed archives, a missing current attempt, invalid windows, inconsistent cutoffs, missing vintage records, duplicate feed names or arithmetic overflow.
/// @see Hyndman and Fan (1996). Sample Quantiles in Statistical Packages. https://robjhyndman.com/publications/quantiles/
#[wasm_bindgen(js_name = recalibrate, unchecked_return_type = "generated.econ.RecalibrateFit")]
pub fn recalibrate(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RecalibrateSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::recalibrate(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a penalized fit's path: one row per penalty, strongest first.
///
/// Free-function twin of Python `econ.penalized_table` (Rust `PenalizedFit::to_table`).
/// @param fit - `PenalizedFit` returned by `penalized`. Keep the full regularization path and its selected index together. The selected model alone omits the other penalties.
/// @returns `TableEnvelope` with columns `lambda`, `selected`, `validation_mse` (equal-fold mean in squared outcome units, null without validation), `objective`, `intercept` and one slope per predictor in `model.names` order. Coefficients use original units.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `PenalizedFit` schema, a path point does not hold one slope per predictor, or a predictor repeats a key column.
#[wasm_bindgen(js_name = penalizedTable, unchecked_return_type = "TableEnvelope")]
pub fn penalized_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PenalizedFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::PenalizedFit::to_table)
}

/// Tabulate forecast encompassing tests: one row per group and ordered model pair.
///
/// Free-function twin of Python `econ.encompassing_table` (Rust `EncompassingFit::to_table`).
/// @param fit - `EncompassingFit` returned by `encompassing`. Each group contains ordered baseline and challenger comparisons, including pairs for which inference was unavailable.
/// @returns `TableEnvelope` with one row per group and model pair: `group`, `baseline`, `challenger`, `intercept`, `slope`, `std_error`, `p_value`, `adjusted_p_value` (Holm within the group) and `unavailable`.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `EncompassingFit` schema.
#[wasm_bindgen(js_name = encompassingTable, unchecked_return_type = "TableEnvelope")]
pub fn encompassing_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EncompassingFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::EncompassingFit::to_table)
}

/// Tabulate the elimination steps of a model confidence set.
///
/// Free-function twin of Python `econ.model_confidence_set_table` (Rust `ModelConfidenceSetFit::to_table`).
/// @param fit - `ModelConfidenceSetFit` returned by `modelConfidenceSet`. Each group supplies its own range tests in elimination order. Preserve the final stopping decision when no model was removed.
/// @returns `TableEnvelope` with one row per group and range test: `group`, `step` (from one), `statistic`, `p_value`, `adjusted_p_value` and `eliminated` (null when the test stopped).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `ModelConfidenceSetFit` schema.
#[wasm_bindgen(js_name = modelConfidenceSetTable, unchecked_return_type = "TableEnvelope")]
pub fn model_confidence_set_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ModelConfidenceSetFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ModelConfidenceSetFit::to_table)
}
