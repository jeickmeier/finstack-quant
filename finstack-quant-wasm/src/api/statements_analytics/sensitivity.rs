//! Sensitivity, variance, scenario-set, backtest, and tornado WASM entry points.

use crate::api::core::market_context::load_optional_market;
use crate::utils::input::{js_f64_seq, js_string, js_string_seq, json_text};
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Run a sensitivity analysis on a financial model with optional market context.
///
/// Supports single-cell perturbations, forecast-path shocks
/// (`parameterSpecForecastPath`), and parallel interest-rate curve shifts
/// (`parameterSpecCurveParallelBp`). Supply `market`, `asOf`, and
/// `observationCutoff` together whenever capital-structure instruments or
/// rate-curve shocks require market data.
///
/// # Errors
///
/// Rejects malformed model or configuration JSON, partially supplied context
/// arguments, missing `market` for curve shocks, duplicate parameters,
/// non-finite values, missing model nodes or periods, model-evaluation failures,
/// or failure to serialize the sensitivity result to JavaScript.
/// @param modelJson - Financial-model specification object or JSON text. A forecast seed is a decimal string.
/// @param configJson - `SensitivityConfig` object or JSON text (`mode`, `parameters`, `target_metrics`). Supply exactly one of `perturbations` and `pct_range` per parameter. A range requires a single cell and a nonzero `base_value` matching its evaluated level.
/// @param market - Optional market context object or JSON text with curves, fixings, and FX shared across scenarios.
/// @param asOf - Optional ISO YYYY-MM-DD capital-structure pricing date.
/// @param observationCutoff - Optional ISO YYYY-MM-DD publication cutoff date or `"full_snapshot"`.
/// @returns Sensitivity results for each perturbation scenario.
#[wasm_bindgen(js_name = runSensitivity, unchecked_return_type = "SensitivityResult")]
pub fn run_sensitivity(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "configJson", unchecked_param_type = "JsonInput")]
    config_json: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
    #[wasm_bindgen(js_name = "asOf", unchecked_optional_param_type = "string | null")]
    as_of: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "observationCutoff",
        unchecked_optional_param_type = "string | null"
    )]
    observation_cutoff: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model_json: &str = &json_text(&model_json, "modelJson")?;
    let config_json: &str = &json_text(&config_json, "configJson")?;
    let model = crate::api::statements::load_model_text(model_json)?;

    let config: finstack_quant_statements_analytics::analysis::SensitivityConfig =
        serde_json::from_str(config_json).map_err(to_js_err)?;
    let market = load_optional_market(market.as_ref(), "market")?;
    let as_of = as_of
        .as_ref()
        .map(|date| crate::utils::wire::js_date(date, "asOf"))
        .transpose()?;
    let cutoff = observation_cutoff
        .as_ref()
        .map(crate::api::statements::observation_cutoff)
        .transpose()?;

    let result = finstack_quant_statements_analytics::analysis::run_sensitivity(
        &model,
        &config,
        market.as_ref(),
        as_of,
        cutoff,
    )
    .map_err(to_js_err)?;

    to_js_value(&result)
}

/// Run a variance analysis comparing two evaluated statement results.
///
/// Returns the variance report as a structured JavaScript object.
///
/// # Errors
///
/// Rejects malformed result or configuration JSON, empty metric or period
/// selections, mismatched metric types or currencies, a requested value
/// missing from either result, or failure to serialize the variance report
/// to JavaScript.
/// @param baseJson - Base statement-result JSON.
/// @param comparisonJson - Comparison statement-result JSON.
/// @param configJson - Configuration JSON for this call.
/// @returns Variance report comparing the two evaluated statement results.
#[wasm_bindgen(js_name = runVariance, unchecked_return_type = "VarianceReport")]
pub fn run_variance(
    #[wasm_bindgen(js_name = "baseJson", unchecked_param_type = "JsonInput")] base_json: JsValue,
    #[wasm_bindgen(js_name = "comparisonJson", unchecked_param_type = "JsonInput")] comparison_json: JsValue,
    #[wasm_bindgen(js_name = "configJson", unchecked_param_type = "JsonInput")]
    config_json: JsValue,
) -> Result<JsValue, JsValue> {
    let base_json: &str = &json_text(&base_json, "baseJson")?;
    let comparison_json: &str = &json_text(&comparison_json, "comparisonJson")?;
    let config_json: &str = &json_text(&config_json, "configJson")?;
    let base: finstack_quant_statements::evaluator::StatementResult =
        serde_json::from_str(base_json).map_err(to_js_err)?;

    let comparison: finstack_quant_statements::evaluator::StatementResult =
        serde_json::from_str(comparison_json).map_err(to_js_err)?;

    let config: finstack_quant_statements_analytics::analysis::VarianceConfig =
        serde_json::from_str(config_json).map_err(to_js_err)?;

    let report =
        finstack_quant_statements_analytics::analysis::run_variance(&base, &comparison, &config)
            .map_err(to_js_err)?;

    to_js_value(&report)
}

