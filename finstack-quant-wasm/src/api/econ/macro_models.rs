//! Time-series, input-output and structural model bindings.

use super::input::{check_size, matrix, numbers, object, specification};
use crate::utils::input::{call_sync, invalid_type, js_f64, js_string_seq, js_uint};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use js_sys::{Float64Array, Function};
use wasm_bindgen::prelude::*;

/// Extract static principal components from a complete observation matrix.
/// @param x - Finite observation rows or a flat row-major buffer with one column per named variable.
/// @param spec - Ordered column names and standardize flag. Centre all columns and optionally divide by their sample standard deviations. Supply either a positive component count or a cumulative explained-variance threshold in (0, 1].
/// @returns Training means and scales, variable-by-component loadings, observation-by-component scores, retained variance shares, eigenvalues and residuals in original units.
/// @throws Error - Throws for invalid data, inadequate rank, unresolved component selection, a constant variable under standardization or numerical failure.
#[wasm_bindgen(js_name = pca, unchecked_return_type = "generated.econ.PcaFit")]
pub fn pca(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::PcaSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::pca(&x, &spec).map_err(to_js_err)?)
}

/// Project held-out observations using the original PCA means, scales and loadings.
/// @param fit - Stored principal component fit from the training sample.
/// @param x - Finite observation rows or a flat row-major buffer in original variable units.
/// @param names - Exact training variable labels in column order.
/// @returns One row of scores per observation, with columns in retained component order.
/// @throws Error - Throws for an inconsistent fit, mismatched names, incomplete rows, nonfinite values or numerical failure.
#[wasm_bindgen(js_name = projectPca, unchecked_return_type = "number[][]")]
pub fn project_pca(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<JsValue, JsValue> {
    let fit = object(&fit, "fit")?;
    let labels = names
        .dyn_ref::<js_sys::Array>()
        .ok_or_else(|| invalid_type("names", "expected an array of variable names"))?;
    check_size::<String>(labels.length() as usize, "names")?;
    let names = js_string_seq(&names, "names")?;
    let x = matrix(&x, "x", names.len(), None)?;
    to_js_value(&econ::project_pca(&fit, &x, &names).map_err(to_js_err)?)
}

/// Reconstruct variables from retained component scores using a stored PCA fit.
/// @param fit - Training fit supplying the loadings, original means and scales.
/// @param scores - Finite score rows or a flat row-major buffer, one column per retained component in fitted order.
/// @returns One reconstruction per row in the original variable order and units.
/// @throws Error - Throws for an inconsistent fit, mismatched component count, nonfinite scores or numerical failure.
#[wasm_bindgen(js_name = reconstructPca, unchecked_return_type = "number[][]")]
pub fn reconstruct_pca(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] scores: JsValue,
) -> Result<JsValue, JsValue> {
    let fit: econ::PcaFit = object(&fit, "fit")?;
    let scores = matrix(&scores, "scores", fit.components, None)?;
    to_js_value(&econ::reconstruct_pca(&fit, &scores).map_err(to_js_err)?)
}

/// Transform a chronological series using one of the seven stationarity codes.
/// @param values - Finite original levels in date order. Codes 4 through 7 require strictly positive values.
/// @param code - Integer from 1 through 7 for levels, first or second differences, logs, first or second log differences, or changes in fractional growth.
/// @returns Chronological Float64Array, shortened by the number of leading observations needed by the transformation.
/// @throws Error - Throws for invalid codes or values, too few observations or unrepresentable arithmetic.
#[wasm_bindgen(js_name = transform)]
pub fn transform(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] values: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] code: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let code = js_uint(&code, "code")?;
    econ::transform(&numbers(&values, "values")?, code)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// Recover original levels from transformed observations or forecast paths.
/// @param values - Finite transformed observations in chronological order.
/// @param code - Integer stationarity code from 1 through 7, matching the forward transform.
/// @param anchors - Prior levels in chronological order. Supply none for codes 1 and 4, one for 2 and 5, or two for 3, 6 and 7. Codes 5 through 7 require positive anchors.
/// @returns Float64Array of reconstructed levels aligned with the transformed path.
/// @throws Error - Throws for invalid codes, an incorrect anchor count, inadmissible levels or numerical failure.
#[wasm_bindgen(js_name = inverseTransform)]
pub fn inverse_transform(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] values: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] code: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] anchors: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let code = js_uint(&code, "code")?;
    let values = numbers(&values, "values")?;
    let anchors = numbers(&anchors, "anchors")?;
    econ::inverse_transform(&values, code, &anchors)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// Fit an unrestricted vector autoregression and compute recursive shock responses.
