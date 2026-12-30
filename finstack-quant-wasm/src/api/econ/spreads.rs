//! Persistence, cointegration and spread diagnostics.

use super::input::{matrix, numbers, specification, usize_vector};
use crate::utils::input::{js_f64, js_uint};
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

/// Compare normalized price paths over the formation window.
/// @param x - At least two rows of positive total-return indices in chronological order, aligned by column. Each column is rebased to one at the first row. Supply rows or a flat row-major buffer.
/// @param names - Distinct nonempty security labels in column order, at least two.
/// @returns Symmetric matrix of summed squared path differences in column order. A small distance measures similarity without testing cointegration.
/// @throws Error - Throws for invalid inputs, exceeded work limits or numerical failure.
#[wasm_bindgen(js_name = pairDistances, unchecked_return_type = "number[][]")]
pub fn pair_distances(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<JsValue, JsValue> {
    let (x, names) = super::input::prediction_inputs(&x, &names)?;
    to_js_value(&econ::pair_distances(&x, &names).map_err(to_js_err)?)
}

/// Fit the unconstrained Box–Tiao basket with the smallest one-step regression R².
/// @param x - Consecutive, equally spaced formation levels in fixed units per column, oldest first. Supply at least 2k + 2 rows for k legs. The VAR(1) includes an intercept. Supply rows or a flat row-major buffer.
/// @param names - Distinct nonempty security labels in column order, at least two.
/// @returns Dense hedge weights in original column units, largest absolute weight normalized to +1. Check stationarity and exposures separately.
/// @throws Error - Throws for invalid inputs, exceeded work limits or numerical failure.
#[wasm_bindgen(js_name = leastPredictableBasket, unchecked_return_type = "number[]")]
pub fn least_predictable_basket(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<JsValue, JsValue> {
    let (x, names) = super::input::prediction_inputs(&x, &names)?;
    to_js_value(&econ::least_predictable_basket(&x, &names).map_err(to_js_err)?)
}

/// Apply fixed signed weights to an aligned pair or basket without refitting.
/// @param data - One or more finite chronological rows of leg levels in the units assumed by the hedge. Supply rows or a flat row-major buffer.
/// @param weights - At least two finite signed multipliers in column order with at least one nonzero leg. Positive means long for a positive target.
/// @returns Uncentered weighted spread levels in row order, without normalization.
/// @throws Error - Throws for invalid inputs, exceeded work limits or numerical failure.
#[wasm_bindgen(js_name = basketSpread, unchecked_return_type = "number[]")]
pub fn basket_spread(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] data: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] weights: JsValue,
) -> Result<JsValue, JsValue> {
    let weights = numbers(&weights, "weights")?;
    let data = matrix(&data, "data", weights.len(), None)?;
    to_js_value(&econ::basket_spread(&data, &weights).map_err(to_js_err)?)
}

/// Standardize new spreads with frozen training moments.
/// @param training - Finite nonconstant spread levels used to estimate the mean and population standard deviation.
/// @param holdout - One or more later levels under the same hedge in matching units, oldest first.
/// @returns One dimensionless Z-score per holdout observation, in input order.
/// @throws Error - Throws for invalid inputs, exceeded work limits or numerical failure.
#[wasm_bindgen(js_name = spreadScores, unchecked_return_type = "number[]")]
pub fn spread_scores(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] training: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] holdout: JsValue,
) -> Result<JsValue, JsValue> {
    let holdout = numbers(&holdout, "holdout")?;
    let training = numbers(&training, "training")?;
    to_js_value(&econ::spread_scores(&training, &holdout).map_err(to_js_err)?)
}

