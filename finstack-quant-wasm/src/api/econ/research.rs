//! Strategy selection, joint bootstrap inference and cross-sectional signal studies.

use super::evaluation::keyed_result;
use super::input::{matrix, numbers, object, specification};
use crate::utils::input::{call_sync, invalid_type, is_plain_object, js_f64, js_string};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use js_sys::{Array, ArrayBuffer, Float64Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;

fn metric_values(value: JsValue) -> Result<econ::MetricValues, JsValue> {
    if let Some(x) = value.as_f64() {
        return Ok(econ::MetricValues::Scalar(x));
    }
    if !is_plain_object(&value) {
        return Err(invalid_type(
            "metric result",
            "expected a number or a plain object of numbers",
        ));
    }
    // Read each value directly. JSON object decoding would omit undefined
    // properties and could silently shrink a family of hypotheses.
    let values = Object::from(value);
    let entries = Object::keys(&values)
        .iter()
        .map(|key| {
            let name = js_string(&key, "metric name")?;
            let value = js_f64(&Reflect::get(&values, &key)?, "metric result")?;
            Ok((name, value))
        })
        .collect::<Result<_, JsValue>>()?;
    Ok(econ::MetricValues::Named(entries))
}

/// Test one statistic or an entire family with the same circular blocks of dates.
/// @param data - Consecutive observations, oldest first, as rows or a flat row-major buffer with one column per name. Keep the same dates for all input series.
/// @param metric - Deterministic synchronous function of fresh Float64Array rows, called on the original sample and each resample. Return one finite number (key "value") or a nonempty plain object with the same nonblank names and finite values on every draw. Apply any annualization consistently.
/// @param spec - Unique input names in column order, unsigned 32-bit seed and block_length from 1 through half the row count. Use at least two replications B (default 999) and level in (0, B/(B+1)] (default 0.95). Supply null_values in metric units keyed by every output, or omit for zero targets. Choose alternative "two_sided" (default), "greater" or "less" and adjustment "romano_wolf" (default) or any method of adjustPValues.
/// @returns Tests sorted by output label with estimates, pointwise and simultaneous bounds, raw and adjusted probabilities, and the covariance matrix in the same order. Unbounded endpoints are null. Simultaneous bounds use the maximum standardized error regardless of p-value adjustment.
/// @throws TypeError - Supply numeric rows, a synchronous callback and a specification object.
/// @throws Error - Throws for invalid data, settings, changing callback shape, nonfinite outputs, unresolvable variation, excessive work or numerical failure. Async callbacks are rejected. Exceptions raised by the callback propagate unchanged.
/// @see Politis and Romano (1992). A Circular Block-Resampling Procedure for Stationary Data. https://statistics.stanford.edu/technical-reports/circular-block-resampling-procedure-stationary-data
/// @see Romano and Wolf (2005). Stepwise Multiple Testing as Formalized Data Snooping. https://doi.org/10.1111/j.1468-0262.2005.00615.x
#[wasm_bindgen(js_name = jointMetricTest, unchecked_return_type = "generated.econ.JointMetricTest")]
pub fn joint_metric_test(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] data: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "(sample: Float64Array[]) => number | Record<string, number>"
    )]
    metric: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.JointMetricSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::JointMetricSpec = specification(&spec)?;
    let width = spec.names.len();
    let data = matrix(&data, "data", width, None)?;
    let metric = metric
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("metric", "expected a synchronous function"))?;
    let mut exception = None;
    let evaluate = |sample: &[f64]| {
        // The estimator checks width before calling us. Copy every row so user
        // mutations and retained references can never reach the WASM heap.
        let rows = Array::new();
        for row in sample.chunks_exact(width) {
            rows.push(&Float64Array::from(row));
        }
        call_sync(&metric, "metric", Some(&rows))
            .and_then(metric_values)
            .map_err(|error| {
                exception = Some(error);
                finstack_quant_core::Error::Validation("Metric callback failed".into())
            })
    };
    let result = econ::joint_metric_test(&data, evaluate, &spec);
    if let Some(error) = exception {
        return Err(error);
    }
    keyed_result(&result.map_err(to_js_err)?)
}

