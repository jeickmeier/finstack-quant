//! Ordered validation, predictive calibration and regularized regression.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Test whether residuals from one forecast contain information from another.
/// @param spec - Frozen forecasts, matched release history and named models on a common quarterly or monthly schedule.
/// @returns Directional regression estimates and evidence for each matched sample. Unverified depths suppress inference.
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