/// Evaluate each statement scenario against the same model and observation context.
///
/// Parent overrides apply first. The optional context requires all three
/// arguments together. With no context, the engine uses an empty market,
/// the first model period's start as the pricing date, and the full snapshot.
///
/// @param modelJson - Financial model specification object or JSON text.
/// @param scenarioSetJson - Scenario-set object or JSON text keyed by scenario name.
/// @param market - Optional market context object or JSON text with curves, fixings and FX shared by all scenarios.
/// @param asOf - Optional ISO YYYY-MM-DD capital-structure pricing date.
/// @param observationCutoff - Optional ISO YYYY-MM-DD date for observations published through that date, inclusive. A dated cutoff requires source and availability metadata. Use `"full_snapshot"` to read all observations.
/// @returns Statement results keyed by scenario name.
/// @throws Error with kind `validation` for malformed input, partly supplied context, missing observation provenance or invalid scenario definitions. Missing nodes or market data produce `not_found`. Evaluation and serialization failures propagate as errors.
#[wasm_bindgen(js_name = evaluateScenarioSet, unchecked_return_type = "ScenarioResults")]
pub fn evaluate_scenario_set(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "scenarioSetJson", unchecked_param_type = "JsonInput")]
    scenario_set_json: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
    #[wasm_bindgen(js_name = "asOf", unchecked_optional_param_type = "string | null")]
    as_of: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "observationCutoff",
        unchecked_optional_param_type = "string | null"
    )]
    observation_cutoff: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model_json, "modelJson")?;
    let scenario_set: finstack_quant_statements_analytics::analysis::ScenarioSet =
        serde_json::from_str(&json_text(&scenario_set_json, "scenarioSetJson")?)
            .map_err(to_js_err)?;
    let market = load_optional_market(market.as_ref(), "market")?;
    let as_of = as_of
        .as_ref()
        .map(|date| crate::utils::wire::js_date(date, "asOf"))
        .transpose()?;
    let cutoff = observation_cutoff
        .as_ref()
        .map(crate::api::statements::observation_cutoff)
        .transpose()?;
    let results = finstack_quant_statements_analytics::analysis::evaluate_scenario_set(
        &model,
        &scenario_set,
        market.as_ref(),
        as_of,
        cutoff,
    )
    .map_err(to_js_err)?;
    to_js_value(&results)
}

/// Scenario comparison table: one row per `(period, metric)` and one column
/// per scenario, plus a `<scenario>_vs_<baseline>_frac` change column for
/// every non-baseline scenario.
///
/// Python exposes the same table through `ScenarioResults.to_arrow`. Both
/// call Rust `ScenarioResults::to_comparison_table`. The baseline is the
/// scenario named `"base"` when present, or the first scenario otherwise.
/// The fractional change is `(scenario - baseline) / baseline` and is null if
/// either value is unavailable or the baseline is effectively zero.
/// @param scenarioResultsJson - The scenario map returned by `evaluateScenarioSet` (object or JSON).
/// @param metrics - Node identifiers to include, in row order within each period.
/// @returns `TableEnvelope` with `period` and `metric` columns, one value column per scenario and the `_frac` change columns.
///
/// # Errors
///
/// Throws with kind `validation` if the results input is malformed, the
/// result set or metric list is empty, or table construction fails. Throws
/// with kind `not_found` if a requested metric is absent from the baseline.
#[wasm_bindgen(js_name = scenarioComparisonTable, unchecked_return_type = "TableEnvelope")]
pub fn scenario_comparison_table(
    #[wasm_bindgen(
        js_name = "scenarioResultsJson",
        unchecked_param_type = "ScenarioResults | string"
    )]
    scenario_results_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] metrics: JsValue,
) -> Result<JsValue, JsValue> {
    let results: finstack_quant_statements_analytics::analysis::ScenarioResults =
        serde_json::from_str(&json_text(&scenario_results_json, "scenarioResultsJson")?)
            .map_err(to_js_err)?;
    let metrics = js_string_seq(&metrics, "metrics")?;
    let metrics: Vec<&str> = metrics.iter().map(String::as_str).collect();
    crate::utils::to_js_table_numeric(&results.to_comparison_table(&metrics).map_err(to_js_err)?)
}