/// @param x - Chronological finite rows or a flat row-major buffer with one column per series in the declared order.
/// @param spec - Series names, positive lag order, intercept choice and positive forecast horizon H.
/// @returns Equation-major coefficients, historical contributions, Granger tests, stability, forecasts and variance shares at 1 through H and responses at 0 through H.
/// @throws Error - Throws for malformed data, insufficient sample, rank loss, invalid covariance or numerical failure.
#[wasm_bindgen(js_name = econVar, unchecked_return_type = "generated.econ.VarFit")]
pub fn var(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::VarSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::var(&x, &spec).map_err(to_js_err)?)
}

/// Compare candidate VAR orders using the same estimation dates for every lag order.
/// @param x - Finite ordered series as chronological rows or a flat row-major buffer, one column per name.
/// @param spec - Series names and intercept flag. The positive lag count sets the maximum candidate order. Supply a positive horizon as for var.
/// @returns Common observation count, AIC, HQ and BIC choices and criterion values for every candidate.
/// @throws Error - Throws for malformed series, too few dates, singular candidate fits or numerical failure.
#[wasm_bindgen(js_name = selectLags, unchecked_return_type = "generated.econ.LagSelection")]
pub fn select_lags(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::VarSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::select_lags(&x, &spec).map_err(to_js_err)?)
}

