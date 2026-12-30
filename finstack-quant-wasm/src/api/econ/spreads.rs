//! Persistence, cointegration and spread diagnostics.

use super::input::{matrix, numbers, specification, usize_vector};
use crate::utils::input::{js_f64, js_uint};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Test the null of stationarity around a level or linear trend.
/// @param y - At least three consecutive finite levels in common units, equally spaced and oldest first.
/// @param spec - Set regression to 'constant' for a fixed mean or 'trend' for a linear trend. The integer bandwidth is the largest Bartlett lag in periods, from zero through the level count minus one. Zero uses residual variance alone.
/// @returns KPSS statistic, critical values and right-tail probability interpolated between 0.01 and 0.10. Outside the table, p_value gives the nearest endpoint and p_bound is 'above' or 'below'. Reject stationarity above the chosen critical value.
/// @throws TypeError - Pass `y` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for unsupported regression or bandwidth, excessive work, insufficient finite observations, negligible residual variation or unresolved long-run variance.
/// @see Kwiatkowski, Phillips, Schmidt and Shin (1992). Testing the Null Hypothesis of Stationarity Against the Alternative of a Unit Root. https://doi.org/10.1016/0304-4076(92)90104-Y
#[wasm_bindgen(js_name = kpss, unchecked_return_type = "generated.econ.KpssTest")]
pub fn kpss(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.KpssSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::kpss(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?)
}

/// Test variance scaling under a random walk using overlapping changes.
/// @param y - At least four finite levels with varying changes, equally spaced and oldest first. Use log prices for continuously compounded changes.
/// @param horizons - One or more distinct integer holding periods measured in observations. Each must be at least two and shorter than the number of one-period changes.
/// @returns Debiased variance ratios in the requested order, heteroskedasticity-robust statistics, two-sided p-values and Holm corrections across horizons. A ratio of one is the random-walk benchmark.
/// @throws TypeError - Supply numeric observations and an array of integer horizons.
/// @throws Error - Throws for invalid horizons, excessive work, nonfinite levels, constant increments or unresolved robust variance.
/// @see Lo and MacKinlay (1987). Stock Market Prices Do Not Follow Random Walks: Evidence From a Simple Specification Test. https://www.nber.org/papers/w2168
#[wasm_bindgen(js_name = varianceRatio, unchecked_return_type = "generated.econ.VarianceRatioTest")]
pub fn variance_ratio(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly number[]")] horizons: JsValue,
) -> Result<JsValue, JsValue> {
    let horizons = usize_vector(&horizons, "horizons")?;
    to_js_value(&econ::variance_ratio(&numbers(&y, "y")?, &horizons).map_err(to_js_err)?)
}