/// Compute forecast accuracy metrics (MAE, MAPE, sMAPE, RMSE).
///
/// Takes two float arrays (actual, forecast) and returns the serde form of
/// the Rust `ForecastMetrics` (`mae`, `mape`, `mape_effective_n`, `smape`,
/// `rmse`, `n`). MAPE and sMAPE use percent (`5` means 5%).
/// Unavailable MAPE/sMAPE values are `null`, including both
/// percentage metrics for a perfect forecast of an all-zero series.
///
/// # Errors
///
/// Rejects inputs that cannot be decoded as numeric JavaScript arrays, arrays
/// with unequal lengths, empty arrays, non-finite observations, arithmetic
/// overflow, or metrics that cannot be serialized to JavaScript.
/// @param actual - Finite actual realized values in consistent units aligned one-for-one with the forecast series; negative values are accepted.
/// @param forecast - Finite forecast values in the same units aligned one-for-one with the actual realized series.
/// @returns Backtest forecast accuracy metrics for the selected series.
#[wasm_bindgen(js_name = backtestForecast, unchecked_return_type = "ForecastMetrics")]
pub fn backtest_forecast(
    #[wasm_bindgen(unchecked_param_type = "number[]")] actual: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number[]")] forecast: JsValue,
) -> Result<JsValue, JsValue> {
    let actual_vec = js_f64_seq(&actual, "actual")?;
    let forecast_vec = js_f64_seq(&forecast, "forecast")?;

    let metrics = finstack_quant_statements_analytics::analysis::backtest_forecast(
        &actual_vec,
        &forecast_vec,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value_numeric(&metrics)
}

/// Generate tornado chart entries for a sensitivity result.
///
/// # Errors
///
/// Rejects malformed `result_json`, an invalid `period` identifier, or a
/// one-at-a-time run whose scenario does not identify exactly one perturbed
/// parameter, an absent unperturbed baseline, a missing target metric or period,
/// non-finite metric values or impacts, or failure to convert the entries to
/// JavaScript.
/// @returns Structured tornado entries sorted by descending absolute swing, with parameter IDs preserving the perturbed `node@period` key; `null` for a full-grid run, whose scenarios combine parameters and cannot be ranked.
/// @param resultJson - Result JSON produced by a prior call.
/// @param metricNode - Statement metric node identifier selected for the requested analysis.
/// @param period - Required model period, such as `"2025Q4"`, at which the metric is read in the baseline and every scenario; a shock replaces one forecast cell, so the metric moves only in the shocked period and in later periods whose formulas read it.
#[wasm_bindgen(js_name = generateTornadoEntries, unchecked_return_type = "TornadoEntry[] | null")]
pub fn generate_tornado_entries(
    #[wasm_bindgen(js_name = "resultJson", unchecked_param_type = "JsonInput")]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "metricNode", unchecked_param_type = "string")] metric_node: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<JsValue, JsValue> {
    let result_json: &str = &json_text(&result_json, "resultJson")?;
    let metric_node: &str = &js_string(&metric_node, "metricNode")?;
    let period: finstack_quant_core::dates::PeriodId =
        js_string(&period, "period")?.parse().map_err(to_js_err)?;
    let result: finstack_quant_statements_analytics::analysis::SensitivityResult =
        serde_json::from_str(result_json).map_err(to_js_err)?;
    let entries = finstack_quant_statements_analytics::analysis::generate_tornado_entries(
        &result,
        metric_node,
        period,
    )
    .map_err(to_js_err)?;
    to_js_value(&entries)
}
