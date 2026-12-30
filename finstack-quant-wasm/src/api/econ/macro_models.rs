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
/// @returns Balanced transactions and convergence diagnostics in sector order. With fixed accounts, table contains an IoSpec with the adjusted transactions and supplied margins. Direct row and column targets leave table null. Subsequent analyses apply their own sign restrictions.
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

/// Solve a finite discounted Markov decision problem by policy, value or Anderson-accelerated value iteration.
/// @param spec - State and action labels, state-major rewards and feasibility, transitions ordered by state, action and next state, discount in [0,1), positive tolerance and iteration limit. Use policy_iteration, value_iteration or anderson. Anderson accepts an extrapolation only when it improves the Bellman residual.
/// @returns State values, zero-based optimal action indices, induced transition matrix and convergence diagnostics.
/// @throws Error - Throws for invalid dimensions, infeasible states, invalid transition probabilities or convergence failure.
/// @example
/// ```ts
/// const fit = econ.bellman({
///   states: ["empty", "stocked"], actions: ["hold", "sell"],
///   rewards: [0, 0, 0, 2], feasible: [true, false, true, true],
///   transitions: [0, 1, 0, 0, 0, 1, 1, 0],
///   discount: 0.5, method: "anderson", tolerance: 1e-10, max_iterations: 100
/// });
/// console.log(fit.values, fit.policy);
/// ```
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
/// @param spec - Supply unique sectors, nonnegative transactions with suppliers in rows and purchasers in columns, and final_demand by supplier in the same monetary unit. Omitted output and value_added are derived from the margins. Use demand_shock or named_demand_shock for changes in table units. Fixed output changes replace the corresponding demand equations. Omitted shocks are zero. Supply cost_shock and tax_shock as additive decimal changes per unit of output. Optional household_consumption requires income and requests closed multipliers.
/// @returns Sector accounts, multipliers and quantity changes in sector order. leontief_price_change applies the transposed Leontief inverse to the combined cost and tax shock. ghosh_price_change applies the Ghosh inverse to that same vector. Both are changes from unit prices. ghosh_value_change is in monetary units. network.domar_weights divide sector sales by total value added. network.domar_concentration sums their squares and can exceed one. network.downstreamness gives the open output multiplier, zero for inactive sectors.
/// @throws Error - Throws for invalid labels, shapes, flows or shocks, inconsistent margins, activity in a zero-output sector, nonpositive aggregate value added, an unproductive system, excessive workspace or numerical failure.
/// @example
/// ```ts
/// const prices = econ.leontief({
///   sectors: ["Energy", "Industry"],
///   transactions: [[0, 4], [0, 0]],
///   final_demand: [28, 16],
///   demand_shock: [0, 4],
///   cost_shock: [0.125, 0]
/// });
/// console.log(prices.leontief_price_change, prices.ghosh_price_change);
/// console.log(prices.network.domar_weights);
/// ```
#[wasm_bindgen(js_name = leontief, unchecked_return_type = "generated.econ.IoFit")]
pub fn leontief(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::leontief(&specification(&spec)?).map_err(to_js_err)?)
}

/// Aggregate regional accounts and split intermediate and final trade by origin and destination.
/// @param spec - Supply table with supplier rows, purchaser columns and final-use columns by destination and category in one monetary unit. Optional region_map and industry_map apply once before coefficients are computed. Unmapped labels stay unchanged. Optional extraction names post-aggregation regions, mode complete, backward, forward or partial and removal share in (0, 1]. Complete extraction requires one.
/// @returns Aggregated table, global accounts including requested extraction losses, and source-major blocks with zero-based sector and use indices. Trade matrices have source rows, destination columns and zero domestic trade. Domestic sales remain in the diagonal blocks. Regions follow first producer appearance.
/// @throws Error - Throws for inconsistent margins, unknown labels, inactive extraction regions, invalid shares, an unproductive system, excessive workspace or numerical failure.
/// @example
/// ```ts
/// const table = {
///   sectors: [{region: "A", industry: "goods"}, {region: "B", industry: "services"}],
///   uses: [{region: "A", category: "households"}, {region: "B", category: "households"}],
///   transactions: [[20, 5], [20, 0]], demand: [[70, 5], [10, 20]],
///   output: [100, 50], value_added: [60, 45],
///   metadata: {
///     region: "A and B", year: 2020, unit: "million CAD", valuation: "basic prices",
///     source: "Two-region synthetic example", final_demand_label: "Final sales",
///     primary_input_label: "Value added"
///   }
/// };
/// const flows = econ.regional({ table });
/// const emissions = econ.footprint({
///   table,
///   satellites: [{ name: "emissions", unit: "t CO2", production: [10, 10], direct: [1, 1] }],
///   demand_shock: [[7.8, 0], [0, 0]]
/// });
/// const exportsB = econ.valueChain({ table, exporter: "B" });
/// console.log(flows.trade, emissions.accounts[0].impact, exportsB.vs_share);
/// ```
#[wasm_bindgen(js_name = regional, unchecked_return_type = "generated.econ.RegionalFit")]
pub fn regional(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RegionalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::regional(&specification(&spec)?).map_err(to_js_err)?)
}