/// Compute spread Z-scores using strictly prior observations.
/// @param y - Finite consecutive spread levels in constant units, oldest first.
/// @param window - Number of preceding levels in each population mean and standard deviation, at least two and shorter than the history. Every window must vary.
/// @returns Dimensionless scores in time order starting at zero-based index window. The current level never enters its own baseline.
/// @throws Error - Throws for invalid inputs, exceeded work limits or numerical failure.
#[wasm_bindgen(js_name = rollingSpreadScores, unchecked_return_type = "number[]")]
pub fn rolling_spread_scores(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] window: JsValue,
) -> Result<JsValue, JsValue> {
    let window = js_uint(&window, "window")?;
    let y = numbers(&y, "y")?;
    to_js_value(&econ::rolling_spread_scores(&y, window).map_err(to_js_err)?)
}

/// Generate contrarian target directions from outward Z-score crossings.
/// @param scores - Nonempty finite chronological Z-scores. The first observation establishes the prior value and starts flat.
/// @param entry - Positive finite outer threshold in standard deviations. Cross up to or beyond the positive threshold to short, down to or below its negative to go long.
/// @param exit - Nonnegative finite inner threshold strictly below entry. Close shorts at or below exit and longs at or above negative exit. No same-row reversal.
/// @returns Targets after each observation, +1 long the spread, −1 short and 0 flat. No fills, costs or forced final liquidation.
/// @throws Error - Throws for invalid inputs, exceeded work limits.
#[wasm_bindgen(js_name = bandPositions, unchecked_return_type = "number[]")]
pub fn band_positions(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] scores: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] entry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] exit: JsValue,
) -> Result<JsValue, JsValue> {
    let exit = js_f64(&exit, "exit")?;
    let entry = js_f64(&entry, "entry")?;
    let scores = numbers(&scores, "scores")?;
    to_js_value(&econ::band_positions(&scores, entry, exit).map_err(to_js_err)?)
}

/// Minimize one-step VAR predictability over a finite grid of signed basket weights.
/// @param x - Aligned finite formation levels as consecutive rows or a flat row-major buffer, oldest first. For k columns use at least 2k + 2 equally spaced rows.
/// @param spec - Ordered names, distinct signed integer grid including zero and both signs, positive gross units, absolute net cap, maximum active legs and minimum population spread deviation. Optional upper deviation, exposure bounds and two-sided turnover budget apply to the same grid.
/// @returns Best signed holdings and unit-gross weights, one-step R², continuous lower bound, feasible count, spread dispersion and attained constraints. Exact ties favor lexicographically largest holdings.
/// @throws Error - Throws for invalid data or constraints, rank loss, infeasibility, excessive search work or unresolved arithmetic.
#[wasm_bindgen(js_name = constrainedBasket, unchecked_return_type = "generated.econ.BasketFit")]
pub fn constrained_basket(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BasketSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::BasketSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::constrained_basket(&x, &spec).map_err(to_js_err)?)
}

/// Fit a Gaussian partial cointegration hedge on a caller-specified parameter grid.
/// @param y - Finite dependent levels in consistent units at consecutive equally spaced dates, oldest first.
/// @param x - Explanatory levels aligned to y, with variation in the formation window.
/// @param training - Formation row count from four through the full sample size. Later observations update only the filter.
/// @param persistence - Nonempty grid of candidate transient AR coefficients strictly between −1 and 1.
/// @param shares - Nonempty transient shock variance fractions in [0,1]. Zero permits a pure random walk and one a fixed permanent level.
/// @returns Hedge slope, conditional log likelihood, shock scales and sequential permanent and transient components. The first spread initializes the permanent level. Innovations start at row two. Exact ties favor the first candidate.
/// @throws Error - Throws for invalid inputs, a singular hedge or an unresolved spread variance, excessive work or unresolved arithmetic.
#[wasm_bindgen(js_name = partialCointegration, unchecked_return_type = "generated.econ.PartialFit")]
pub fn partial_cointegration(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] training: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] persistence: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] shares: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    let x = numbers(&x, "x")?;
    let training = js_uint(&training, "training")?;
    let persistence = numbers(&persistence, "persistence")?;
    let shares = numbers(&shares, "shares")?;
    to_js_value(
        &econ::partial_cointegration(&y, &x, training, &persistence, &shares).map_err(to_js_err)?,
    )
}