/// Estimate conditional ARIMA dynamics and forecast in the original series units.
/// @param y - Finite, evenly spaced levels, oldest first.
/// @param spec - AR, difference and MA orders, intercept choice and forecast horizon. Set select_p for BIC order selection with zero MA order.
/// @returns Coefficients including positive-sign MA terms, innovations, stability diagnostics, order criteria, forecasts and their variances.
/// @throws Error - Throws for invalid orders, short samples, nonstationary or noninvertible fits, or numerical failure.
#[wasm_bindgen(js_name = arima, unchecked_return_type = "generated.econ.ArimaFit")]
pub fn arima(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArimaSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    to_js_value(&econ::arima(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate serial dependence using exact calendar pairs when period codes are supplied.
/// @param y - Finite series in observation order, one value per period.
/// @param spec - Maximum lag, fitted degrees of freedom, HAC kernel (bartlett, parzen, tukey_hanning or quadratic_spectral), bandwidth, demeaning flag and optional integer periods or second series. Zero bandwidth selects lag zero. Positive b sets scale b + 1, using all pairs for quadratic spectral.
/// @returns Pair counts, autocorrelations, partial autocorrelations, optional cross-correlations, long-run covariance and Ljung–Box diagnostics when available.
/// @throws Error - Throws for invalid lag or bandwidth choices, incompatible series, degenerate variation or numerical failure.
#[wasm_bindgen(js_name = correlogram, unchecked_return_type = "generated.econ.CorrelogramFit")]
pub fn correlogram(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CorrelogramSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    to_js_value(&econ::correlogram(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Test a scalar metric or paired difference with a circular block bootstrap.
/// @param a - At least two finite consecutive observations in chronological order, in the units expected by the metric.
/// @param b - A second series aligned with a, resampled using the same indices, or null for a one-sample test.
/// @param metric - Deterministic synchronous function returning one finite number. Each call receives a fresh Float64Array containing the original series or one bootstrap sample.
/// @param spec - Unsigned 32-bit seed and block_length from one through half the sample size. Optional settings are replications B (at least two, default 999), level in (0, B/(B+1)] (default 0.95) and null_value in metric units (default zero).
/// @returns Original estimates, tested value (a or a minus b), bootstrap standard error, symmetric confidence interval and two-sided p-value from centered absolute deviations with a plus-one correction.
/// @throws Error - Throws for invalid data, settings, an asynchronous or invalid callback result, or degenerate bootstrap variation. Exceptions from the metric propagate unchanged.
#[wasm_bindgen(js_name = metricTest, unchecked_return_type = "generated.econ.MetricTest")]
pub fn metric_test(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] a: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | null")] b: JsValue,
    #[wasm_bindgen(unchecked_param_type = "(sample: Float64Array) => number")] metric: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MetricSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let metric = metric
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("metric", "expected a synchronous function"))?;
    let a = numbers(&a, "a")?;
    let b = (!b.is_null()).then(|| numbers(&b, "b")).transpose()?;
    // Keep the thrown JS object intact while unwinding through the Rust estimator.
    let mut exception = None;
    let evaluate = |sample: &[f64]| {
        call_sync(&metric, "metric", Some(&Float64Array::from(sample)))
            .and_then(|value| js_f64(&value, "metric result"))
            .map_err(|error| {
                exception = Some(error);
                finstack_quant_core::Error::Validation("Metric callback failed".into())
            })
    };
    let result = econ::metric_test(&a, b.as_deref(), evaluate, &specification(&spec)?);
    if let Some(error) = exception {
        return Err(error);
    }
    to_js_value(&result.map_err(to_js_err)?)
}

/// Test equality of two Sharpe ratios using paired returns and a Bartlett HAC standard error.
/// @param a - At least three finite decimal excess returns in consecutive periods, oldest first.
/// @param b - Second strategy's finite decimal excess returns for exactly the same periods as a.
/// @param spec - Positive periods_per_year for square-root annualization, bandwidth from zero through the sample size minus one, and confidence level strictly between zero and one.
/// @returns Annualized sample Sharpe ratios, their difference (a minus b), standard error, normal statistic, two-sided p-value and confidence bounds.
/// @throws Error - Throws for mismatched samples, invalid settings, zero volatility, a degenerate comparison or numerical failure.
#[wasm_bindgen(js_name = sharpeTest, unchecked_return_type = "generated.econ.SharpeTest")]
pub fn sharpe_test(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] a: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] b: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SharpeSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let a = numbers(&a, "a")?;
    let b = numbers(&b, "b")?;
    to_js_value(&econ::sharpe_test(&a, &b, &specification(&spec)?).map_err(to_js_err)?)
}

/// Test the unit-root null with a fixed-order augmented Dickey–Fuller regression.
/// @param y - Finite, equally spaced levels in chronological order without gaps.
/// @param spec - Number of lagged differences (zero for plain Dickey–Fuller) and a regression choice of "none", "constant" or "trend" (constant and linear trend).
/// @returns Effective sample size, test statistic, asymptotic MacKinnon left-tail p-value and finite-sample critical values at 1%, 5% and 10%.
/// @throws Error - Throws for invalid settings, insufficient observations, a degenerate regression or numerical failure.
#[wasm_bindgen(js_name = adf, unchecked_return_type = "generated.econ.AdfTest")]
pub fn adf(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.AdfSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    to_js_value(&econ::adf(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate the Hurst exponent from the scaling of level differences across lags.
/// @param y - Finite, equally spaced levels in chronological order without gaps.
/// @param maxLag - Largest integer lag in periods, from two through the number of levels minus two.
/// @returns Log-log slope and population standard deviations of differences at lags one through maxLag. The slope alone does not establish stationarity.
/// @throws Error - Throws for invalid lags, insufficient observations, constant differences at any included lag or numerical failure.
#[wasm_bindgen(js_name = hurst, unchecked_return_type = "generated.econ.HurstFit")]
pub fn hurst(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(js_name = "maxLag", unchecked_param_type = "number")] max_lag: JsValue,
) -> Result<JsValue, JsValue> {
    let max_lag = js_uint(&max_lag, "maxLag")?;
    to_js_value(&econ::hurst(&numbers(&y, "y")?, max_lag).map_err(to_js_err)?)
}

/// Estimate mean reversion by fitting an AR(1) with an intercept.
/// @param y - At least three finite, equally spaced levels in chronological order without gaps.
/// @returns Transition count, intercept, slope phi, equilibrium level and half-life of the deviation magnitude in observation periods. Half-life is zero for phi equal to zero. Both equilibrium and half-life are null when the magnitude of phi is at least one.
/// @throws Error - Throws for insufficient observations, constant lagged levels or numerical failure.
#[wasm_bindgen(js_name = meanReversion, unchecked_return_type = "generated.econ.MeanReversion")]
pub fn mean_reversion(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::mean_reversion(&numbers(&y, "y")?).map_err(to_js_err)?)
}

/// Balance a transaction table by nonnegative RAS or sign-preserving GRAS.
/// @param spec - Supplier and purchaser labels, transaction rows, direct margins or fixed accounts in a common unit, scaling rule, tolerance and iteration limit.
/// @returns Balanced transaction rows and convergence diagnostics in sector order.
/// @throws Error - Throws for invalid dimensions, inconsistent totals, infeasible margins or an unsuccessful iteration.
#[wasm_bindgen(js_name = balance, unchecked_return_type = "generated.econ.BalanceFit")]
pub fn balance(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BalanceSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::balance(&specification(&spec)?).map_err(to_js_err)?)
}

/// Split changes in sector output into technology and final-demand contributions.
/// @param spec - Two input-output tables with matching sectors, units and valuation. Use additive changes by default or choose multiplicative ratios.
/// @returns Output changes and contributions from technology and final demand in base-period sector order.
/// @throws Error - Throws for invalid tables, incompatible sector labels, a singular system or numerical failure.
#[wasm_bindgen(js_name = decompose, unchecked_return_type = "generated.econ.DecompositionFit")]
pub fn decompose(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DecompositionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::decompose(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve a finite discounted Markov decision problem by policy or value iteration.
/// @param spec - State and action labels, state-major rewards and feasibility, transitions ordered by state, action and next state, discount in [0,1), method, tolerance and iteration limit.
/// @returns State values, zero-based optimal action indices, induced transition matrix and convergence diagnostics.
/// @throws Error - Throws for invalid dimensions, infeasible states, invalid transition probabilities or convergence failure.
#[wasm_bindgen(js_name = bellman, unchecked_return_type = "generated.econ.BellmanFit")]
pub fn bellman(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BellmanSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::bellman(&specification(&spec)?).map_err(to_js_err)?)
}

/// Filter and smooth a linear Gaussian state-space model with fixed parameters.
/// @param y - Flat date-major observations with one value per series per date. Use null for a missing measurement.
/// @param spec - Initial state moments, transition and measurement matrices in row-major order, offsets, noise covariances and forecast horizon.
/// @returns Date-major predicted, filtered and smoothed states, observation forecasts, covariance arrays and Gaussian log likelihood.
/// @throws Error - Throws for invalid dimensions, nonfinite observations or parameters, invalid covariances or numerical failure.
#[wasm_bindgen(js_name = kalman, unchecked_return_type = "generated.econ.KalmanFit")]
pub fn kalman(
    #[wasm_bindgen(unchecked_param_type = "readonly (number | null)[] | Float64Array")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.KalmanSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = super::input::nullable_numbers(&y, "y")?;
    to_js_value(&econ::kalman(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Solve a sector input-output system and trace demand and cost shocks.
/// @param spec - Ordered sector labels, square intersectoral transactions, final demand, demand shocks in output units and cost shocks in price units.
/// @returns Sector outputs, quantity changes and price responses in the declared sector order.
/// @throws Error - Throws for incompatible sectors or dimensions, nonfinite values, invalid accounts or an unsolvable system.
#[wasm_bindgen(js_name = leontief, unchecked_return_type = "generated.econ.IoFit")]
pub fn leontief(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::leontief(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve a linear backward-looking equilibrium and simulate its shock paths.
/// @param spec - Variable and shock names, row-major system matrices, constant, optional initial conditions, date-major innovations and horizon including impact.
/// @returns Steady state, transition and impact matrices, impulse responses, simulated levels and solution diagnostics.
/// @throws Error - Throws for incompatible shapes or labels, nonfinite inputs, an unsolvable system or an unrepresentable result.
#[wasm_bindgen(js_name = equilibrium, unchecked_return_type = "generated.econ.EquilibriumFit")]
pub fn equilibrium(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EconomySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::equilibrium(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a VAR variance decomposition: one row per horizon and response.
///
/// Free-function twin of Python `VarFit.to_arrow` (Rust `VarFit::to_fevd_table`).
/// @param fit - `VarFit` returned by `var`.
/// @returns `TableEnvelope` with columns `horizon` (from one), `response` and one column per shock in `spec.names` order holding its decimal share of the response's forecast error variance.
/// @throws Error - Throws if `fit` does not match the `VarFit` schema, the shares are not whole horizons, or a series is named `horizon` or `response`.
#[wasm_bindgen(js_name = varFevdTable, unchecked_return_type = "TableEnvelope")]
pub fn var_fevd_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VarFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::VarFit::to_fevd_table)
}

/// Tabulate principal component loadings: one row per original series.
///
/// Free-function twin of Python `PcaFit.to_arrow` (Rust `PcaFit::to_table`).
/// @param fit - `PcaFit` returned by `pca`.
/// @returns `TableEnvelope` with `name` and `pc1` through `pcK` loadings in decreasing variance order.
/// @throws Error - Throws if `fit` does not match the `PcaFit` schema or a loading row does not hold one value per component.
#[wasm_bindgen(js_name = pcaTable, unchecked_return_type = "TableEnvelope")]
pub fn pca_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::PcaFit::to_table)
}

/// Tabulate a simulated equilibrium path: one row per period.
///
/// Free-function twin of Python `econ.equilibrium_table` (Rust `EquilibriumFit::to_table`).
/// @param fit - `EquilibriumFit` returned by `equilibrium`.
/// @returns `TableEnvelope` with `period` (zero on impact) and one column per variable holding its simulated level.
/// @throws Error - Throws if `fit` does not match the `EquilibriumFit` schema, the simulation is not whole periods, or a variable is named `period`.
#[wasm_bindgen(js_name = equilibriumTable, unchecked_return_type = "TableEnvelope")]
pub fn equilibrium_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EquilibriumFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::EquilibriumFit::to_table)
}

/// Tabulate a balanced flow matrix: one row per supplier.
///
/// Free-function twin of Python `econ.balance_table` (Rust `BalanceFit::to_table`).
/// @param fit - `BalanceFit` returned by `balance`.
/// @returns `TableEnvelope` with `sector`, one column per purchaser holding the balanced flow, `row_target` and `row_residual`.
/// @throws Error - Throws if `fit` does not match the `BalanceFit` schema, a row does not hold one flow per purchaser, or a purchaser repeats a key column.
#[wasm_bindgen(js_name = balanceTable, unchecked_return_type = "TableEnvelope")]
pub fn balance_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BalanceFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::BalanceFit::to_table)
}

/// Tabulate autocorrelations, covariances and pair counts by lag, starting at zero.
/// @param fit - Complete CorrelogramFit record with the original ordering and units.
/// @returns A TableEnvelope of autocorrelations, covariances and pair counts by lag, starting at zero.
/// @throws Error - Throws for a malformed CorrelogramFit or incompatible table dimensions.
#[wasm_bindgen(js_name = correlogramTable, unchecked_return_type = "TableEnvelope")]
pub fn correlogram_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CorrelogramFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::CorrelogramFit::to_table)
}

