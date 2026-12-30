//! Shock responses, mixed-frequency estimation and multivariate forecasts.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Forecast a vector autoregression with conjugate shrinkage and posterior simulation.
/// @param spec - Observation-major series, lag and prior settings, training scales, predictive horizon, seed and draw count.
/// @returns Posterior estimates, draws, quantiles, stability counts and optional holdout scores. Horizon-major mean cells are null from posterior df minus the series count plus one onward. The forecast_unavailable array gives one reason per unsupported horizon and null otherwise. Draws, quantiles and scores remain available.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = bvar, unchecked_return_type = "generated.econ.BvarFit")]
pub fn bvar(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BvarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::bvar(&specification(&spec)?).map_err(to_js_err)?)
}

/// Forecast conditional covariance using fitted volatility margins and constant or dynamic correlation.
/// @param spec - Aligned decimal returns on consecutive integer dates, common marginal specification and forecast horizon in periods. Set constant for CCC or corrected for Aielli's corrected DCC. Both flags default to false for ordinary DCC and are mutually exclusive. Optional evaluation excludes trailing observations from all estimates and initial states.
/// @returns Fitted margins, persistence, initial correlation target, dated training history, forecasts and optional holdout scores. Matrices are row-major and covariance uses squared decimal returns.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = dcc, unchecked_return_type = "generated.econ.DccFit")]
pub fn dcc(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DccSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dcc(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate monthly latent factors from staggered monthly and quarterly releases.
/// @param spec - Series names, measurement rules, release dates, month ordinals, cutoff, factor count and convergence controls.
/// @returns Fitted loadings, factor dynamics and states using the selected vintage.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = dynamicFactor, unchecked_return_type = "generated.econ.DynamicFactorFit")]
pub fn dynamic_factor(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicFactorSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dynamic_factor(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate changing factor exposures with random-walk coefficients.
/// @param spec - Ordered responses, dated predictors and prior moments. Null observations skip the update.
///   Supplying train_rows fits variances on that prefix. Zero process variance fixes a coefficient,
///   while a positive start allows estimation including a supported optimum at zero.
/// @returns Filtered and retrospective smoothed exposures and one-step predictions with strictly positive measurement noise.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = dynamicRegression, unchecked_return_type = "generated.econ.DynamicRegressionFit")]
pub fn dynamic_regression(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicRegressionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dynamic_regression(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate error correction around a fitted pairwise long-run relationship.
/// @param spec - Aligned chronological levels, deterministic terms, lag settings and forecast inputs in original units.
/// @returns Equilibrium residuals, adjustment speed and short-run responses with forecast evidence.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = ecm, unchecked_return_type = "generated.econ.EcmFit")]
pub fn ecm(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EcmSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::ecm(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a target from the information available at a supplied cutoff.
/// @param spec - Mixed-frequency factor specification, target series name and target month ordinal. Quarter ends use month three of the quarter.
/// @returns Target estimate and conditional variance in original and squared units with release evidence.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = factorNowcast, unchecked_return_type = "generated.econ.FactorNowcastFit")]
pub fn factor_nowcast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FactorNowcastSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::factor_nowcast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate responses at successive horizons after a dated shock.
/// @param spec - Dated observations, shock and outcome units, lags, horizons and inference settings. Supply the current state on each row. Rust uses the preceding period.
/// @returns Horizon-specific responses per unit shock, sample support and uncertainty. Unsupported tests and bands are null with a reason.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = localProjection, unchecked_return_type = "generated.econ.ProjectionFit")]
pub fn local_projection(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LocalProjectionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::local_projection(&specification(&spec)?).map_err(to_js_err)?)
}

/// Explain a factor nowcast revision between two vintages.
/// @param spec - Target nowcast request and earlier information cutoff in the same release calendar.
/// @returns Changes attributable to historical revisions, incoming observations and model refitting in target units.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = news, unchecked_return_type = "generated.econ.NewsFit")]
pub fn news(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NewsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::news(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate responses to shocks across issuers with fixed effects.
/// @param spec - Labelled panel observations on a common period grid, shocks, controls and projection settings. Supply the current state on each row. Rust uses the preceding period.
/// @returns Responses in outcome units per shock unit and dependence-aware inference by horizon. Unsupported tests and bands are null with a reason.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = panelProjection, unchecked_return_type = "generated.econ.ProjectionFit")]
pub fn panel_projection(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PanelProjectionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::panel_projection(&specification(&spec)?).map_err(to_js_err)?)
}

/// Fit a two-state Markov switching regression with changing means and variances.
/// @param spec - Chronological response levels, explanatory rows, lag count and initial training length (`train_rows`). Supports intercept-only series with `names: []`, `x: []`, `lags: 0`.
/// @returns State estimates ordered by increasing conditional mean at training averages (variance breaking ties), expected durations in periods, transition probabilities, and predicted, filtered (non-lookahead), and retrospective smoothed (full-sample including holdout) probabilities.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = regime, unchecked_return_type = "generated.econ.RegimeFit")]
pub fn regime(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RegimeSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::regime(&specification(&spec)?).map_err(to_js_err)?)
}

/// Fit a threshold regression by searching admissible sample splits.
/// @param spec - Ordered outcomes and threshold design, with lag and trimming constraints to preserve regime support.
/// @returns Selected threshold, regime coefficients and fit diagnostics.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = threshold, unchecked_return_type = "generated.econ.ThresholdFit")]
pub fn threshold(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ThresholdSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::threshold(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a reduced-rank vector error correction model.
/// @param spec - `levels` as one row per consecutive date (oldest first) with one value per series in `system.names` order, plus the lag order, cointegrating rank and forecast horizon in periods.
/// @returns Cointegrating relations, adjustment coefficients, short-run dynamics and level forecasts.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = vecm, unchecked_return_type = "generated.econ.VecmFit")]
pub fn vecm(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VecmSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::vecm(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate VECM level forecasts: one row per step ahead.
///
/// Free-function twin of Python `econ.vecm_table` (Rust `VecmFit::to_table`).
/// @param fit - `VecmFit` returned by `vecm`.
/// @returns `TableEnvelope` with columns `step` (from one) and one column per series label holding the forecast level in original units; no rows when the forecast is withheld.
/// @throws Error - Throws if `fit` does not match the `VecmFit` schema, the forecasts are not whole rows of the series, or a series is named `step`.
#[wasm_bindgen(js_name = vecmTable, unchecked_return_type = "TableEnvelope")]
pub fn vecm_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VecmFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::VecmFit::to_table)
}

/// Tabulate the release contributions of a nowcast news decomposition.
///
/// Free-function twin of Python `econ.news_table` (Rust `NewsFit::to_table`).
/// @param fit - `NewsFit` returned by `news`.
/// @returns `TableEnvelope` with one row per changed cell: `id`, `previous_id` (null for a new observation), `surprise`, `weight` and `impact` (target units).
/// @throws Error - Throws if `fit` does not match the `NewsFit` schema.
#[wasm_bindgen(js_name = newsTable, unchecked_return_type = "TableEnvelope")]
pub fn news_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NewsFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::NewsFit::to_table)
}

/// Tabulate the release used for each month and series of a dynamic factor fit.
///
/// Free-function twin of Python `econ.dynamic_factor_table` (Rust `DynamicFactorFit::to_table`).
/// @param fit - `DynamicFactorFit` returned by `dynamicFactor`.
/// @returns `TableEnvelope` with `month` (monthly ordinal from `first_month`) and one nullable text column per series in `names` order holding the release id.
/// @throws Error - Throws if `fit` does not match the `DynamicFactorFit` schema, the ids are not whole months, or a series is named `month`.
#[wasm_bindgen(js_name = dynamicFactorTable, unchecked_return_type = "TableEnvelope")]
pub fn dynamic_factor_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicFactorFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DynamicFactorFit::to_table)
}

/// Tabulate mean holdout losses of a DCC fit against its benchmarks.
///
/// Free-function twin of Python `econ.dcc_scores_table` (Rust `DccFit::to_scores_table`).
/// @param fit - `DccFit` returned by `dcc`.
/// @returns `TableEnvelope` with one row per covariance model (`model`, `ewma`, `shrinkage`, `historical`): `model`, `periods`, mean `qlike` and mean `negative_log_score` (null without a holdout).
/// @throws Error - Throws if `fit` does not match the `DccFit` schema or a loss is nonfinite.
#[wasm_bindgen(js_name = dccScoresTable, unchecked_return_type = "TableEnvelope")]
pub fn dcc_scores_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DccFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DccFit::to_scores_table)
}

/// Tabulate two-state probabilities by modeled row, starting after the lag history.
/// @param fit - Complete RegimeFit record with the original ordering and units.
/// @returns A TableEnvelope of two-state probabilities by modeled row, starting after the lag history.
/// @throws Error - Throws for a malformed RegimeFit or incompatible table dimensions.
#[wasm_bindgen(js_name = regimeTable, unchecked_return_type = "TableEnvelope")]
pub fn regime_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RegimeFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::RegimeFit::to_table)
}