/// Fit an ordered Gaussian C-vine with frozen empirical midrank margins.
/// @param x - Finite observations in chronological rows and fixed units per column, aligned across securities. JavaScript also accepts flat row-major buffers.
/// @param names - Distinct nonempty column names in conditioning order, target last, at least two.
/// @param training - Number of training rows, greater than the column count. Leave at least one later row.
/// @returns Tree-ordered partial correlations and conditional probabilities of the last column for held-out rows only. A low probability indicates a relatively low target. Two columns give a bivariate copula.
/// @throws Error - Throws for invalid inputs, constant margins or a singular training edge, excessive work or unresolved arithmetic.
#[wasm_bindgen(js_name = vineScores, unchecked_return_type = "generated.econ.VineFit")]
pub fn vine_scores(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] training: JsValue,
) -> Result<JsValue, JsValue> {
    let (x, names) = super::input::prediction_inputs(&x, &names)?;
    let training = js_uint(&training, "training")?;
    to_js_value(&econ::vine_scores(&x, &names, training).map_err(to_js_err)?)
}

/// Compute mean first hitting time for a continuously monitored Ornstein–Uhlenbeck spread.
/// @param start - Finite initial spread level in the same units as the mean.
/// @param target - Finite absorbing spread level in the same units as the initial level.
/// @param mean - Finite long-run equilibrium in spread units.
/// @param speed - Positive mean reversion speed per desired time unit.
/// @param diffusion - Positive diffusion in spread units per square root of time.
/// @returns Expected duration in the supplied time unit, zero when already at the target.
/// @throws Error - Throws for invalid inputs, endpoints beyond 26 diffusion units divided by the square root of speed from equilibrium, excessive work or unresolved arithmetic.
#[wasm_bindgen(js_name = ouPassage)]
pub fn ou_passage(
    #[wasm_bindgen(unchecked_param_type = "number")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] target: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] mean: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] speed: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] diffusion: JsValue,
) -> Result<f64, JsValue> {
    let start = js_f64(&start, "start")?;
    let target = js_f64(&target, "target")?;
    let mean = js_f64(&mean, "mean")?;
    let speed = js_f64(&speed, "speed")?;
    let diffusion = js_f64(&diffusion, "diffusion")?;
    econ::ou_passage(start, target, mean, speed, diffusion).map_err(to_js_err)
}

/// Optimize a symmetric long-spread renewal cycle under continuous OU monitoring.
/// @param mean - Finite long-run equilibrium in spread units.
/// @param speed - Positive mean reversion speed per desired time unit.
/// @param diffusion - Positive diffusion in spread units per square root of time.
/// @param cost - Strictly positive total round-trip cost in spread units per completed cycle.
/// @returns Lower entry, upper liquidation, mean cycle time including the flat wait, and net spread units per time unit. Assumes immediate fills and fixed round-trip cost.
/// @throws Error - Throws for invalid inputs, a nonpositive cost or an optimum outside the supported integration range, excessive work or unresolved arithmetic.
#[wasm_bindgen(js_name = ouThresholds, unchecked_return_type = "generated.econ.OuBands")]
pub fn ou_thresholds(
    #[wasm_bindgen(unchecked_param_type = "number")] mean: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] speed: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] diffusion: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] cost: JsValue,
) -> Result<JsValue, JsValue> {
    let mean = js_f64(&mean, "mean")?;
    let speed = js_f64(&speed, "speed")?;
    let diffusion = js_f64(&diffusion, "diffusion")?;
    let cost = js_f64(&cost, "cost")?;
    to_js_value(&econ::ou_thresholds(mean, speed, diffusion, cost).map_err(to_js_err)?)
}