/// Trace physical flows through production and final consumption across regions.
/// @param spec - Supply a balanced regional table and one or more named satellites. Each satellite has its own physical unit, signed production flows by sector and direct flows by final use. Optional region_map and industry_map aggregate flows before computing intensities. Optional demand_shock adds monetary changes by supplier row and final-use column with direct flows fixed. For a later period supply current with matching labels and units. The default polar decomposition switches intensity, technology and final_demand. To split final demand, replace it with level, mix and destination in the requested factors order.
/// @returns Aggregated table, region and industry labels and accounts in satellite order. Each account gives physical intensities and multipliers per monetary unit, embodied flows, territorial and consumption totals including direct use, and any demand impact and two-period contributions.
/// @throws Error - Throws for incompatible dimensions, labels or units, invalid aggregation, production flows at inactive sectors, negative shocked demand, unsupported factor orders, excessive workspace or failed reconciliation.
#[wasm_bindgen(js_name = footprint, unchecked_return_type = "generated.econ.FootprintFit")]
pub fn footprint(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FootprintSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::footprint(&specification(&spec)?).map_err(to_js_err)?)
}

/// Trace domestic and foreign content in one region's gross exports.
/// @param spec - Supply a balanced regional table with nonnegative supplier-by-purchaser transactions and destination-labelled final sales in one monetary unit. Set exporter to an exact production region label, including for a region without exports.
/// @returns Gross exports, domestic and foreign content, returning value, pure double counting and the nine Koopman–Wang–Wei terms in equation (36) order, with industry contributions in input order. Amounts use table units. Shares are decimals, absent for zero exports. Combined forward and backward participation can exceed one.
/// @throws Error - Throws for an unknown exporter, invalid accounts, an unproductive system, excessive workspace or failed export reconciliation.
#[wasm_bindgen(js_name = valueChain, unchecked_return_type = "generated.econ.ValueChainFit")]
pub fn value_chain(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ValueChainSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::value_chain(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve selected unit demand or unit cost responses from sparse technical coefficients.
/// @param spec - Supply distinct sectors and positive coefficients per unit of purchaser output, each with zero-based supplier and purchaser indices. Omit zero entries. Select distinct zero-based columns or omit for all. Set transpose for the price dual and aggregate_only to omit sector values. Supply a positive block_size for simultaneous solves. Optional groups label sectors for summation and default to one total.
/// @returns Responses in requested column order, each with group totals in first-appearance order. Sector values follow the input order and are omitted for aggregate_only. Residuals are per group for dual aggregation and per column otherwise. Diagnostics include factor entries, fill and estimated workspace bytes.
/// @throws Error - Throws for invalid labels, duplicate coordinates, invalid indices, nonpositive entries, an unproductive system, excessive work or storage, or failed residual checks.
/// @example
/// ```ts
/// const requirements = econ.sparseIo({
///   sectors: ["A", "B"],
///   coefficients: [
///     { supplier: 0, purchaser: 0, value: 0.2 },
///     { supplier: 0, purchaser: 1, value: 0.1 },
///     { supplier: 1, purchaser: 0, value: 0.2 }
///   ],
///   columns: [0], transpose: false, aggregate_only: false, block_size: 1
/// });
/// console.log(requirements.values[0], requirements.residuals);
/// ```
#[wasm_bindgen(js_name = sparseIo, unchecked_return_type = "generated.econ.SparseIoFit")]
pub fn sparse_io(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SparseIoSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::sparse_io(&specification(&spec)?).map_err(to_js_err)?)
}

/// List official input-output releases or verify supplied files against pinned digests.
/// @param spec - Filter by provider (oecd_icio, wiod, exiobase_pxp, exiobase_ixi or gloria), release string and calendar year. Supply all three for file verification. Each file needs a safe name, bytes as integers from 0 to 255, a lowercase SHA-256 digest in sha256, source and licence. Pass existing manifests as cache. Set replace to true to allow changed content or provenance for the same provider, release, year and name. Use empty files and cache arrays for a catalogue query.
/// @returns Matching releases with year ranges and URLs, the complete updated manifest and names reused without changes. This call performs no network requests or filesystem writes.
/// @throws Error - Throws for unavailable releases or years, unsafe names, invalid metadata, digest mismatches or conflicting cache entries.
/// @example
/// ```ts
/// const catalogue = econ.ioCatalogue({
///   provider: "oecd_icio", release: "2023", year: 2020,
///   files: [], cache: [], replace: false
/// });
/// console.log(catalogue.releases);
/// ```
#[wasm_bindgen(js_name = ioCatalogue, unchecked_return_type = "generated.econ.IoCatalogueFit")]
pub fn io_catalogue(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoCatalogueSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::io_catalogue(&specification(&spec)?).map_err(to_js_err)?)
}

