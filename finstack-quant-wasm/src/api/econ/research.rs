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
/// @param metric - Synchronous function of fresh Float64Array rows. Return one finite number (key "value") or a nonempty object with the same names and finite values on every draw. Apply any annualization consistently.
/// @param spec - Ordered input names, unsigned 32-bit seed, block_length from 1 through half the row count, optional replications (999), level (0.95), null_values (zero for all by default), alternative ("two_sided", "greater", "less") and p-value adjustment (default "romano_wolf").
/// @returns Tests sorted by output label with estimates, pointwise and simultaneous bounds, raw and adjusted probabilities, and the covariance matrix in the same order. Unbounded endpoints are null.
/// @throws Error - Throws for invalid data, settings, changing callback shape, nonfinite outputs, unresolvable variation, excessive work or numerical failure. Async callbacks are rejected. Exceptions raised by the callback propagate unchanged.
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
/// @throws Error - Throws for unsupported adjustments, invalid probabilities, an empty family or excessive workspace.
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
/// @param returns - At least four finite nonconstant per-period decimal excess returns, with cash returns already subtracted.
/// @param spec - Effective number of independent trials (at least one) and nonnegative trial_std_dev of their Sharpe estimates on the same per-period scale.
/// @returns Deflated Sharpe probability, corresponding upper-tail p-value, selection threshold and sample moments.
/// @throws Error - Throws for invalid settings, insufficient data, constant returns or an unresolved statistic.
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
/// @param returns - Decimal excess returns as one row per period (oldest first) with one value per trial; at least two trials of four finite nonconstant returns.
/// @returns Sample standard deviation (divisor T - 1) of the trials' per-period Sharpe ratios, computed as `deflatedSharpe` reports each one; pass it as `trial_std_dev`.
/// @throws Error - Throws for fewer than two trials or four periods, ragged rows, or nonfinite or constant returns.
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
/// @param spec - Ordered strategy names, unsigned 32-bit seed, mean stationary-bootstrap block length in periods and optional replication count (default 999).
/// @returns Global bootstrap p-value and mean benchmark-minus-candidate differences. Positive differences favour the candidate.
/// @throws Error - Throws for incompatible data, invalid resampling settings, degenerate comparisons or numerical failure.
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
/// @param spec - Ordered strategy names, unsigned 32-bit seed, mean stationary-bootstrap block length in periods and optional replication count (default 999).
/// @returns Global SPA p-value and mean benchmark-minus-candidate differences in loss units, positive for better candidates.
/// @throws Error - Throws for incompatible data, invalid settings, unsupported long-run variances or numerical failure.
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
/// @param spec - Signal names, entity releases and decimal simple returns with signed period ordinals and availability, positive holding horizon, nonnegative delays and inclusive as_of period.
/// @returns Dated characteristics with forward outcomes for each delay. Missing periods stay missing and unavailable observations retain their exclusion information.
/// @throws Error - Throws for invalid labels, inconsistent dates, duplicate observations, malformed rows, invalid horizons or numerical failure.
#[wasm_bindgen(js_name = forwardReturns, unchecked_return_type = "generated.econ.ForwardReturns")]
pub fn forward_returns(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForwardSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::forward_returns(&specification(&spec)?).map_err(to_js_err)?)
}

/// Evaluate signal strength, decay and quantile returns at each execution delay.
/// @param panel - ForwardReturns from forwardReturns or a prepared panel of dated signals with aligned decimal forward returns and the holding horizon.
/// @param spec - Signal label, at least two quantile portfolios, Bartlett bandwidth in periods of at least horizon minus one and optional confidence level (default 0.95).
/// @returns Cross-sectional Pearson and rank information coefficients, quantile returns, high-minus-low spreads and date-level inference by delay. Normal inference needs 16 disjoint holding windows and more usable dates than the bandwidth. Unsupported observations carry reasons.
/// @throws Error - Throws for invalid panels, unknown signals, unsupported quantile counts or bandwidths and numerical failure.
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
/// @param panel - ForwardReturns or a prepared panel with named characteristics and aligned decimal forward outcomes per entity, period and delay.
/// @param spec - Bartlett bandwidth in periods of at least horizon minus one and optional confidence level (default 0.95).
/// @returns Per-date regressions, equally date-weighted mean coefficients, joint HAC covariance and supported inference for each execution delay. Normal inference needs 16 disjoint holding windows and more usable dates than the bandwidth.
/// @throws Error - Throws for malformed observations, invalid horizons, confidence or bandwidth, or numerical failure.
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
/// Free-function twin of Python `econ.signal_study_table` (Rust `SignalStudy::to_table`).
/// @param study - `SignalStudy` returned by `signalStudy`.
/// @returns `TableEnvelope` with columns `delay`, `dates`, `ic`, `rank_ic`, `bottom`, `top`, `spread` (decimal returns per holding period) and `spread_p_value`; absent estimates are `null`.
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
/// @param fit - `FamaMacBethFit` returned by `famaMacbeth`.
/// @returns `TableEnvelope` with columns `delay`, `name` (intercept first), `mean` (premium in decimal return per predictor unit), `std_error`, `statistic`, `p_value`, `lower`, `upper` and `dates`; absent estimates are `null`.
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
/// @param fit - `JointMetricTest` returned by `jointMetricTest`.
/// @returns `TableEnvelope` with `name`, `estimate`, `null_value`, `std_error`, `statistic`, `p_value`, `adjusted_p_value`, `lower`, `upper`, `simultaneous_lower` and `simultaneous_upper` (null when unbounded).
/// @throws Error - Throws if `fit` does not match the `JointMetricTest` schema.
#[wasm_bindgen(js_name = jointMetricTable, unchecked_return_type = "TableEnvelope")]
pub fn joint_metric_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.JointMetricTest")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::JointMetricTest::to_table)
}
