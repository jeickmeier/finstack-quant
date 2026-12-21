//! Issuer forecasting, structural change and panel dynamics.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Search a regression history for changes in fitted coefficients.
/// @param spec - Chronological responses and design rows, minimum segment support and bootstrap settings for the trimmed scan.
/// @returns Estimated change locations, segment fits and search-adjusted evidence.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = breaks, unchecked_return_type = "generated.econ.BreaksFit")]
pub fn breaks(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BreaksSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::breaks(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a dynamic panel by Arellano–Bond difference GMM.
/// @param spec - Issuer and period keys, outcomes, regressors, instrument lag bounds and estimation settings. Gaps remain missing.
/// @returns Lag and driver slopes, instrument counts, raw sampling covariance and specification tests. A standard error is null if deleting one issuer removes identification of that term. See uncertainty_unavailable for the affected names and reasons.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = dynamicPanel, unchecked_return_type = "generated.econ.DynamicPanelFit")]
pub fn dynamic_panel(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicPanelSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dynamic_panel(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate sector effects and partially pooled issuer intercepts by restricted maximum likelihood.
/// @param spec - Complete observations with stable sector labels and exogenous predictors in consistent units. Include repeated observations and issuer contrasts within sectors.
/// @returns Fixed slopes, squared outcome variances and shrunken issuer effects. The random.competitors list reports other minima within two criterion units that change an offset by at least 0.1 residual standard deviations.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = mixedEffects, unchecked_return_type = "generated.econ.MixedEffectsFit")]
pub fn mixed_effects(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MixedEffectsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::mixed_effects(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate asymmetric responses to increases and decreases in economic drivers.
/// @param spec - Ordered outcome and predictor levels with autoregressive and distributed lag orders measured in periods.
/// @returns Signed response paths, symmetry tests and supported long-run effects in outcome units per driver unit.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = nardl, unchecked_return_type = "generated.econ.NardlFit")]
pub fn nardl(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NardlSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::nardl(&specification(&spec)?).map_err(to_js_err)?)
}

/// Predict outcomes for established and unseen borrowers under partial pooling.
/// @param spec - Live or serialized mixed fit, one predictor row in training order, issuer name and represented sector. Retain the fitted sector for a known issuer.
/// @returns Population and conditional means in outcome units. Unseen issuers receive the population mean without an issuer offset.
/// @throws Error - Throws for invalid labels, sectors, dimensions or estimates, including issuer weights inconsistent with counts and variances at the precision of the 12-digit examples.
#[wasm_bindgen(js_name = predictMixed, unchecked_return_type = "generated.econ.PredictMixedFit")]
pub fn predict_mixed(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictMixedSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_mixed(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate the issuer effects of a mixed-effects fit.
///
/// Free-function twin of Python `econ.mixed_effects_table` (Rust `MixedEffectsFit::to_table`).
/// @param fit - `MixedEffectsFit` returned by `mixedEffects`.
/// @returns `TableEnvelope` with one row per training issuer: `issuer`, `sector`, `count`, `weight` (shrinkage weight) and `offset` (outcome units).
/// @throws Error - Throws if `fit` does not match the `MixedEffectsFit` schema.
#[wasm_bindgen(js_name = mixedEffectsTable, unchecked_return_type = "TableEnvelope")]
pub fn mixed_effects_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MixedEffectsFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::MixedEffectsFit::to_table)
}