/// Correct raw probabilities for multiple testing over a declared family.
/// @param pValues - Nonempty vector of finite, unadjusted probabilities from zero through one, in reporting order.
/// @param adjustment - "holm" or "bonferroni" for family-wise control, "benjamini_hochberg" or "benjamini_yekutieli" for false discovery rate control. Use jointMetricTest for Romano–Wolf.
/// @returns A Float64Array of adjusted probabilities in the same order as the inputs.
/// @throws TypeError - Supply a numeric vector and a string adjustment name.
/// @throws Error - Throws for unsupported adjustments, invalid probabilities, an empty family or excessive workspace.
/// @see Holm (1979). A Simple Sequentially Rejective Multiple Test Procedure. https://www.jstor.org/stable/4615733
/// @see Benjamini and Hochberg (1995). Controlling the False Discovery Rate. https://doi.org/10.1111/j.2517-6161.1995.tb02031.x
/// @see Benjamini and Yekutieli (2001). The Control of the False Discovery Rate in Multiple Testing under Dependency. https://doi.org/10.1214/aos/1013699998
#[wasm_bindgen(js_name = adjustPValues)]
pub fn adjust_p_values(
    #[wasm_bindgen(js_name = "pValues", unchecked_param_type = "NumericArray")] p_values: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "'holm' | 'bonferroni' | 'benjamini_hochberg' | 'benjamini_yekutieli'"
    )]
    adjustment: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let adjustment =
        serde_json::from_value(js_string(&adjustment, "adjustment")?.into()).map_err(|error| {
            to_js_err(finstack_quant_core::Error::Validation(format!(
                "adjustment: {error}"
            )))
        })?;
    econ::adjust_p_values(&numbers(&p_values, "pValues")?, adjustment)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// Evaluate selection-adjusted Sharpe significance using skewness and kurtosis.
/// @param returns - At least four finite, nonconstant consecutive decimal excess returns, oldest first. Subtract cash period by period at the trial frequency.
/// @param spec - Set effective_trials to a positive integer count of independent trials. One trial sets the threshold to zero. Supply nonnegative trial_std_dev in per-period Sharpe units from all candidates, including unsuccessful strategies. Use trialStdDev to estimate dispersion.
/// @returns Deflated Sharpe probability, corresponding upper-tail p-value, selection threshold and sample moments.
/// @throws TypeError - Pass `returns` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for invalid settings, insufficient data, constant returns or an unresolved statistic.
/// @see Bailey and López de Prado (2014). The Deflated Sharpe Ratio: Correcting for Selection Bias, Backtest Overfitting and Non-Normality. https://doi.org/10.3905/jpm.2014.40.5.094
#[wasm_bindgen(js_name = deflatedSharpe, unchecked_return_type = "generated.econ.DeflatedSharpe")]
pub fn deflated_sharpe(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] returns: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DeflatedSharpeSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::deflated_sharpe(&numbers(&returns, "returns")?, &specification(&spec)?)
            .map_err(to_js_err)?,
    )
}

/// Measure the cross-trial dispersion of per-period Sharpe ratios for `deflatedSharpe`.
/// @param returns - Decimal excess returns as one row per period, oldest first, with one column per trial. Supply at least two trials of at least four finite observations at a common frequency, with nonzero volatility in every column. Include unsuccessful trials.
/// @returns Sample standard deviation of per-period Sharpe ratios across T trials, using divisor T − 1. Use it as `trial_std_dev` in `deflatedSharpe`.
/// @throws TypeError - Pass an array of numeric rows. A single flat buffer has no trial boundaries.
/// @throws Error - Throws for fewer than two trials or four periods, ragged rows, or nonfinite or constant returns.
/// @see Bailey and López de Prado (2014). The Deflated Sharpe Ratio: Correcting for Selection Bias, Backtest Overfitting and Non-Normality. https://doi.org/10.3905/jpm.2014.40.5.094
#[wasm_bindgen(js_name = trialStdDev)]
pub fn trial_std_dev(
    #[wasm_bindgen(unchecked_param_type = "NumericMatrix")] returns: JsValue,
) -> Result<f64, JsValue> {
    let rows = returns
        .dyn_ref::<Array>()
        .ok_or_else(|| invalid_type("returns", "expected a matrix of row arrays"))?;
    if rows.length() == 0 {
        return econ::trial_std_dev(&[], 0).map_err(to_js_err);
    }
    let first = rows.get(0);
    if !Array::is_array(&first) && !ArrayBuffer::is_view(&first) {
        return Err(invalid_type("returns", "expected a matrix of row arrays"));
    }
    let trials = numbers(&first, "returns[0]")?.len();
    econ::trial_std_dev(&matrix(&returns, "returns", trials, None)?, trials).map_err(to_js_err)
}

fn selection_inputs(
    benchmark: &JsValue,
    losses: &JsValue,
    spec: &JsValue,
) -> Result<(Vec<f64>, Vec<f64>, econ::SelectionSpec), JsValue> {
    let spec: econ::SelectionSpec = specification(spec)?;
    let benchmark = numbers(benchmark, "benchmark")?;
    let losses = matrix(losses, "losses", spec.names.len(), Some(benchmark.len()))?;
    Ok((benchmark, losses, spec))
}