/// Invert a seeded AR(1) grid bootstrap to estimate persistence and shock half-life uncertainty.
/// @param y - At least eight consecutive finite levels in common units, equally spaced and oldest first. The AR(1) model assumes independent innovations and nonexplosive persistence.
/// @param spec - Supply an unsigned 32-bit seed for the innovation draws shared across candidates. Set replications per candidate (B, at least two, default 999) and equal-tail level in (0, 1 − 2/(B+1)], default 0.95.
/// @returns Unrestricted persistence estimate phi, accepted coefficient range on [−1, 1] and shock magnitude half-life bounds in sampling periods. The point half-life is unavailable when |phi| ≥ 1. If either unit root is accepted, unbounded is true and upper is unavailable.
/// @throws TypeError - Pass `y` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for fewer than eight levels, nonfinite or degenerate data, unsupported coverage, excessive work, more than 5% degenerate resamples at a candidate, an empty confidence set or unresolved arithmetic.
/// @see Hansen (1999). The Grid Bootstrap and the Autoregressive Model. https://users.ssc.wisc.edu/~behansen/papers/restat_99.pdf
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
/// @param y - At least four finite levels in common units, consecutive and equally spaced, oldest first. The fitted AR(1) coefficient must lie strictly between zero and one.
/// @param timeStep - Positive time between observations in the desired time unit, such as 1 for periods or 1/252 for trading years.
/// @returns Equilibrium and stationary standard deviation in level units, reversion speed per chosen time unit, diffusion in level units per square root of time and half-life in the chosen time unit.
/// @throws TypeError - Supply a numeric series and a numeric time step.
/// @throws Error - Throws for invalid data or spacing, nonpositive or unstable fitted persistence, unresolved innovation variance or numerical failure.
/// @see Uhlenbeck and Ornstein (1930). On the Theory of the Brownian Motion. https://doi.org/10.1103/PhysRev.36.823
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
/// @param y - Dependent leg in finite, equally spaced consecutive levels, oldest first. Both legs are assumed integrated of order one.
/// @param x - One finite hedge-leg level per observation of y on the same dates, in consistent units. Swapping the legs changes the fitted relation.
/// @param spec - Use regression 'constant' for an intercept or 'trend' for an intercept and linear trend. Set lags to the nonnegative count of lagged residual changes. Zero gives the unaugmented test. Leave positive residual degrees of freedom in both steps.
/// @returns Hedge slope in y units per x unit, deterministic terms, residuals in y units and residual unit-root statistic. Small asymptotic MacKinnon p-values favor cointegration. Finite-sample critical values extrapolate below 20 first differences.
/// @throws TypeError - Supply numeric observations and regressors and a plain specification object.
/// @throws Error - Throws for mismatched lengths, nonfinite levels, invalid deterministic terms or lags, exact fit, rank loss, insufficient observations, excessive work or numerical failure.
/// @see Engle and Granger (1987). Co-Integration and Error Correction: Representation, Estimation, and Testing. https://doi.org/10.2307/1913236
/// @see MacKinnon (2010). Critical Values for Cointegration Tests. https://ageconsearch.umn.edu/record/273723/files/qed_wp_1227.pdf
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
/// @param spec - Supply two to twelve nonblank names in column order, unique after trimming. Set lags to the positive VAR order in levels. Project out one fewer lag of changes and the terms selected by regression ('none', 'constant' or 'trend'). Leave at least twice the series count in residual degrees of freedom.
/// @returns Descending eigenvalues with one hedge vector per row in column order, scaled so the largest absolute loading becomes +1. Trace and maximum-eigenvalue tests give separate sequential rank choices at 5%.
/// @throws TypeError - Pass `x` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for invalid dimensions, unsupported system size, insufficient history, singular covariance or numerical failure.
/// @see Johansen (1991). Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian Vector Autoregressive Models. https://doi.org/10.2307/2938278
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
/// @param spec - For n levels use nonnegative ADF lags, KPSS bandwidth from 0 to n−1, Hurst max_lag from 2 to n−2 and distinct nonempty variance-ratio horizons from 2 to n−2, all in periods. Set regression to 'constant' or 'trend' for both tests. Supply interval with unsigned 32-bit seed, replications (default 999) and level 0.90, 0.95 (default) or 0.99. Coverage sets test cutoffs even in trend mode.
/// @returns Joint ADF and KPSS evidence, Hurst slope and variance ratios. A trend omits the fixed-mean AR(1) fit. Persistence of magnitude at least one retains that fit but omits the stationary deviation, Z-score, CUSUM and half-life interval. See unavailable for the reason.
/// @throws TypeError - Pass `y` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for nonfinite levels, unsupported lags, horizons or coverage, unidentified tests, excessive work or numerical failure. A stationary fixed-mean fit requires at least eight levels for the interval.
/// @see Kwiatkowski, Phillips, Schmidt and Shin (1992). Testing the null hypothesis of stationarity against the alternative of a unit root. https://doi.org/10.1016/0304-4076(92)90104-Y
#[wasm_bindgen(js_name = reversionReport, unchecked_return_type = "generated.econ.ReversionReport")]
pub fn reversion_report(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReversionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::reversion_report(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?,
    )
}

