//! Persistence, cointegration and spread diagnostics.

use super::input::{matrix, numbers, specification, usize_vector};
use crate::utils::input::js_f64;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Test the null of stationarity around a level or linear trend.
/// @param y - Finite equally spaced consecutive levels, oldest first, in common units.
/// @param spec - Regression "constant" for level stationarity or "trend" for trend stationarity and the Bartlett bandwidth in periods.
/// @returns KPSS statistic, critical values and interpolated probability with a bound indicator outside the reference table.
/// @throws Error - Throws for nonfinite values, invalid settings, inadequate variation or numerical failure.
#[wasm_bindgen(js_name = kpss, unchecked_return_type = "generated.econ.KpssTest")]
pub fn kpss(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.KpssSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::kpss(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?)
}

/// Test variance scaling under a random walk using overlapping changes.
/// @param y - Chronological levels, such as log prices, at consecutive equally spaced periods.
/// @param horizons - Distinct integer holding periods greater than one and shorter than the number of one-period changes.
/// @returns Debiased variance ratios and heteroskedasticity-robust tests with raw and Holm-adjusted p-values across horizons.
/// @throws Error - Throws for invalid horizons, missing variation, nonfinite levels or unsupported inference.
#[wasm_bindgen(js_name = varianceRatio, unchecked_return_type = "generated.econ.VarianceRatioTest")]
pub fn variance_ratio(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly number[]")] horizons: JsValue,
) -> Result<JsValue, JsValue> {
    let horizons = usize_vector(&horizons, "horizons")?;
    to_js_value(&econ::variance_ratio(&numbers(&y, "y")?, &horizons).map_err(to_js_err)?)
}

/// Invert a seeded AR(1) grid bootstrap to estimate persistence and shock half-life uncertainty.
/// @param y - Finite consecutive observations of the level process in chronological order at one frequency.
/// @param spec - Unsigned 32-bit seed, confidence level (default 0.95) and replications per candidate (default 999). The level must be positive and at most 1 − 2/(replications + 1).
/// @returns Fitted persistence and interval, half-life and bounds in sampling periods. Check unbounded when a unit root is compatible with the data.
/// @throws Error - Throws for insufficient data, unsupported bootstrap choices, degenerate resamples, excessive work or numerical failure.
#[wasm_bindgen(js_name = halfLifeInterval, unchecked_return_type = "generated.econ.HalfLifeInterval")]
pub fn half_life_interval(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.HalfLifeSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::half_life_interval(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?,
    )
}

/// Calibrate a scalar Ornstein–Uhlenbeck process from its exact Gaussian transition.
/// @param y - Finite chronological levels in consistent units without gaps.
/// @param timeStep - Positive time between observations in the desired time unit, such as 1 for periods or 1/252 for trading years.
/// @returns Equilibrium and stationary volatility in level units, reversion speed per time unit, diffusion per square-root time and half-life in the supplied time units.
/// @throws Error - Throws for invalid data or spacing, nonpositive or unstable fitted persistence, unresolved innovation variance or numerical failure.
#[wasm_bindgen(js_name = ouFit, unchecked_return_type = "generated.econ.OuFit")]
pub fn ou_fit(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(js_name = "timeStep", unchecked_param_type = "number")] time_step: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::ou_fit(&numbers(&y, "y")?, js_f64(&time_step, "timeStep")?).map_err(to_js_err)?,
    )
}

/// Test the no-cointegration null with an Engle–Granger residual regression.
/// @param y - Dependent level series in chronological order, assumed integrated of order one.
/// @param x - Explanatory level series aligned to y, also assumed integrated of order one.
/// @param spec - Fixed number of lagged residual differences and first-stage regression "constant" or "trend".
/// @returns Estimated hedge ratio, deterministic terms, residuals and residual-specific unit-root statistic, p-value and critical values.
/// @throws Error - Throws for inconsistent samples, insufficient observations, unsupported deterministic terms, rank loss or numerical failure.
#[wasm_bindgen(js_name = engleGranger, unchecked_return_type = "generated.econ.EngleGrangerTest")]
pub fn engle_granger(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EngleGrangerSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::engle_granger(
            &numbers(&y, "y")?,
            &numbers(&x, "x")?,
            &specification(&spec)?,
        )
        .map_err(to_js_err)?,
    )
}