/// Apply White's Reality Check to the null that no candidate beats the benchmark in expected loss.
/// @param benchmark - At least three consecutive benchmark losses in chronological order, lower is better.
/// @param losses - Candidate loss rows or a flat row-major buffer in benchmark dates and units, with one column per named strategy.
/// @param spec - Unique names in strategy column order, an unsigned 32-bit seed, mean stationary-bootstrap block_length from one to the row count in periods and at least two replications (default 999). All candidates share resampled dates.
/// @returns Global bootstrap p-value and mean benchmark-minus-candidate differences. Positive differences favour the candidate. All differences are recentered in the bootstrap and std_errors is null.
/// @throws TypeError - Supply numeric benchmark and loss arrays and a plain specification object.
/// @throws Error - Throws for incompatible data, invalid resampling settings, constant loss differences or numerical failure.
/// @see White (2000). A Reality Check for Data Snooping. https://doi.org/10.1111/1468-0262.00152
/// @see Politis and Romano (1994). The Stationary Bootstrap. https://doi.org/10.1080/01621459.1994.10476870
#[wasm_bindgen(js_name = realityCheck, unchecked_return_type = "generated.econ.SelectionTest")]
pub fn reality_check(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] benchmark: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] losses: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SelectionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let (benchmark, losses, spec) = selection_inputs(&benchmark, &losses, &spec)?;
    to_js_value(&econ::reality_check(&benchmark, &losses, &spec).map_err(to_js_err)?)
}

/// Test for superior predictive ability with Hansen's studentized comparison.
/// @param benchmark - At least three consecutive benchmark losses in chronological order, lower is better.
/// @param losses - Candidate loss rows or a flat row-major buffer in benchmark dates and units, with one column per named strategy.
/// @param spec - Unique names in strategy column order, an unsigned 32-bit seed, mean stationary-bootstrap block_length from one to the row count in periods and at least two replications (default 999). All candidates share resampled dates.
/// @returns Global SPA p-value plus mean benchmark-minus-candidate differences in loss units, standard errors and recentering flags in column order. Positive differences favour the candidate.
/// @throws TypeError - Supply numeric benchmark and loss arrays and a plain specification object.
/// @throws Error - Throws for incompatible data, invalid settings, constant loss differences, unresolved long-run variances or numerical failure.
/// @see Hansen (2005). A Test for Superior Predictive Ability. https://doi.org/10.1198/073500105000000063
#[wasm_bindgen(js_name = spaTest, unchecked_return_type = "generated.econ.SelectionTest")]
pub fn spa_test(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] benchmark: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] losses: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SelectionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let (benchmark, losses, spec) = selection_inputs(&benchmark, &losses, &spec)?;
    to_js_value(&econ::spa_test(&benchmark, &losses, &spec).map_err(to_js_err)?)
}

/// Align each point-in-time signal with compounded forward returns at specified execution delays.
/// @param spec - Supply at least one signal snapshot with values in name order. Use signed 32-bit periods and distinct release dates per entity and period. The latest visible snapshot at each decision fixes characteristics and membership (member defaults to true). Supply decimal simple returns of at least −1 published at or after period end. The last release by as_of wins, even when null. Choose a positive horizon and distinct nonnegative delays in periods. Delay d uses returns ending from decision + d + 1 through decision + d + horizon.
/// @returns Frozen characteristics with compounded decimal returns for each delay and exclusions for unavailable signals. An immature or incomplete window yields null with a reason. A total loss in a matured window fixes the outcome at −1 despite subsequent gaps.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid labels, inconsistent dates, duplicate observations, malformed rows, invalid horizons or numerical failure.
/// @see Fama and French (1992). The Cross-Section of Expected Stock Returns. https://doi.org/10.1111/j.1540-6261.1992.tb04398.x
#[wasm_bindgen(js_name = forwardReturns, unchecked_return_type = "generated.econ.ForwardReturns")]
pub fn forward_returns(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForwardSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::forward_returns(&specification(&spec)?).map_err(to_js_err)?)
}