/// Evaluate a training hedge or supplied weights on a later holdout.
/// @param data - Equally spaced security levels in ordered columns as rows or a flat row-major buffer, with the dependent leg first for a pair.
/// @param spec - Supply 2–12 nonblank names unique after trimming in column order and one consecutive increasing signed 32-bit period per row in periods. The inclusive train_end ordinal must leave a holdout. Set report.regression to 'constant'. The holdout ADF lag count report.lags also sets training residual lags for pairs or the Johansen levels order minus one for baskets. Optional weights override the estimated hedge without skipping the training test. Supply one finite multiplier per column, first nonzero.
/// @returns Training cointegration test and signed weights. By default a pair uses [1, −hedge ratio] and a basket uses the leading Johansen vector. Both windows use uncentered weighted levels. Holdout Z-scores use the training mean and population standard deviation. The separate holdout report uses later observations alone.
/// @throws TypeError - Pass `data` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for invalid periods, split, panel, weights or settings, an unidentified hedge, zero training dispersion, insufficient history, excessive work or numerical failure.
/// @see Engle and Granger (1987). Co-integration and Error Correction: Representation, Estimation, and Testing. https://ideas.repec.org/a/ecm/emetrp/v55y1987i2p251-76.html
/// @see Johansen (1991). Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian Vector Autoregressive Models. https://doi.org/10.2307/2938278
#[wasm_bindgen(js_name = spreadStudy, unchecked_return_type = "generated.econ.SpreadStudy")]
pub fn spread_study(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] data: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SpreadStudySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::SpreadStudySpec = specification(&spec)?;
    let data = matrix(&data, "data", spec.names.len(), Some(spec.periods.len()))?;
    to_js_value(&econ::spread_study(&data, &spec).map_err(to_js_err)?)
}

/// Tabulate variance ratio tests with one row per horizon in requested order.
///
/// Free-function twin of Python `econ.variance_ratio_table` (Rust `VarianceRatioTest::to_table`).
/// @param test - `VarianceRatioTest` returned by `varianceRatio`. Pass the entire test family to retain the multiplicity adjustment across horizons.
/// @returns `TableEnvelope` with columns `horizon`, `ratio`, `statistic`, `p_value` and `adjusted_p_value` (Holm-adjusted across horizons).
/// @throws TypeError - Pass `test` as a plain object. Arrays and JSON strings are rejected.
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
/// @param report - `ReversionReport` returned by `reversionReport`. Keep unavailable diagnostics with the spread estimate. A spread study’s holdout report is also accepted.
/// @returns `TableEnvelope` with one row of `n_obs`, `current`, `evidence` (for example `level_stationary`), `phi`, `half_life`, `half_life_lower`, `half_life_upper`, `hurst`, `stationary_std`, `z_score`, `break_detected` and `unavailable`. Absent readings are `null`.
/// @throws TypeError - Pass `report` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `report` does not match the `ReversionReport` schema.
#[wasm_bindgen(js_name = reversionTable, unchecked_return_type = "TableEnvelope")]
pub fn reversion_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReversionReport")] report: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&report, "report", econ::ReversionReport::to_table)
}

/// Tabulate training and holdout spreads by period with nullable holdout z-scores.
/// @param fit - Complete result of `spreadStudy`. Preserve the training and holdout segments and the holdout scores computed from frozen training moments.
/// @returns A TableEnvelope with period and spread in input order. The z_score column is null for training periods and uses frozen training moments for later observations.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed SpreadStudy or incompatible table dimensions.
#[wasm_bindgen(js_name = spreadStudyTable, unchecked_return_type = "TableEnvelope")]
pub fn spread_study_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SpreadStudy")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::SpreadStudy::to_table)
}