/// Estimate cointegrating vectors and test rank using Johansen's reduced-rank system.
/// @param x - Aligned levels as consecutive observation rows or a flat row-major buffer with one column per series.
/// @param spec - Ordered series names, positive VAR order in levels and deterministic regression "none", "constant" or "trend".
/// @returns Normalized vectors by row, eigenvalues, trace and maximum-eigenvalue tests and rank estimates at 5%.
/// @throws Error - Throws for invalid dimensions, unsupported system size, insufficient history, singular covariance or numerical failure.
#[wasm_bindgen(js_name = johansen, unchecked_return_type = "generated.econ.JohansenTest")]
pub fn johansen(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.JohansenSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::JohansenSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::johansen(&x, &spec).map_err(to_js_err)?)
}

/// Summarize stationarity, reversion speed, increment scaling and stability on a single observed spread.
/// @param y - Equally spaced consecutive spread levels, oldest first, in consistent units such as basis points. Freeze any estimated weights before this window.
/// @param spec - ADF lags, KPSS bandwidth, Hurst maximum lag, variance-ratio horizons, matched regression ("constant" or "trend") and seeded interval settings at 90%, 95% (default) or 99% coverage.
/// @returns ADF and KPSS evidence, Hurst and variance ratios plus supported stability and reversion estimates. Trend stationarity does not imply reversion to a fixed equilibrium.
/// @throws Error - Throws for invalid data, settings, insufficient history, excessive work or numerical failure.
#[wasm_bindgen(js_name = reversionReport, unchecked_return_type = "generated.econ.ReversionReport")]
pub fn reversion_report(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReversionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::reversion_report(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?,
    )
}

/// Estimate hedge weights in a training window and test the frozen spread in a later holdout.
/// @param data - Equally spaced security levels in ordered columns as rows or a flat row-major buffer, with the dependent leg first for a pair.
/// @param spec - Series names, consecutive period ordinals, inclusive train_end ordinal and constant-mean reversion report settings.
/// @returns Training weights, cointegration tests and spread normalization, holdout spreads and training-relative Z-scores, and separate holdout diagnostics.
/// @throws Error - Throws for invalid periods, split, dimensions or settings, unidentified weights, unsupported samples or numerical failure.
#[wasm_bindgen(js_name = spreadStudy, unchecked_return_type = "generated.econ.SpreadStudy")]
pub fn spread_study(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] data: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SpreadStudySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::SpreadStudySpec = specification(&spec)?;
    let data = matrix(&data, "data", spec.names.len(), Some(spec.periods.len()))?;
    to_js_value(&econ::spread_study(&data, &spec).map_err(to_js_err)?)
}

/// Tabulate variance ratio tests: one row per horizon, in requested order.
///
/// Free-function twin of Python `econ.variance_ratio_table` (Rust `VarianceRatioTest::to_table`).
/// @param test - `VarianceRatioTest` returned by `varianceRatio`.
/// @returns `TableEnvelope` with columns `horizon`, `ratio`, `statistic`, `p_value` and `adjusted_p_value` (Holm-adjusted across horizons).
/// @throws Error - Throws if `test` does not match the `VarianceRatioTest` schema.
#[wasm_bindgen(js_name = varianceRatioTable, unchecked_return_type = "TableEnvelope")]
pub fn variance_ratio_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VarianceRatioTest")] test: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&test, "test", econ::VarianceRatioTest::to_table)
}

/// Tabulate the headline readings of a reversion report as one row.
///
/// Free-function twin of Python `econ.reversion_table` (Rust `ReversionReport::to_table`).
/// @param report - `ReversionReport` returned by `reversionReport`.
/// @returns `TableEnvelope` with one row of `n_obs`, `current`, `evidence` (for example `level_stationary`), `phi`, `half_life`, `half_life_lower`, `half_life_upper`, `hurst`, `stationary_std`, `z_score`, `break_detected` and `unavailable`; absent readings are `null`.
/// @throws Error - Throws if `report` does not match the `ReversionReport` schema.
#[wasm_bindgen(js_name = reversionTable, unchecked_return_type = "TableEnvelope")]
pub fn reversion_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReversionReport")] report: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&report, "report", econ::ReversionReport::to_table)
}

/// Tabulate training and holdout spreads by period with nullable holdout z-scores.
/// @param fit - Complete SpreadStudy record with the original ordering and units.
/// @returns A TableEnvelope of training and holdout spreads by period with nullable holdout z-scores.
/// @throws Error - Throws for a malformed SpreadStudy or incompatible table dimensions.
#[wasm_bindgen(js_name = spreadStudyTable, unchecked_return_type = "TableEnvelope")]
pub fn spread_study_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SpreadStudy")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::SpreadStudy::to_table)
}