/// Evaluate signal strength, decay and quantile returns at each execution delay.
/// @param panel - Result of forwardReturns or an equivalent panel with one row per entity, period and delay, decimal forward returns of at least −1 and a positive holding horizon. Missing returns preserve the ranking universe.
/// @param spec - Exact signal label, at least two equal-weight portfolios, Bartlett bandwidth in periods of at least horizon minus one and level in (0, 1) (default 0.95). Higher scores enter higher portfolios. Ties stay together.
/// @returns Cross-sectional Pearson and rank information coefficients, quantile returns, high-minus-low spreads and date-level inference by delay. Normal inference needs 16 disjoint holding windows and more usable dates than the bandwidth. Correlations use matched pairs. Empty portfolios and those with missing outcomes have null returns.
/// @throws TypeError - Both `panel` and `spec` must be plain objects.
/// @throws Error - Throws for invalid panels, unknown signals, unsupported quantile counts or bandwidths and numerical failure.
/// @see Spearman (1904). The Proof and Measurement of Association Between Two Things. https://doi.org/10.2307/1412159
/// @see Newey and West (1987). A Simple, Positive Semi-Definite, Heteroskedasticity and Autocorrelation Consistent Covariance Matrix. https://doi.org/10.2307/1913610
#[wasm_bindgen(js_name = signalStudy, unchecked_return_type = "generated.econ.SignalStudy")]
pub fn signal_study(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForwardReturns")] panel: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SignalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::signal_study(&object(&panel, "panel")?, &specification(&spec)?)
            .map_err(to_js_err)?,
    )
}

/// Estimate Fama–MacBeth risk premia from dated cross-sectional regressions.
/// @param panel - Result of forwardReturns or an equivalent panel with one row per entity, period and delay. Each regression uses complete characteristics in name order and observed decimal returns of at least −1.
/// @param spec - Bartlett bandwidth in decision periods of at least horizon minus one and level in (0, 1) (default 0.95). Gaps preserve calendar lag distances.
/// @returns Dated regressions and equally date-weighted means by delay with the intercept first on both HAC covariance axes. Unsupported regressions keep a reason with null coefficients. Normal inference needs 16 disjoint holding windows and more usable dates than the bandwidth.
/// @throws TypeError - Both `panel` and `spec` must be plain objects.
/// @throws Error - Throws for malformed observations, invalid horizons, confidence or bandwidth, or numerical failure.
/// @see Fama and MacBeth (1973). Risk, Return, and Equilibrium: Empirical Tests. https://doi.org/10.1086/260061
/// @see Newey and West (1987). A Simple, Positive Semi-Definite, Heteroskedasticity and Autocorrelation Consistent Covariance Matrix. https://doi.org/10.2307/1913610
#[wasm_bindgen(js_name = famaMacbeth, unchecked_return_type = "generated.econ.FamaMacBethFit")]
pub fn fama_macbeth(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForwardReturns")] panel: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FamaMacBethSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::fama_macbeth(&object(&panel, "panel")?, &specification(&spec)?)
            .map_err(to_js_err)?,
    )
}

/// Tabulate a signal decay profile: one row per entry delay.
///
/// Free-function twin of Python `SignalStudy.to_arrow` (Rust `SignalStudy::to_table`).
/// @param study - Complete signalStudy result with date averages for each entry delay in periods.
/// @returns `TableEnvelope` with columns `delay`, `dates`, `ic`, `rank_ic`, `bottom`, `top`, `spread` (decimal returns per holding period) and `spread_p_value`. The dates column counts decisions with a spread. Absent estimates are `null`.
/// @throws TypeError - Pass `study` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `study` does not match the `SignalStudy` schema.
#[wasm_bindgen(js_name = signalStudyTable, unchecked_return_type = "TableEnvelope")]
pub fn signal_study_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SignalStudy")] study: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&study, "study", econ::SignalStudy::to_table)
}

/// Tabulate Fama-MacBeth mean coefficients: one row per entry delay and coefficient.
///
/// Free-function twin of Python `econ.fama_macbeth_table` (Rust `FamaMacBethFit::to_table`).
/// @param fit - Complete famaMacbeth result with intercept and slope names aligned to each delay’s coefficient summaries.
/// @returns `TableEnvelope` with columns `delay`, `name` (intercept first), `mean` (premium in decimal return per predictor unit), `std_error`, `statistic`, `p_value`, `lower`, `upper` and `dates`; absent estimates are `null`.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `FamaMacBethFit` schema.
#[wasm_bindgen(js_name = famaMacbethTable, unchecked_return_type = "TableEnvelope")]
pub fn fama_macbeth_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FamaMacBethFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::FamaMacBethFit::to_table)
}

/// Tabulate a joint metric test: one row per metric.
///
/// Free-function twin of Python `econ.joint_metric_table` (Rust `JointMetricTest::to_table`).
/// @param fit - Complete jointMetricTest result with one summary per callback label and bounds in each metric’s original units.
/// @returns `TableEnvelope` with `name`, `estimate`, `null_value`, `std_error`, `statistic`, `p_value`, `adjusted_p_value`, `lower`, `upper`, `simultaneous_lower` and `simultaneous_upper` (null when unbounded).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `JointMetricTest` schema.
#[wasm_bindgen(js_name = jointMetricTable, unchecked_return_type = "TableEnvelope")]
pub fn joint_metric_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.JointMetricTest")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::JointMetricTest::to_table)
}
