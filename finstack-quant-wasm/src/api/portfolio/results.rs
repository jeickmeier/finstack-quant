//! Free-function twins of the Rust methods on portfolio result types.
//!
//! WASM results are plain objects, so a Rust method on a result type is a
//! function that takes the object (or its JSON) as the first argument. The
//! validating `Constraint` exposure shorthands return the constraint's wire
//! object.

use crate::utils::input::{from_js_json, js_f64, js_json_value, js_opt_string, js_string, js_uint};
use crate::utils::{to_js_err, to_js_value, to_js_value_with_bigints};
use finstack_quant_factor::SensitivityMatrix;
use finstack_quant_portfolio::attribution::PortfolioAttribution;
use finstack_quant_portfolio::metrics::PortfolioMetrics;
use finstack_quant_portfolio::optimization::{
    Constraint, OptimizationStatus, PortfolioOptimizationResult,
};
use finstack_quant_portfolio::sensitivity::SensitivityMatrixJson;
use finstack_quant_portfolio::valuation::PortfolioValuation;
use wasm_bindgen::prelude::*;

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
/// @param tolerance - Largest absolute residual, in base-currency units, still reported as reconciled.
/// @returns The `ReconciliationReport`: `total_residual`, `is_reconciled` and the `tolerance` applied.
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
    to_js_value(&attribution.reconciliation_check(tolerance))
}

/// Look up one position's value in a portfolio valuation.
///
/// Twin of Python `PortfolioValuation.get_position_value` (Rust
/// `PortfolioValuation::get_position_value`). The returned
/// `valuation_result` keeps 64-bit fields as `BigInt`, as `valuePortfolio`
/// does.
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
        Some(value) => to_js_value_with_bigints(value),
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
/// @returns The `AggregatedMetric` (`total` plus `by_entity`), or `undefined` when the metric was not aggregated.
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

/// Look up one position's raw metric values in portfolio metrics.
///
/// Twin of Python `PortfolioMetrics.get_position_metrics` (Rust
/// `PortfolioMetrics::get_position_metrics`).
/// @param metrics - `PortfolioMetrics` object or JSON from `aggregateMetrics`.
/// @param positionId - Position identifier to look up.
/// @returns The position's `{ metricId: value }` map, or `undefined` when the position has no metrics.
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
/// @returns The total, or `undefined` when the metric was not aggregated.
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
/// whose slack is zero within the solver tolerance.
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
/// @returns The aggregated total in base-currency metric units.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `metrics` is not a JSON
/// string or plain object or `metricId` is not a string, a `FinstackError`
/// (kind `validation`) if `metrics` does not match the `PortfolioMetrics`
/// schema, and a `FinstackError` (kind `not_found`) naming the metric when it
/// was not aggregated.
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

/// Rebuild the dense matrix from its wire object, validating its dimensions.
fn sensitivity_matrix(matrix: &JsValue) -> Result<SensitivityMatrix, JsValue> {
    let wire: SensitivityMatrixJson = from_js_json(matrix, "matrix")?;
    SensitivityMatrix::try_from(wire).map_err(to_js_err)
}

/// Read one position-by-factor sensitivity.
///
/// Twin of Python `SensitivityMatrix.delta` (Rust `SensitivityMatrix::delta`).
/// @param matrix - Sensitivity-matrix object or JSON `{ base_currency, position_ids, factor_ids, data }` from `computeFactorSensitivities`.
/// @param positionIdx - Zero-based row index into `position_ids`.
/// @param factorIdx - Zero-based column index into `factor_ids`.
/// @returns The sensitivity in base-currency PV change per factor bump.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string
/// or plain object or an index is not a non-negative integer, and a
/// `FinstackError` (kind `validation`) if `matrix` does not match the schema,
/// its rows do not match its axes, or an index is out of bounds.
#[wasm_bindgen(js_name = sensitivityMatrixDelta)]
pub fn sensitivity_matrix_delta(
    #[wasm_bindgen(unchecked_param_type = "SensitivityMatrixJson | string")] matrix: JsValue,
    #[wasm_bindgen(js_name = "positionIdx", unchecked_param_type = "number")] position_idx: JsValue,
    #[wasm_bindgen(js_name = "factorIdx", unchecked_param_type = "number")] factor_idx: JsValue,
) -> Result<f64, JsValue> {
    let position_idx: usize = js_uint(&position_idx, "positionIdx")?;
    let factor_idx: usize = js_uint(&factor_idx, "factorIdx")?;
    sensitivity_matrix(&matrix)?
        .delta(position_idx, factor_idx)
        .map_err(to_js_err)
}

/// Sensitivities of one position to every factor.
///
/// Twin of Python `SensitivityMatrix.position_deltas` (Rust
/// `SensitivityMatrix::position_deltas`).
/// @param matrix - Sensitivity-matrix object or JSON from `computeFactorSensitivities`.
/// @param positionIdx - Zero-based row index into `position_ids`.
/// @returns One value per factor, in `factor_ids` order.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string
/// or plain object or `positionIdx` is not a non-negative integer, and a
/// `FinstackError` (kind `validation`) if `matrix` does not match the schema,
/// its rows do not match its axes, or `positionIdx` is out of bounds.
#[wasm_bindgen(js_name = sensitivityMatrixPositionDeltas)]
pub fn sensitivity_matrix_position_deltas(
    #[wasm_bindgen(unchecked_param_type = "SensitivityMatrixJson | string")] matrix: JsValue,
    #[wasm_bindgen(js_name = "positionIdx", unchecked_param_type = "number")] position_idx: JsValue,
) -> Result<Vec<f64>, JsValue> {
    let position_idx: usize = js_uint(&position_idx, "positionIdx")?;
    sensitivity_matrix(&matrix)?
        .position_deltas(position_idx)
        .map(<[f64]>::to_vec)
        .map_err(to_js_err)
}

/// Sensitivities of every position to one factor.
///
/// Twin of Python `SensitivityMatrix.factor_deltas` (Rust
/// `SensitivityMatrix::factor_deltas`).
/// @param matrix - Sensitivity-matrix object or JSON from `computeFactorSensitivities`.
/// @param factorIdx - Zero-based column index into `factor_ids`.
/// @returns One value per position, in `position_ids` order.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string
/// or plain object or `factorIdx` is not a non-negative integer, and a
/// `FinstackError` (kind `validation`) if `matrix` does not match the schema,
/// its rows do not match its axes, or `factorIdx` is out of bounds.
#[wasm_bindgen(js_name = sensitivityMatrixFactorDeltas)]
pub fn sensitivity_matrix_factor_deltas(
    #[wasm_bindgen(unchecked_param_type = "SensitivityMatrixJson | string")] matrix: JsValue,
    #[wasm_bindgen(js_name = "factorIdx", unchecked_param_type = "number")] factor_idx: JsValue,
) -> Result<Vec<f64>, JsValue> {
    let factor_idx: usize = js_uint(&factor_idx, "factorIdx")?;
    sensitivity_matrix(&matrix)?
        .factor_deltas(factor_idx)
        .map_err(to_js_err)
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
