//! Ordered validation, predictive calibration and regularized regression.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Test whether residuals from one forecast contain information from another.
/// @param spec - Frozen forecasts, matched release history and named models on a common fiscal ordinal schedule.
/// @returns Directional regression estimates and evidence for each matched sample, including Holm step-down `adjusted_p_value` across each group's available tests. Unverified depths suppress inference.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = encompassing, unchecked_return_type = "generated.econ.EncompassingFit")]
pub fn encompassing(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EncompassingSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::encompassing(&specification(&spec)?).map_err(to_js_err)?)
}

/// Build chronological training and validation folds with an issuer holdout.
/// @param spec - Observation periods, outcome ends and publication dates on one ordinal grid, validation origins, holdout names and gap in periods.
/// @returns Original training and validation row positions and exclusions for each cutoff.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = folds, unchecked_return_type = "generated.econ.FoldsFit")]
pub fn folds(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FoldsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::folds(&specification(&spec)?).map_err(to_js_err)?)
}

/// Identify models retained by a range test for equal predictive accuracy.
/// @param spec - Named forecasts, outcomes, confidence level and block bootstrap settings. Block lengths count consecutive origins.
/// @returns Model elimination sequence and retained competitors on matched dates, or reasons the test is unavailable.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = modelConfidenceSet, unchecked_return_type = "generated.econ.ModelConfidenceSetFit")]
pub fn model_confidence_set(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ModelConfidenceSetSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::model_confidence_set(&specification(&spec)?).map_err(to_js_err)?)
}

/// Select a ridge, lasso or elastic net regression on ordered validation folds.
/// @param spec - Row-aligned predictors and outcomes, fold settings, mixing fraction from zero for ridge to one for lasso, penalties and training-only imputation choice.
/// @returns Validation errors and a refitted model with original-unit coefficients and training transformations.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = penalized, unchecked_return_type = "generated.econ.PenalizedFit")]
pub fn penalized(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PenalizedSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::penalized(&specification(&spec)?).map_err(to_js_err)?)
}

/// Apply a fitted penalized regression to new observations.
/// @param spec - Saved model, matching column names and new rows in training units. Missing cells require fitted imputation.
/// @returns Predictions in response units in input order.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = predictPenalized, unchecked_return_type = "generated.econ.PredictPenalizedFit")]
pub fn predict_penalized(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictPenalizedSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_penalized(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate asymmetric forecast bounds from comparable earlier errors.
/// @param spec - A forecast archive for one model, current schedule identifier, comparable month masks and lags, window and minimum sample sizes.
/// @returns Original and calibrated intervals in outcome units with support counts and missing-result reasons.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = recalibrate, unchecked_return_type = "generated.econ.RecalibrateFit")]
pub fn recalibrate(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RecalibrateSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::recalibrate(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a penalized fit's path: one row per penalty, strongest first.
///
/// Free-function twin of Python `econ.penalized_table` (Rust `PenalizedFit::to_table`).
/// @param fit - `PenalizedFit` returned by `penalized`.
/// @returns `TableEnvelope` with columns `lambda`, `selected`, `validation_mse` (null without validation), `objective`, `intercept` and one slope column per predictor in `model.names` order.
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
/// @param fit - `EncompassingFit` returned by `encompassing`.
/// @returns `TableEnvelope` with one row per group and model pair: `group`, `baseline`, `challenger`, `intercept`, `slope`, `std_error`, `p_value`, `adjusted_p_value` (Holm within the group) and `unavailable`.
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
/// @param fit - `ModelConfidenceSetFit` returned by `modelConfidenceSet`.
/// @returns `TableEnvelope` with one row per group and range test: `group`, `step` (from one), `statistic`, `p_value`, `adjusted_p_value` and `eliminated` (null when the test stopped).
/// @throws Error - Throws if `fit` does not match the `ModelConfidenceSetFit` schema.
#[wasm_bindgen(js_name = modelConfidenceSetTable, unchecked_return_type = "TableEnvelope")]
pub fn model_confidence_set_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ModelConfidenceSetFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ModelConfidenceSetFit::to_table)
}