/// Minimize one-step fitted variance share by exhaustive or forward subset selection.
/// @param x - Chronological formation levels in fixed units per column as rows or a flat row-major buffer. Supply at least 2k + 2 finite rows for k legs.
/// @param spec - Column names, maximum support size from two through k and search policy. Exhaustive refits every subset at each size. Forward expands the best pair greedily.
/// @returns Full column weights with largest absolute weight normalized to +1, chosen subsets, counts, score path and unrestricted lower bound. No neutrality or turnover limits apply.
/// @throws Error - Throws for invalid settings, rank loss, excessive work, an unidentified winning direction or unresolved arithmetic.
#[wasm_bindgen(js_name = sparseBasket, unchecked_return_type = "generated.econ.SparseFit")]
pub fn sparse_basket(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SparseSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::SparseSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::sparse_basket(&x, &spec).map_err(to_js_err)?)
}

/// Estimate an ordered mixed-family C-vine and score the last column given all earlier columns.
/// @param x - Aligned finite chronological observations in consistent units per column, as rows or a flat row-major buffer.
/// @param spec - Unique names in conditioning order, target last. Training must exceed the number of legs and leave a holdout. Supply per-edge families in triangular order or a candidate list for training-only AIC. Supply student_df above two exactly when Student t is requested.
/// @returns Triangular fitted copulas, parameter bound flags, training pseudo-likelihoods, AIC and conditional probabilities for later rows. Intermediate probabilities are clipped at 1e-12 from each endpoint.
/// @throws Error - Throws for malformed families or panels, constant margins, invalid degrees of freedom, excessive work or unresolved probabilities.
#[wasm_bindgen(js_name = mixedVine, unchecked_return_type = "generated.econ.MixedVineFit")]
pub fn mixed_vine(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VineSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::VineSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::mixed_vine(&x, &spec).map_err(to_js_err)?)
}

/// Group securities by single linkage on biased sample distance correlation.
/// @param x - Finite observations in chronological rows and fixed units per column, aligned across securities. JavaScript also accepts flat row-major buffers.
/// @param names - Distinct nonempty column names in panel order, at least two.
/// @param cutoff - Inclusive distance correlation threshold in [0,1]. Supply at least four formation rows.
/// @returns Symmetric unsigned dependence matrix and zero-based component labels in column order. Chains may link weakly related endpoints.
/// @throws Error - Throws for invalid inputs, constant training columns, excessive work or unresolved arithmetic.
#[wasm_bindgen(js_name = pairClusters, unchecked_return_type = "generated.econ.ClusterFit")]
pub fn pair_clusters(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] cutoff: JsValue,
) -> Result<JsValue, JsValue> {
    let (x, names) = super::input::prediction_inputs(&x, &names)?;
    let cutoff = js_f64(&cutoff, "cutoff")?;
    to_js_value(&econ::pair_clusters(&x, &names, cutoff).map_err(to_js_err)?)
}

/// Fit Gaussian kernel ridge regression on a frozen training prefix.
/// @param x - Finite observations in chronological rows and fixed units per column, aligned across securities. JavaScript also accepts flat row-major buffers.
/// @param names - Distinct nonempty column names in conditioning order, target last, at least two.
/// @param training - Number of training rows, at least two. Leave one or more later observations.
/// @param bandwidth - Positive Gaussian length scale after population standardization of predictors on training rows.
/// @param penalty - Positive ridge on the kernel diagonal for summed squared errors. The intercept is unpenalized.
/// @returns Held-out target minus prediction in target units, one per later row. Contemporaneous predictors must be observed before a residual is available.
/// @throws Error - Throws for invalid inputs, constant predictors or nonpositive hyperparameters, excessive work or unresolved arithmetic.
#[wasm_bindgen(js_name = kernelResiduals, unchecked_return_type = "number[]")]
pub fn kernel_residuals(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] training: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] bandwidth: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] penalty: JsValue,
) -> Result<JsValue, JsValue> {
    let (x, names) = super::input::prediction_inputs(&x, &names)?;
    let training = js_uint(&training, "training")?;
    let bandwidth = js_f64(&bandwidth, "bandwidth")?;
    let penalty = js_f64(&penalty, "penalty")?;
    to_js_value(
        &econ::kernel_residuals(&x, &names, training, bandwidth, penalty).map_err(to_js_err)?,
    )
}