/// Compare normalized price paths over the formation window.
/// @param x - At least two finite chronological rows of strictly positive total-return indices including reinvested distributions. Each column is rebased to one at its first value. Supply rows or a flat row-major buffer.
/// @param names - At least two nonblank security labels in column order, unique after trimming.
/// @returns Symmetric matrix of summed squared path differences with both axes in names order and zero diagonal. A small distance measures similarity without testing cointegration.
/// @throws TypeError - Supply numeric rows or a flat buffer, an array of string labels and numbers for any scalar controls.
/// @throws Error - Throws for incomplete, nonpositive or nonfinite paths, invalid labels, excessive work or unrepresentable distances.
/// @see Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value Arbitrage Rule. https://www.nber.org/papers/w7032
#[wasm_bindgen(js_name = pairDistances, unchecked_return_type = "number[][]")]
pub fn pair_distances(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<JsValue, JsValue> {
    let (x, names) = super::input::prediction_inputs(&x, &names)?;
    to_js_value(&econ::pair_distances(&x, &names).map_err(to_js_err)?)
}

/// Fit the unconstrained Box–Tiao basket with the smallest one-step regression R².
/// @param x - Consecutive, equally spaced formation levels in fixed units per column, oldest first. For k legs supply at least 2k + 2 finite rows. Both lag and response blocks must have full rank after centering. Supply rows or a flat row-major buffer.
/// @param names - At least two nonblank security labels in column order, unique after trimming.
/// @returns Dense weights in column order and original units, scaled so the largest absolute loading becomes +1. The VAR(1) includes an intercept and all lagged columns. Check stationarity and exposures separately.
/// @throws TypeError - Supply numeric rows or a flat buffer, an array of string labels and numbers for any scalar controls.
/// @throws Error - Throws for invalid labels or dimensions, nonfinite or insufficient data, rank loss, a tied minimum, excessive work or unrepresentable hedge weights.
/// @see Cuturi and d’Aspremont (2013). Mean Reversion with a Variance Threshold. https://proceedings.mlr.press/v28/cuturi13.html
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
/// @throws TypeError - Supply numeric price rows or a flat buffer and a numeric weight vector.
/// @throws Error - Throws for incomplete or nonfinite rows, fewer than two weights, all-zero or nonfinite weights, excessive work or an unrepresentable weighted sum.
/// @see Cuturi and d’Aspremont (2013). Mean Reversion with a Variance Threshold. https://proceedings.mlr.press/v28/cuturi13.html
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
/// @param training - At least two finite spread levels with positive dispersion. The reference variance divides by the full training count.
/// @param holdout - One or more later finite levels under the same hedge in matching units, oldest first. These observations never update the reference moments.
/// @returns One dimensionless Z-score per holdout observation, in input order.
/// @throws TypeError - Supply numeric training and holdout vectors.
/// @throws Error - Throws for an empty or nonfinite window, zero training dispersion, excessive output size or unrepresentable Z-scores.
/// @see Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value Arbitrage Rule. https://www.nber.org/papers/w7032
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
/// @throws TypeError - Supply a numeric series and a nonnegative integer window length.
/// @throws Error - Throws for nonfinite levels, an invalid window length, zero dispersion in any prior window, excessive work or unrepresentable scores.
/// @see Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value Arbitrage Rule. https://www.nber.org/papers/w7032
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
/// @param entry - Positive finite outer threshold in standard deviations. Cross up to or beyond the positive threshold to short, down to or below its negative to go long. From flat, only the crossed threshold matters. With entry 2, a jump from −3 to +2 qualifies for a short target.
/// @param exit - Nonnegative finite inner threshold strictly below entry. Close shorts at or below exit and longs at or above negative exit. No same-row reversal.
/// @returns Targets after each observation, +1 long the spread, −1 short and 0 flat. No fills, costs or forced final liquidation.
/// @throws TypeError - Supply a numeric score vector and numeric entry and exit levels.
/// @throws Error - Throws for empty, nonfinite or oversized scores, nonfinite thresholds or a violation of 0 ≤ exit < entry.
/// @see Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value Arbitrage Rule. https://www.nber.org/papers/w7032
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
/// @param spec - List nonblank names unique after trimming in column order. Set gross_units to the positive sum of absolute holdings. The shared grid must include zero and both signs, with distinct integers of magnitude at most gross_units. Set max_net_units from zero to gross_units and max_legs from two to the column count. Set nonnegative min_std and optional max_std in unannualized spread units. Optional exposures impose inclusive lower and upper bounds on loadings weighted by unit-gross weights. Optional turnover.max_units caps absolute changes from turnover.previous_units summed over both sides. Supply one loading and previous holding per leg when applicable.
/// @returns Signed units, unit-gross weights, population spread deviation excluding the first row, one-step R² using all lagged legs, unconstrained lower bound, attained constraints and feasible count. Exact ties favor the lexicographically largest holdings.
/// @throws TypeError - Pass `x` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for invalid data or constraints, rank loss, infeasibility, excessive search work or unresolved arithmetic.
/// @see Cuturi and d’Aspremont (2013). Mean Reversion with a Variance Threshold. https://proceedings.mlr.press/v28/cuturi13.html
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
/// @param x - One finite explanatory level per observation of y, with variation in the formation window.
/// @param training - Integer formation row count from four through the full sample size. Later observations update only the filter.
/// @param persistence - Nonempty grid of candidate transient AR coefficients strictly between −1 and 1.
/// @param shares - Nonempty grid of transient fractions of shock variance in [0, 1]. Zero gives a pure random walk with reported persistence zero. One gives a fixed permanent level.
/// @returns Slope beta in y units per x unit, training log likelihood, shock scales and filtered components of y − beta × x on every row. The first spread initializes the permanent level, with transient level zero. Innovations start at row two. Exact ties favor the first candidate in persistence then share order.
/// @throws TypeError - Supply numeric series and grids, and an integer training length.
/// @throws Error - Throws for misaligned or nonfinite levels, invalid training length or grids, a singular hedge, unresolved spread variance, excessive work or numerical failure.
/// @see Clegg and Krauss (2018). Pairs Trading with Partial Cointegration. https://doi.org/10.1080/14697688.2017.1370122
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
/// @param x - Aligned chronological rows of finite returns or comparable stationary measures, in fixed units per column. Each training column must vary. The final column is the target. Supply rows or a flat row-major buffer.
/// @param names - At least two nonblank labels unique after trimming, in conditioning order with the target last.
/// @param training - Integer prefix length for estimating empirical margins and dependence. It must exceed the column count and leave at least one later row.
/// @returns Triangular partial correlations linking each root to all later columns, conditional on earlier roots. Each holdout row receives one conditional CDF value. A low value indicates a low target given its peers. Two columns give a bivariate copula.
/// @throws TypeError - Supply numeric rows or a flat buffer, an array of string labels and numbers for any scalar controls.
/// @throws Error - Throws for invalid names, panel or split, constant training margins, singular conditional edges, excessive work or unresolved probabilities.
/// @see Aas, Czado, Frigessi and Bakken (2009). Pair-Copula Constructions of Multiple Dependence. https://doi.org/10.1016/j.insmatheco.2007.02.001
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
/// @param target - Finite absorbing level in spread units, above or below the starting level. Equal endpoints give zero. Otherwise both endpoints must lie within 26 × diffusion / sqrt(speed) of the mean.
/// @param mean - Finite long-run equilibrium in spread units.
/// @param speed - Finite positive mean-reversion rate per chosen time unit. A rate per year gives durations in years.
/// @param diffusion - Finite positive instantaneous volatility in spread units per square root of the same time unit. Use the fitted diffusion coefficient, distinct from the stationary spread deviation.
/// @returns Expected duration in the supplied time unit, zero when already at the target.
/// @throws TypeError - Supply numbers for the scalar inputs.
/// @throws Error - Throws for nonfinite inputs, nonpositive speed or diffusion, unequal endpoints beyond the integration range, or unresolved scaling or integration.
/// @see Bertram (2010). Analytic Solutions for Optimal Statistical Arbitrage Trading. https://doi.org/10.1016/j.physa.2010.01.045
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
/// @param speed - Finite positive mean-reversion rate per chosen time unit. A rate per year gives durations in years.
/// @param diffusion - Finite positive instantaneous volatility in spread units per square root of the same time unit. Use the fitted diffusion coefficient, distinct from the stationary spread deviation.
/// @param cost - Finite positive total cost for one round trip in spread units, including entry and liquidation.
/// @returns Absolute entry below the mean and liquidation above it, mean cycle time including the flat wait for reentry and net spread units earned per time unit. Assumes immediate fills and fixed round-trip cost.
/// @throws TypeError - Supply numbers for the scalar inputs.
/// @throws Error - Throws for nonfinite inputs, nonpositive speed, diffusion or cost, an optimal half-width beyond 26 × diffusion / sqrt(speed), or unresolved integration or optimization.
/// @see Bertram (2010). Analytic Solutions for Optimal Statistical Arbitrage Trading. https://doi.org/10.1016/j.physa.2010.01.045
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
/// @param spec - List nonblank names unique after trimming in column order and set max_legs from two through the column count. Set search to 'exhaustive' to refit all subsets at every size or 'forward' to greedily add one leg at a time to the best pair.
/// @returns Subsets, counts and fitted variance shares by size, unrestricted lower bound and final weights in column order. Excluded legs receive zero and the largest absolute loading becomes +1. All lagged columns predict the basket. No turnover or neutrality limits apply.
/// @throws TypeError - Pass `x` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for invalid labels, support size or search mode, insufficient formation rows, rank loss, excessive work, a tied winning direction or unresolved projections.
/// @see d’Aspremont (2007). Identifying Small Mean Reverting Portfolios. https://arxiv.org/abs/0708.3048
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
/// @param spec - Supply at least two nonblank names unique after trimming in conditioning order, target last. The training prefix must exceed the column count and leave a holdout. Set selection.mode to 'per_edge' for triangular families of lengths k−1 down to one or 'automatic' with a nonempty list of distinct families for training-only AIC. Ties favor the first listed. Choose independence, gaussian, student_t, frank, clayton or gumbel. For Clayton and Gumbel suffix 90 reflects the root, 180 both and 270 the child. Supply finite student_df above two exactly when requesting student_t.
/// @returns Triangular fitted copulas, parameter bound flags, training pseudo-likelihoods, AIC and conditional probabilities for later rows. Intermediate probabilities are clipped at 1e-12 from each endpoint.
/// @throws TypeError - Pass `x` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for malformed families or panels, constant margins, invalid degrees of freedom, excessive work or unresolved probabilities.
/// @see Aas, Czado, Frigessi and Bakken (2009). Pair-Copula Constructions of Multiple Dependence. https://doi.org/10.1016/j.insmatheco.2007.02.001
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
/// @param x - At least four aligned formation rows of finite observations, in fixed units per column. Each column must vary. Supply rows or a flat row-major buffer.
/// @param names - At least two nonblank security labels in column order, unique after trimming.
/// @param cutoff - Minimum distance correlation in [0, 1] for a direct link. Equality counts. Zero connects every pair.
/// @returns Symmetric unsigned dependence matrix and zero-based component labels in column order. Chains can connect endpoints whose dependence is below the cutoff.
/// @throws TypeError - Supply numeric rows or a flat buffer, an array of string labels and numbers for any scalar controls.
/// @throws Error - Throws for incomplete or nonfinite rows, fewer than four rows, invalid labels or cutoff, constant columns, excessive work or unresolved distance correlations.
/// @see Székely, Rizzo and Bakirov (2007). Measuring and Testing Dependence by Correlation of Distances. https://doi.org/10.1214/009053607000000505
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
/// @param x - Aligned chronological rows of finite observations in fixed units per column. Every predictor must vary during training. The last column is the response. Supply rows or a flat row-major buffer.
/// @param names - At least two nonblank labels unique after trimming, predictors first and response last.
/// @param training - Number of initial rows used for scaling and fitting, at least two. Leave one or more later rows for evaluation.
/// @param bandwidth - Positive Gaussian length scale after population standardization of predictors on training rows.
/// @param penalty - Positive ridge on the kernel diagonal for summed squared errors. The intercept is unpenalized.
/// @returns Held-out target minus prediction in target units, one per later row. Contemporaneous predictors and target must be observed before a residual is available.
/// @throws TypeError - Supply numeric rows or a flat buffer, an array of string labels and numbers for any scalar controls.
/// @throws Error - Throws for invalid panel, names or split, constant training predictors, nonpositive or nonfinite bandwidth or penalty, excessive work or an unresolved kernel solve.
/// @see Saunders, Gammerman and Vovk (1998). Ridge Regression Learning Algorithm in Dual Variables. https://eprints.soton.ac.uk/258942/1/Dualrr_ICML98.pdf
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