/// Inspect signed flows and inconsistent margins before repairing an input-output table.
/// @param spec - Supply the original bytes as integers from 0 to 255, optional hexadecimal sha256, metadata including year and monetary units and format csv, tsv, text, xls or xlsx. Select a ZIP member by exact path and a worksheet by name or zero-based index. Layout generic needs sectors in supplier and purchaser order and uses for the final columns. Only a generic workbook permits zero_non_numeric substitution. Layouts wiod2013 and oecd_icio infer labels. Set merge_subdivisions to false to retain the original OECD axes.
/// @returns Regional table in source units, digest, selections, applied layout and substitutions. The output vector uses the reported sales column, then the bottom output row, then total sales. Value added is reported or derived without clipping. sales_rounding subtracts sales from output. purchase_rounding subtracts purchases and primary inputs from the separate purchase_output row when present, otherwise from output. Missing purchase_output is null. Use readIo for validated accounts.
/// @throws Error - Throws for malformed or excessive inputs, digest mismatch, ambiguous selection, invalid years, labels, dimensions or numeric fields, subdivision merging or numerical overflow.
/// @example
/// ```ts
/// const inspection = econ.inspectIo({
///   bytes: Array.from(new TextEncoder().encode("-2,12")),
///   format: "csv", layout: "generic",
///   sectors: [{ region: "A", industry: "goods" }],
///   uses: [{ region: "A", category: "households" }],
///   metadata: {
///     region: "A", year: 2020, unit: "million CAD", valuation: "basic prices",
///     source: "Synthetic CSV", final_demand_label: "Final sales",
///     primary_input_label: "Value added"
///   }
/// });
/// console.log(inspection.table.transactions, inspection.purchase_rounding);
/// ```
#[wasm_bindgen(js_name = inspectIo, unchecked_return_type = "generated.econ.IoInspection")]
pub fn inspect_io(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoReadSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::inspect_io(&specification(&spec)?).map_err(to_js_err)?)
}

