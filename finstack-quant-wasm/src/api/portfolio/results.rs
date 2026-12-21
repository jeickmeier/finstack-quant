//! Free-function twins of the Rust methods on portfolio result types.
//!
//! WASM results are plain objects, so a Rust method on a result type is a
//! function that takes the object (or its JSON) as the first argument. The
//! validating `Constraint` exposure shorthands return the constraint's wire
//! object.

use crate::api::core::config::js_opt_finstack_config;
use crate::utils::input::{from_js_json, js_f64, js_json_value, js_opt_string, js_string};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_portfolio::attribution::PortfolioAttribution;
use finstack_quant_portfolio::metrics::PortfolioMetrics;
use finstack_quant_portfolio::optimization::{
    Constraint, OptimizationStatus, PortfolioOptimizationResult,
};
use finstack_quant_portfolio::valuation::PortfolioValuation;
use wasm_bindgen::prelude::*;

/// Build a reporting envelope with totals derived from the valuation's own FX and risk bases.
///
/// # Arguments
///
/// * `valuation` - Portfolio valuation object or canonical JSON, including the conversion rates used for pricing.
/// * `config` - Optional configuration for the rounding metadata. Omit for the default configuration.
/// * `timestamp` - Optional RFC 3339 timestamp with an explicit offset. Omit for deterministic metadata.
///
/// @param valuation - Portfolio valuation returned by `valuePortfolio`, or its canonical JSON.
/// @param config - Optional `FinstackConfig` for the rounding stamp. Omit for default rounding.
/// @param timestamp - Optional RFC 3339 timestamp with a UTC offset, such as `2025-01-15T17:30:00Z`. Omit to leave the stamp undated.
/// @returns A portfolio result with the original valuation, derived metrics and calculation metadata.
/// @throws A `TypeError` for a mistyped argument or a `FinstackError` if the valuation, timestamp, theta horizon or amount is invalid, or required FX is unavailable.
#[wasm_bindgen(js_name = portfolioResultNew, unchecked_return_type = "PortfolioResult")]
pub fn portfolio_result_new(
    #[wasm_bindgen(unchecked_param_type = "PortfolioValuation | string")] valuation: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FinstackConfig")] config: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string")] timestamp: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let valuation = from_js_json(&valuation, "valuation")?;
    let config = js_opt_finstack_config(config.as_ref(), "config")?.unwrap_or_default();
    let timestamp = js_opt_string(timestamp.as_ref(), "timestamp")?
        .map(|value| {
            time::OffsetDateTime::parse(&value, &time::format_description::well_known::Rfc3339)
        })
        .transpose()
        .map_err(|err| {
            to_js_err(finstack_quant_core::Error::Validation(format!(
                "timestamp: {err}"
            )))
        })?;
    let result = finstack_quant_portfolio::PortfolioResult::new(valuation, &config, timestamp)
        .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Render a portfolio P&L attribution as an indented text tree.
///
/// Twin of Python `PortfolioAttribution.explain` (Rust
/// `PortfolioAttribution::explain`): the total followed by one line per factor
/// bucket with its share of the total.
/// @param attribution - `PortfolioAttribution` object or JSON from `attributePortfolioPnl`.
/// @returns The multi-line explanation.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `attribution` is not a JSON
/// string or plain object, and a `FinstackError` (kind `validation`) if it
/// does not match the `PortfolioAttribution` schema.
#[wasm_bindgen(js_name = portfolioAttributionExplainText)]
pub fn portfolio_attribution_explain_text(
    #[wasm_bindgen(unchecked_param_type = "PortfolioAttribution | string")] attribution: JsValue,
) -> Result<String, JsValue> {
    let attribution: PortfolioAttribution = from_js_json(&attribution, "attribution")?;
    Ok(attribution.explain())
}

/// Signed share of `total_pnl` represented by `amount`, in percentage points.
///
/// Free-function twin of Python `PortfolioAttribution.pct_of_total` (Rust
/// `PortfolioAttribution::pct_of_total`): `amount / total_pnl * 100`.
/// @param attribution - `PortfolioAttribution` object or JSON from `attributePortfolioPnl`.
/// @param amount - Signed P&L amount in the base currency of `total_pnl`.
/// @returns Signed percentage points, or `undefined` when `total_pnl` is effectively zero.
/// @throws `TypeError` (kind `invalid_type`) if `attribution` is not a JSON string or plain object or `amount` is not a number, and `FinstackError` (kind `validation`) if `attribution` does not match the `PortfolioAttribution` schema.
#[wasm_bindgen(js_name = portfolioAttributionPctOfTotal)]
pub fn portfolio_attribution_pct_of_total(
    #[wasm_bindgen(unchecked_param_type = "PortfolioAttribution | string")] attribution: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] amount: JsValue,
) -> Result<Option<f64>, JsValue> {
    let attribution: PortfolioAttribution = from_js_json(&attribution, "attribution")?;
    let amount = js_f64(&amount, "amount")?;
    Ok(attribution.pct_of_total(amount))
}

/// Share of `total_pnl` accounted for by the sum of all twelve buckets, in percentage points.
///
/// Free-function twin of Python `PortfolioAttribution.explained_pct_of_total`
/// (Rust `PortfolioAttribution::explained_pct_of_total`).
/// @param attribution - `PortfolioAttribution` object or JSON from `attributePortfolioPnl`.
/// @returns Signed percentage of `total_pnl` explained by the twelve buckets, or `undefined` when `result_invalid` is true, `total_pnl` is effectively zero, or any bucket is non-finite.
/// @throws `TypeError` (kind `invalid_type`) if `attribution` is not a JSON string or plain object, and `FinstackError` (kind `validation`) if `attribution` does not match the `PortfolioAttribution` schema.
#[wasm_bindgen(js_name = portfolioAttributionExplainedPctOfTotal)]
pub fn portfolio_attribution_explained_pct_of_total(
    #[wasm_bindgen(unchecked_param_type = "PortfolioAttribution | string")] attribution: JsValue,
) -> Result<Option<f64>, JsValue> {
    let attribution: PortfolioAttribution = from_js_json(&attribution, "attribution")?;
    Ok(attribution.explained_pct_of_total())
}

/// Every base-currency money bucket of a portfolio attribution with its share of total P&L.
///
/// Free-function twin of Python `PortfolioAttribution.pct_of_total_by_bucket`
/// (Rust `PortfolioAttribution::pct_of_total_by_bucket`). Lists the eleven
/// factor buckets (`fx_translation_pnl` included) and `residual` in the struct's
/// field order, the amounts `portfolioAttributionReconciliationCheck` adds up, so
/// a report reads the buckets from Rust instead of naming them.
/// @param attribution - `PortfolioAttribution` object or JSON from `attributePortfolioPnl`.
/// @returns One `PnlBucketShare` per bucket: the attribute's wire `field`, its `amount` in the base currency and `pct_of_total` in signed percentage points, `null` when `total_pnl` is effectively zero.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `attribution` is not a JSON
/// string or plain object, and a `FinstackError` (kind `validation`) if it
/// does not match the `PortfolioAttribution` schema.
#[wasm_bindgen(js_name = portfolioAttributionPctOfTotalByBucket, unchecked_return_type = "PnlBucketShare[]")]
pub fn portfolio_attribution_pct_of_total_by_bucket(
    #[wasm_bindgen(unchecked_param_type = "PortfolioAttribution | string")] attribution: JsValue,
) -> Result<JsValue, JsValue> {
    let attribution: PortfolioAttribution = from_js_json(&attribution, "attribution")?;
    to_js_value(&attribution.pct_of_total_by_bucket())
}

/// Check that a portfolio attribution's factor buckets sum to its total P&L.
///
/// Twin of Python `PortfolioAttribution.reconciliation_check` (Rust
/// `PortfolioAttribution::reconciliation_check`).
/// @param attribution - `PortfolioAttribution` object or JSON from `attributePortfolioPnl`.
/// @param tolerance - Largest absolute closure error (total P&L minus every bucket, the `residual` bucket included), in base-currency units, still reported as reconciled.
/// @returns The `ReconciliationReport`: `closure_error`, `is_reconciled` and the `tolerance` applied.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `attribution` is not a JSON
/// string or plain object or `tolerance` is not a number, and a
/// `FinstackError` (kind `validation`) if `attribution` does not match the
/// `PortfolioAttribution` schema.
#[wasm_bindgen(js_name = portfolioAttributionReconciliationCheck, unchecked_return_type = "ReconciliationReport")]
pub fn portfolio_attribution_reconciliation_check(
    #[wasm_bindgen(unchecked_param_type = "PortfolioAttribution | string")] attribution: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] tolerance: JsValue,
) -> Result<JsValue, JsValue> {
    let attribution: PortfolioAttribution = from_js_json(&attribution, "attribution")?;
    let tolerance = js_f64(&tolerance, "tolerance")?;
    crate::utils::to_js_value_numeric(&attribution.reconciliation_check(tolerance))
}

/// Look up one position's value in a portfolio valuation.
///
/// Twin of Python `PortfolioValuation.get_position_value` (Rust
/// `PortfolioValuation::get_position_value`).
/// @param valuation - `PortfolioValuation` object or JSON from `valuePortfolio`.
/// @param positionId - Position identifier to look up.
/// @returns The `PositionValue`, or `undefined` when the valuation has no such position.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `valuation` is not a JSON
/// string or plain object or `positionId` is not a string, and a
/// `FinstackError` (kind `validation`) if `valuation` does not match the
/// `PortfolioValuation` schema.
#[wasm_bindgen(js_name = portfolioValuationGetPositionValue, unchecked_return_type = "PositionValue | undefined")]
pub fn portfolio_valuation_get_position_value(
    #[wasm_bindgen(unchecked_param_type = "PortfolioValuation | string")] valuation: JsValue,
    #[wasm_bindgen(js_name = "positionId", unchecked_param_type = "string")] position_id: JsValue,
) -> Result<JsValue, JsValue> {
    let valuation: PortfolioValuation = from_js_json(&valuation, "valuation")?;
    let position_id = js_string(&position_id, "positionId")?;
    match valuation.get_position_value(&position_id) {
        Some(value) => to_js_value(value),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Look up one entity's aggregated base-currency value in a portfolio valuation.
///
/// Twin of Python `PortfolioValuation.get_entity_value` (Rust
/// `PortfolioValuation::get_entity_value`).
/// @param valuation - `PortfolioValuation` object or JSON from `valuePortfolio`.
/// @param entityId - Entity identifier to look up.
/// @returns The entity total as `Money`, or `undefined` when the valuation has no such entity.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `valuation` is not a JSON
/// string or plain object or `entityId` is not a string, and a
/// `FinstackError` (kind `validation`) if `valuation` does not match the
/// `PortfolioValuation` schema.
#[wasm_bindgen(js_name = portfolioValuationGetEntityValue, unchecked_return_type = "MoneyValue | undefined")]
pub fn portfolio_valuation_get_entity_value(
    #[wasm_bindgen(unchecked_param_type = "PortfolioValuation | string")] valuation: JsValue,
    #[wasm_bindgen(js_name = "entityId", unchecked_param_type = "string")] entity_id: JsValue,
) -> Result<JsValue, JsValue> {
    let valuation: PortfolioValuation = from_js_json(&valuation, "valuation")?;
    let entity_id = js_string(&entity_id, "entityId")?;
    match valuation.get_entity_value(&entity_id) {
        Some(value) => to_js_value(value),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Look up one aggregated metric in portfolio metrics.
///
/// Twin of Python `PortfolioMetrics.get_metric` (Rust
/// `PortfolioMetrics::get_metric`).
/// @param metrics - `PortfolioMetrics` object or JSON from `aggregateMetrics`.
/// @param metricId - Fully qualified metric key.
/// @returns The complete aggregate with basis and entity amounts, or `undefined` for absent, ambiguous or incomplete keys.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `metrics` is not a JSON
/// string or plain object or `metricId` is not a string, and a
/// `FinstackError` (kind `validation`) if `metrics` does not match the
/// `PortfolioMetrics` schema.
#[wasm_bindgen(js_name = portfolioMetricsGetMetric, unchecked_return_type = "AggregatedMetric | undefined")]
pub fn portfolio_metrics_get_metric(
    #[wasm_bindgen(unchecked_param_type = "PortfolioMetrics | string")] metrics: JsValue,
    #[wasm_bindgen(js_name = "metricId", unchecked_param_type = "string")] metric_id: JsValue,
) -> Result<JsValue, JsValue> {
    let metrics: PortfolioMetrics = from_js_json(&metrics, "metrics")?;
    let metric_id = js_string(&metric_id, "metricId")?;
    match metrics.get_metric(&metric_id) {
        Some(metric) => to_js_value(metric),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Look up one position's signed sensitivities and per-unit levels.
///
/// Twin of Python `PortfolioMetrics.get_position_metrics` (Rust
/// `PortfolioMetrics::get_position_metrics`).
/// @param metrics - `PortfolioMetrics` object or JSON from `aggregateMetrics`.
/// @param positionId - Position identifier to look up.
/// @returns The position's signed measures, native currency and declared bases, or `undefined` when the position has no metrics.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `metrics` is not a JSON
/// string or plain object or `positionId` is not a string, and a
/// `FinstackError` (kind `validation`) if `metrics` does not match the
/// `PortfolioMetrics` schema.
#[wasm_bindgen(js_name = portfolioMetricsGetPositionMetrics, unchecked_return_type = "PositionMetrics | undefined")]
pub fn portfolio_metrics_get_position_metrics(
    #[wasm_bindgen(unchecked_param_type = "PortfolioMetrics | string")] metrics: JsValue,
    #[wasm_bindgen(js_name = "positionId", unchecked_param_type = "string")] position_id: JsValue,
) -> Result<JsValue, JsValue> {
    let metrics: PortfolioMetrics = from_js_json(&metrics, "metrics")?;
    let position_id = js_string(&position_id, "positionId")?;
    match metrics.get_position_metrics(&position_id) {
        Some(position) => to_js_value(position),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Look up one metric's portfolio-wide total in portfolio metrics.
///
/// Twin of Python `PortfolioMetrics.get_total` (Rust
/// `PortfolioMetrics::get_total`).
/// @param metrics - `PortfolioMetrics` object or JSON from `aggregateMetrics`.
/// @param metricId - Fully qualified metric key.
/// @returns The complete total, or `undefined` for absent, ambiguous or incomplete keys.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `metrics` is not a JSON
/// string or plain object or `metricId` is not a string, and a
/// `FinstackError` (kind `validation`) if `metrics` does not match the
/// `PortfolioMetrics` schema.
#[wasm_bindgen(js_name = portfolioMetricsGetTotal)]
pub fn portfolio_metrics_get_total(
    #[wasm_bindgen(unchecked_param_type = "PortfolioMetrics | string")] metrics: JsValue,
    #[wasm_bindgen(js_name = "metricId", unchecked_param_type = "string")] metric_id: JsValue,
) -> Result<Option<f64>, JsValue> {
    let metrics: PortfolioMetrics = from_js_json(&metrics, "metrics")?;
    let metric_id = js_string(&metric_id, "metricId")?;
    Ok(metrics.get_total(&metric_id))
}

/// Trades of an optimization result that open a new position.
///
/// Twin of Python `PortfolioOptimizationResult.new_position_trades` (Rust
/// `PortfolioOptimizationResult::new_position_trades`): the entries of
/// `trades` whose `trade_type` is `new_position`, in trade-list order.
/// @param result - `PortfolioOptimizationResult` object or JSON from `optimizePortfolio`.
/// @returns The matching `TradeSpec` rows; empty for an infeasible solve.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `result` is not a JSON string
/// or plain object, and a `FinstackError` (kind `validation`) if it does not
/// match the optimization-result schema.
#[wasm_bindgen(js_name = portfolioOptimizationResultNewPositionTrades, unchecked_return_type = "TradeSpec[]")]
pub fn portfolio_optimization_result_new_position_trades(
    #[wasm_bindgen(unchecked_param_type = "PortfolioOptimizationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: PortfolioOptimizationResult = from_js_json(&result, "result")?;
    to_js_value(&result.new_position_trades())
}

/// Approximately binding constraints of an optimization result.
///
/// Twin of Python `PortfolioOptimizationResult.binding_constraints` (Rust
/// `PortfolioOptimizationResult::binding_constraints`): the constraints
/// whose slack is zero within the solver tolerance, including a position held
/// at a declared weight bound, named `<label>[<positionId>].min` or `.max`
/// (for example `position_limits[BBB].max`).
/// @param result - `PortfolioOptimizationResult` object or JSON from `optimizePortfolio`.
/// @returns `[label, slack]` pairs in slack order; empty for an infeasible solve.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `result` is not a JSON string
/// or plain object, and a `FinstackError` (kind `validation`) if it does not
/// match the optimization-result schema.
#[wasm_bindgen(js_name = portfolioOptimizationResultBindingConstraints, unchecked_return_type = "[string, number][]")]
pub fn portfolio_optimization_result_binding_constraints(
    #[wasm_bindgen(unchecked_param_type = "PortfolioOptimizationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: PortfolioOptimizationResult = from_js_json(&result, "result")?;
    to_js_value(&result.binding_constraints())
}

/// Look up one metric's portfolio-wide total, failing when it was not aggregated.
///
/// Twin of Python `PortfolioMetrics.require_total` (Rust
/// `PortfolioMetrics::require_total`); WASM results are plain objects, so the
/// method is a free function taking the object.
/// @param metrics - `PortfolioMetrics` object or JSON from `aggregateMetrics`.
/// @param metricId - Fully qualified metric key (for example `dv01` or `bucketed_dv01::USD-OIS::10y`).
/// @returns The complete total in reporting currency for monetary measures or in original factor units.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `metrics` is not a JSON
/// string or plain object or `metricId` is not a string, a `FinstackError`
/// (kind `validation`) for a malformed result or an ambiguous, incomplete
/// or unavailable total, and a `FinstackError` (kind `not_found`) for an
/// unknown key.
#[wasm_bindgen(js_name = portfolioMetricsRequireTotal)]
pub fn portfolio_metrics_require_total(
    #[wasm_bindgen(unchecked_param_type = "PortfolioMetrics | string")] metrics: JsValue,
    #[wasm_bindgen(js_name = "metricId", unchecked_param_type = "string")] metric_id: JsValue,
) -> Result<f64, JsValue> {
    let metrics: PortfolioMetrics = from_js_json(&metrics, "metrics")?;
    let metric_id = js_string(&metric_id, "metricId")?;
    metrics.require_total(&metric_id).map_err(to_js_err)
}

/// Executable trade list of an optimization result.
///
/// Twin of Python `PortfolioOptimizationResult.to_trade_list` (Rust
/// `PortfolioOptimizationResult::to_trade_list`): the trades from current
/// to target quantities, largest absolute quantity change first.
/// @param result - `PortfolioOptimizationResult` object or JSON from `optimizePortfolio`.
/// @returns The `TradeSpec` rows; empty for an infeasible solve (check `portfolioOptimizationResultIsFeasible`).
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `result` is not a JSON string
/// or plain object, and a `FinstackError` (kind `validation`) if it does not
/// match the optimization-result schema.
#[wasm_bindgen(js_name = portfolioOptimizationResultToTradeList, unchecked_return_type = "TradeSpec[]")]
pub fn portfolio_optimization_result_to_trade_list(
    #[wasm_bindgen(unchecked_param_type = "PortfolioOptimizationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: PortfolioOptimizationResult = from_js_json(&result, "result")?;
    to_js_value(&result.to_trade_list())
}

/// Whether an optimization result carries a usable solution.
///
/// Twin of Python `PortfolioOptimizationResult.is_feasible` (Rust
/// `PortfolioOptimizationResult::is_feasible`): derived from `status`, which
/// is the only stored outcome; `true` only for `"optimal"`.
/// @param result - `PortfolioOptimizationResult` object or JSON from `optimizePortfolio`.
/// @returns `true` when the status is `"optimal"`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `result` is not a JSON string
/// or plain object, and a `FinstackError` (kind `validation`) if it does not
/// match the optimization-result schema.
#[wasm_bindgen(js_name = portfolioOptimizationResultIsFeasible)]
pub fn portfolio_optimization_result_is_feasible(
    #[wasm_bindgen(unchecked_param_type = "PortfolioOptimizationResult | string")] result: JsValue,
) -> Result<bool, JsValue> {
    let result: PortfolioOptimizationResult = from_js_json(&result, "result")?;
    Ok(result.is_feasible())
}

/// Whether an optimization status allows downstream use of the solution.
/// @param status - Canonical `OptimizationStatus` value, either a status label or a tagged solver error object.
/// @returns True only for the optimal status, which carries a usable solution.
/// @throws FinstackError for unrecognized status labels or malformed solver errors, or TypeError for non-JSON values.
#[wasm_bindgen(js_name = optimizationStatusIsFeasible)]
pub fn optimization_status_is_feasible(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.OptimizationStatus")]
    status: JsValue,
) -> Result<bool, JsValue> {
    let status: OptimizationStatus =
        serde_json::from_value(js_json_value(&status, "status")?).map_err(to_js_err)?;
    Ok(status.is_feasible())
}

/// Apply the optional label and convert a validated constraint to its wire object.
fn constraint_value(
    constraint: finstack_quant_portfolio::Result<Constraint>,
    label: Option<&JsValue>,
) -> Result<JsValue, JsValue> {
    let constraint = constraint.map_err(to_js_err)?;
    to_js_value(&match js_opt_string(label, "label")? {
        Some(label) => constraint.with_label(label),
        None => constraint,
    })
}

/// Resolve the label reported for an optimization constraint.
/// @param constraint - Canonical `Constraint` wire object or JSON describing a budget, bound, or turnover limit.
/// @returns The fixed `"budget"` label for budget constraints, the explicit label for another variant, or undefined when no label was provided.
/// @throws FinstackError for malformed constraints, or TypeError for a non-JSON argument.
#[wasm_bindgen(js_name = constraintLabel)]
pub fn constraint_label(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.Constraint | string")]
    constraint: JsValue,
) -> Result<Option<String>, JsValue> {
    let constraint: Constraint = from_js_json(&constraint, "constraint")?;
    Ok(constraint.label().map(str::to_owned))
}

/// Build an attribute exposure cap: `sum w_i * I[attr == value] <= maxShare`.
///
/// Twin of Python `Constraint.exposure_limit` (Rust `Constraint::exposure_limit`).
/// @param key - Position attribute key (for example `"rating"`).
/// @param value - Text value the attribute must equal to count toward the exposure.
/// @param maxShare - Largest allowed share of portfolio weight as a decimal in `[0, 1]`.
/// @param label - Optional label reported in constraint slacks.
/// @returns The `metric_bound` `Constraint` object with operator `le`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) for a wrong argument type, and a
/// `FinstackError` (kind `validation`) if `maxShare` is outside `[0, 1]`.
#[wasm_bindgen(js_name = constraintExposureLimit, unchecked_return_type = "generated.portfolio.Constraint")]
pub fn constraint_exposure_limit(
    #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] value: JsValue,
    #[wasm_bindgen(js_name = "maxShare", unchecked_param_type = "number")] max_share: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] label: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let key = js_string(&key, "key")?;
    let value = js_string(&value, "value")?;
    let max_share = js_f64(&max_share, "maxShare")?;
    constraint_value(
        Constraint::exposure_limit(key, value, max_share),
        label.as_ref(),
    )
}

/// Build an attribute exposure floor: `sum w_i * I[attr == value] >= minShare`.
///
/// Twin of Python `Constraint.exposure_minimum` (Rust `Constraint::exposure_minimum`).
/// @param key - Position attribute key (for example `"sector"`).
/// @param value - Text value the attribute must equal to count toward the exposure.
/// @param minShare - Smallest required share of portfolio weight as a decimal in `[0, 1]`.
/// @param label - Optional label reported in constraint slacks.
/// @returns The `metric_bound` `Constraint` object with operator `ge`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) for a wrong argument type, and a
/// `FinstackError` (kind `validation`) if `minShare` is outside `[0, 1]`.
#[wasm_bindgen(js_name = constraintExposureMinimum, unchecked_return_type = "generated.portfolio.Constraint")]
pub fn constraint_exposure_minimum(
    #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] value: JsValue,
    #[wasm_bindgen(js_name = "minShare", unchecked_param_type = "number")] min_share: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] label: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let key = js_string(&key, "key")?;
    let value = js_string(&value, "value")?;
    let min_share = js_f64(&min_share, "minShare")?;
    constraint_value(
        Constraint::exposure_minimum(key, value, min_share),
        label.as_ref(),
    )
}