/// Tabulate predicted, filtered and smoothed means in state units by period and state.
/// @param fit - Complete KalmanFit record with the original ordering and units.
/// @returns A TableEnvelope of predicted, filtered and smoothed means in state units by period and state.
/// @throws Error - Throws for a malformed KalmanFit or incompatible table dimensions.
#[wasm_bindgen(js_name = kalmanTable, unchecked_return_type = "TableEnvelope")]
pub fn kalman_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.KalmanFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::KalmanFit::to_table)
}

/// Tabulate conditional means and variances by forecast horizon, starting at one.
/// @param fit - Complete ArimaFit record with the original ordering and units.
/// @returns A TableEnvelope of conditional means and variances by forecast horizon, starting at one.
/// @throws Error - Throws for a malformed ArimaFit or incompatible table dimensions.
#[wasm_bindgen(js_name = arimaTable, unchecked_return_type = "TableEnvelope")]
pub fn arima_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArimaFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ArimaFit::to_table)
}

/// Tabulate sector output changes split into demand and technology effects in output units.
/// @param fit - Complete DecompositionFit record with the original ordering and units.
/// @returns A TableEnvelope of sector output changes split into demand and technology effects in output units.
/// @throws Error - Throws for a malformed DecompositionFit or incompatible table dimensions.
#[wasm_bindgen(js_name = decomposeTable, unchecked_return_type = "TableEnvelope")]
pub fn decompose_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DecompositionFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DecompositionFit::to_table)
}