/// Read an input-output table from supplied file bytes and derive balanced sector accounts.
/// @param spec - Supply the entire file in bytes as an array of integers from 0 to 255, optional hexadecimal sha256, metadata with year, source, unit and valuation, and format csv, tsv, text, xlsx or xls. Select an outer ZIP member by safe path. A workbook with multiple sheets requires a sheet selector with kind "name" or "index" and the exact name or zero-based position in value. Layout generic expects a headerless rectangle with sectors labelling supplier rows and purchaser columns and uses labelling the final columns. Set zero_non_numeric only for a generic workbook to replace nonnumeric cells. Layout wiod2013 or an oecd_icio object with release and merge_subdivisions reads labels from the file.
/// @returns Regional table, national accounts with final uses combined, digest of the original bytes, selected member and sheet, applied layout, substitutions with one-based cell addresses and sector residuals in table units. sales_rounding subtracts intermediate and final sales from output. purchase_rounding subtracts purchases and primary inputs from output.
/// @throws Error - Throws for empty or excessive inputs, unsafe or ambiguous selections, digest mismatch, malformed files, unsupported layouts or inconsistent labels, dimensions or margins.
/// @example
/// ```ts
/// const file = econ.readIo({
///   bytes: Array.from(new TextEncoder().encode("0,100")),
///   format: "csv", layout: "generic",
///   sectors: [{ region: "A", industry: "goods" }],
///   uses: [{ region: "A", category: "households" }],
///   metadata: {
///     region: "A", year: 2020, unit: "million CAD", valuation: "basic prices",
///     source: "Synthetic CSV", final_demand_label: "Final sales",
///     primary_input_label: "Value added"
///   }
/// });
/// console.log(file.sha256, econ.leontief(file.national).output);
/// ```
#[wasm_bindgen(js_name = readIo, unchecked_return_type = "generated.econ.IoReadFit")]
pub fn read_io(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoReadSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::read_io(&specification(&spec)?).map_err(to_js_err)?)
}

/// Clear product and factor markets in a CES production network at fixed nominal GDP.
/// @param spec - Supply balanced table accounts without linear scenarios. Sector and household elasticities are nonnegative and default to one. Optional intermediate_elasticity adds an inner CES nest by sector. Benchmark markups are price over cost ratios of at least one, default one. Factors default to a single input. Use categories for common factor shares summing to one or payments for sector-by-factor amounts excluding profits. Supply natural log changes in productivity and markup_shocks by sector and endowments by factor, default zero. Set adjust_negative to true to replace negative flows with zero before validation. Choose newton (default) or fixed_point for prices. Log tolerance must be positive and at most 1e-4 (default 1e-10). Each loop defaults to 200 iterations.
/// @returns Relative prices and wages, sales, quantities at benchmark prices, profits, cost and spending shares, nominal and real GDP in table units, the price index, factor residuals, accepted iterations and any flow adjustments.
/// @throws Error - Throws for incompatible accounts, invalid elasticities or factor payments, an unproductive network, excessive work, singular systems or failed market clearing.
/// @example
/// ```ts
/// const network = {
///   table: { sectors: ["A"], transactions: [[0]], final_demand: [100] },
///   productivity: [0.09531017980432493]
/// };
/// const economy = econ.networkEquilibrium(network);
/// const effects = econ.incidence({ network, scales: [0, 0.5, 1], full: false, step: 0.001 });
/// console.log(economy.real_gdp, effects.curves);
/// ```
#[wasm_bindgen(js_name = networkEquilibrium, unchecked_return_type = "generated.econ.NetworkFit")]
pub fn network_equilibrium(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NetworkSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::network_equilibrium(&specification(&spec)?).map_err(to_js_err)?)
}

/// Measure price incidence, aggregate output responses and the cost of benchmark markups.
/// @param spec - Supply a CES network with natural log shocks and one or more finite scales multiplying all shocks together. For the central difference check supply a positive step whose square is at least Number.EPSILON. Central checks clear markets to at most 1e-13 and small steps amplify roundoff in curvature. Set full to true to include derivatives by primitive, ordered by sector productivity, factor endowment and sector markup.
/// @returns Revenue and cost Domar weights, price and wage responses, technology, supply and allocation effects, directional derivatives and solved log real GDP changes in scale order. The adjustments list records replacements of negative benchmark flows at calibration. The output gap compares efficient and observed log real GDP. The Harberger approximation uses efficient-point curvature. Full results add the gradient, analytical and central difference Hessians and price and wage Jacobians.
/// @throws Error - Throws for invalid accounts or shock settings, excessive work or storage, singular derivatives or failed equilibrium solves.
#[wasm_bindgen(js_name = incidence, unchecked_return_type = "generated.econ.IncidenceFit")]
pub fn incidence(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IncidenceSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::incidence(&specification(&spec)?).map_err(to_js_err)?)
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
