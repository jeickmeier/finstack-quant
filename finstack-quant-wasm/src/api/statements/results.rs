//! Free-function twins of the Python result-object accessors.
//!
//! WASM statement results are plain objects, so each Rust accessor on
//! `StatementResult`, `CapitalStructureCashflows`, `CheckReport` and
//! `FinancialModelSpec` is a function taking the object (or its JSON).

use crate::utils::input::{from_js_json, invalid_type, js_f64, js_string};
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::dates::{PeriodId, PeriodKind};
use finstack_quant_statements::capital_structure::CapitalStructureCashflows;
use finstack_quant_statements::checks::{CheckReport, Severity};
use finstack_quant_statements::evaluator::{RollupSpec, StatementResult};
use wasm_bindgen::prelude::*;

fn period_id(period: &JsValue) -> Result<PeriodId, JsValue> {
    js_string(period, "period")?.parse().map_err(to_js_err)
}

/// Value of one node in one period.
///
/// Free-function twin of Python `StatementResult.get` (Rust
/// `StatementResult::get`).
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param nodeId - Node identifier to read.
/// @param period - Period identifier, e.g. `"2025Q1"`.
/// @returns The node value in its own units, or `undefined` when the node or period is absent.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed or `period`
/// is not a valid period identifier.
#[wasm_bindgen(js_name = statementResultGet)]
pub fn statement_result_get(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<Option<f64>, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    Ok(result.get(&js_string(&node_id, "nodeId")?, &period_id(&period)?))
}

/// Roll a statement result up to a coarser frequency, such as quarterly to annual.
///
/// Free-function twin of Python `StatementResult.rollup` (Rust
/// `StatementResult::rollup`). Each target period combines its source
/// periods node by node by the node's method, from the request or else the
/// node's declaration: `sum` adds the source cells (money exactly, scalars
/// with a compensated sum; a source cell without a value leaves the target
/// unavailable), `period_end` copies the last source cell with its status
/// (balances, LTM metrics), and `formula` re-evaluates the node's mask and
/// formula on the rolled-up values at the target cadence (ratios). Nothing is
/// summed by default: a node with no method fails the rollup. Every target
/// period must be complete.
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param model - The `FinancialModelSpec` the result was evaluated from (object or JSON); it supplies the period dates and the formulas of `formula` nodes.
/// @param spec - `RollupSpec`: target `frequency` (`"quarterly"`, `"semi_annual"` or `"annual"`) and per-node `methods` (`"sum"`, `"period_end"` or `"formula"`), which override the methods the nodes declare (object or JSON).
/// @returns `StatementResult` plain object keyed by the target periods (`"2025"`, `"2025H1"`, `"2025Q1"`), with those periods in `periods` (each actual only when every source period is) and `rollup_provenance` (the source run, the method used for each node and the source periods of each target period), without run `provenance`, cell sources, capital-structure cashflows or a check report.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, the result is
/// not a verified run of the model (no provenance, or another model content,
/// source snapshot or period plan), the target frequency is not a whole
/// multiple of the model's, a target period is incomplete, a method names an
/// unknown node, a node has no method, a `formula` node has no formula or
/// reads `cs.*` values, a sum cannot be represented, or a re-evaluated
/// formula fails.
#[wasm_bindgen(js_name = statementResultRollup, unchecked_return_type = "StatementResult")]
pub fn statement_result_rollup(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.RollupSpec | string")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    let model = crate::api::statements::load_model(&model, "model")?;
    let spec: RollupSpec = from_js_json(&spec, "spec")?;
    to_js_value(&result.rollup(&model, &spec).map_err(to_js_err)?)
}

/// List the rollup methods a model's lines declare.
///
/// Free-function twin of Python `RollupSpec.declared_methods` (Rust
/// `RollupSpec::declared_methods`). Only each node's `rollup` field is read: a line
/// that declares nothing is not listed, whatever its tags say, and needs a
/// method before the model can be rolled up.
/// @param model - The `FinancialModelSpec` whose node declarations are listed (object or JSON); nothing is evaluated.
/// @param frequency - Target frequency stored on the spec: `"quarterly"`, `"semi_annual"` or `"annual"`. `statementResultRollup` checks it against the model's periods.
/// @returns `RollupSpec` plain object with the `frequency` and every declared node with its method in model order; `methods` is omitted when no node declares one.
///
/// # Errors
///
/// Throws with kind `validation` if the model is malformed or `frequency` is
/// not a recognized label.
#[wasm_bindgen(js_name = rollupSpecDeclaredMethods, unchecked_return_type = "generated.statements.RollupSpec")]
pub fn rollup_spec_declared_methods(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "'quarterly' | 'semi_annual' | 'annual'")]
    frequency: JsValue,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let frequency: PeriodKind = js_wire(&frequency, "frequency")?;
    to_js_value(&RollupSpec::declared_methods(&model, frequency))
}

/// Monetary value of one node in one period.
///
/// Free-function twin of Python `StatementResult.get_money` (Rust
/// `StatementResult::get_money`).
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param nodeId - Node identifier to read.
/// @param period - Period identifier, e.g. `"2025Q1"`.
/// @returns `Money` wire object (`{amount, currency}`), or `undefined` when the node is not monetary or has no value in the period.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed or `period`
/// is not a valid period identifier.
#[wasm_bindgen(js_name = statementResultGetMoney, unchecked_return_type = "generated.statements.Money | undefined")]
pub fn statement_result_get_money(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<JsValue, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    match result.get_money(&js_string(&node_id, "nodeId")?, &period_id(&period)?) {
        Some(money) => to_js_value(&money),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Typed cell of one node in one period: its status, value, reason and source.
///
/// Free-function twin of Python `StatementResult.get_cell` (Rust
/// `StatementResult::get_cell`).
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param nodeId - Node identifier to read.
/// @param period - Period identifier, e.g. `"2025Q1"`.
/// @returns The cell (`status` is `value`, `missing`, `masked` or `unavailable`), or `undefined` when the result has no such node or period.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed or `period`
/// is not a valid period identifier.
#[wasm_bindgen(
    js_name = statementResultGetCell,
    unchecked_return_type = "generated.statements.ResultCell | undefined"
)]
pub fn statement_result_get_cell(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<JsValue, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    match result.get_cell(&js_string(&node_id, "nodeId")?, &period_id(&period)?) {
        Some(cell) => to_js_value(cell),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Scalar (non-monetary) value of one node in one period.
///
/// Free-function twin of Python `StatementResult.get_scalar` (Rust
/// `StatementResult::get_scalar`).
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param nodeId - Node identifier to read.
/// @param period - Period identifier, e.g. `"2025Q1"`.
/// @returns The scalar value, or `undefined` when the node is monetary or has no value in the period.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed or `period`
/// is not a valid period identifier.
#[wasm_bindgen(js_name = statementResultGetScalar)]
pub fn statement_result_get_scalar(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<Option<f64>, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    Ok(result.get_scalar(&js_string(&node_id, "nodeId")?, &period_id(&period)?))
}

/// Value of one node in one period, or a fallback for a missing observation.
///
/// Free-function twin of Python `StatementResult.get_or` (Rust
/// `StatementResult::get_or`). The fallback applies only to a `missing` cell
/// at a node and period the result holds.
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param nodeId - Node identifier to read.
/// @param period - Period identifier, e.g. `"2025Q1"`.
/// @param defaultValue - Value returned for a missing observation, in the node's own units.
/// @returns The node value, or `defaultValue` when the cell is missing.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed, `period`
/// is not a valid period identifier or the cell is masked or unavailable,
/// kind `not_found` if the result has no cell for the node and period, and
/// kind `invalid_type` if `defaultValue` is not a number.
#[wasm_bindgen(js_name = statementResultGetOr)]
pub fn statement_result_get_or(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
    #[wasm_bindgen(js_name = "defaultValue", unchecked_param_type = "number")]
    default_value: JsValue,
) -> Result<f64, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    result
        .get_or(
            &js_string(&node_id, "nodeId")?,
            &period_id(&period)?,
            js_f64(&default_value, "defaultValue")?,
        )
        .map_err(to_js_err)
}

/// Every `(period, value)` pair of one node.
///
/// Free-function twin of Python `StatementResult.all_periods` (Rust
/// `StatementResult::all_periods`).
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param nodeId - Node identifier to read.
/// @returns `[periodId, value]` pairs in the result's period order; empty when the node is absent.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed.
#[wasm_bindgen(js_name = statementResultAllPeriods, unchecked_return_type = "[string, number][]")]
pub fn statement_result_all_periods(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
) -> Result<JsValue, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    let rows: Vec<(String, f64)> = result
        .all_periods(&js_string(&node_id, "nodeId")?)
        .map(|(period, value)| (period.to_string(), value))
        .collect();
    to_js_value(&rows)
}

/// Period-to-value map of one node: the float view of its value cells.
///
/// Free-function twin of Python `StatementResult.numeric_series` (Rust
/// `StatementResult::numeric_series`). Cells without a value are omitted;
/// read `cells` or `statementResultGetCell` for their status.
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @param nodeId - Node identifier to read.
/// @returns Object mapping period id to value in the node's own units, or `undefined` when the node is absent.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed.
#[wasm_bindgen(js_name = statementResultNumericSeries, unchecked_return_type = "Record<string, number> | undefined")]
pub fn statement_result_numeric_series(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
) -> Result<JsValue, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    match result.numeric_series(&js_string(&node_id, "nodeId")?) {
        Some(values) => to_js_value(&values),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Node identifiers held by a statement result.
///
/// Free-function twin of Python `StatementResult.node_ids`.
/// @param resultJson - The `StatementResult` returned by `Evaluator.evaluate` / `evaluateWithMarket` (object or JSON).
/// @returns Node identifiers in evaluation (declaration) order.
///
/// # Errors
///
/// Throws with kind `validation` if the result input is malformed.
#[wasm_bindgen(js_name = statementResultNodeIds, unchecked_return_type = "string[]")]
pub fn statement_result_node_ids(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
) -> Result<JsValue, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    let ids: Vec<&str> = result.node_ids().collect();
    to_js_value(&ids)
}

/// Count the nodes present in evaluated statement cells.
/// @param resultJson - Statement result object or its JSON text.
/// @returns Number of node identifiers in `cells`.
/// @throws `TypeError` when `resultJson` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = statementResultNodeCount)]
pub fn statement_result_node_count(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
) -> Result<usize, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    Ok(result.node_count())
}

/// Count the warnings recorded during statement evaluation.
/// @param resultJson - Statement result object or its JSON text.
/// @returns Number of recorded warnings, or zero when the list is omitted.
/// @throws `TypeError` when `resultJson` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = statementResultWarningCount)]
pub fn statement_result_warning_count(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "StatementResult | string"
    )]
    result_json: JsValue,
) -> Result<usize, JsValue> {
    let result: StatementResult = from_js_json(&result_json, "resultJson")?;
    Ok(result.warning_count())
}

/// Whether a model declares a node.
///
/// Free-function twin of Python `FinancialModelSpec.has_node` (Rust
/// `FinancialModelSpec::has_node`).
/// @param modelJson - `FinancialModelSpec` (object or JSON).
/// @param nodeId - Node identifier to look up.
/// @returns `true` when the model declares `nodeId`.
///
/// # Errors
///
/// Throws with kind `validation` if the model is malformed or fails semantic
/// validation.
#[wasm_bindgen(js_name = financialModelHasNode)]
pub fn financial_model_has_node(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
) -> Result<bool, JsValue> {
    let model = crate::api::statements::load_model(&model_json, "modelJson")?;
    Ok(model.has_node(&js_string(&node_id, "nodeId")?))
}

/// One node specification of a model.
///
/// Free-function twin of Python `FinancialModelSpec.get_node` (Rust
/// `FinancialModelSpec::get_node`).
/// @param modelJson - `FinancialModelSpec` (object or JSON).
/// @param nodeId - Node identifier to look up.
/// @returns The `NodeSpec` plain object, or `undefined` when the model has no such node.
///
/// # Errors
///
/// Throws with kind `validation` if the model is malformed or fails semantic
/// validation.
#[wasm_bindgen(js_name = financialModelGetNode, unchecked_return_type = "generated.statements.NodeSpec | undefined")]
pub fn financial_model_get_node(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model_json, "modelJson")?;
    match model.get_node(&js_string(&node_id, "nodeId")?) {
        Some(node) => to_js_value(node),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Count the declared model nodes.
/// @param modelJson - Financial model object or its JSON text.
/// @returns Number of node definitions.
/// @throws `TypeError` when `modelJson` cannot represent JSON, or `FinstackError` with kind `validation` when the model fails its wire contract or semantic checks.
#[wasm_bindgen(js_name = financialModelNodeCount)]
pub fn financial_model_node_count(
    #[wasm_bindgen(
        js_name = "modelJson",
        unchecked_param_type = "generated.statements.FinancialModelSpec | string"
    )]
    model_json: JsValue,
) -> Result<usize, JsValue> {
    let model = super::load_model(&model_json, "modelJson")?;
    Ok(model.node_count())
}

/// Count the periods in the model timeline.
/// @param modelJson - Financial model object or its JSON text.
/// @returns Number of actual and forecast periods together.
/// @throws `TypeError` when `modelJson` cannot represent JSON, or `FinstackError` with kind `validation` when the model fails its wire contract or semantic checks.
#[wasm_bindgen(js_name = financialModelPeriodCount)]
pub fn financial_model_period_count(
    #[wasm_bindgen(
        js_name = "modelJson",
        unchecked_param_type = "generated.statements.FinancialModelSpec | string"
    )]
    model_json: JsValue,
) -> Result<usize, JsValue> {
    let model = super::load_model(&model_json, "modelJson")?;
    Ok(model.period_count())
}

/// List the historical periods in the model timeline.
/// @param modelJson - Financial model object or its JSON text.
/// @returns Historical period identifiers in timeline order.
/// @throws `TypeError` when `modelJson` cannot represent JSON, or `FinstackError` with kind `validation` when the model fails its wire contract or semantic checks.
#[wasm_bindgen(js_name = financialModelActualPeriods, unchecked_return_type = "string[]")]
pub fn financial_model_actual_periods(
    #[wasm_bindgen(
        js_name = "modelJson",
        unchecked_param_type = "generated.statements.FinancialModelSpec | string"
    )]
    model_json: JsValue,
) -> Result<JsValue, JsValue> {
    let model = super::load_model(&model_json, "modelJson")?;
    let periods: Vec<_> = model
        .actual_periods()
        .map(|period| period.to_string())
        .collect();
    to_js_value(&periods)
}

/// List the forecast periods in the model timeline.
/// @param modelJson - Financial model object or its JSON text.
/// @returns Forecast period identifiers in timeline order.
/// @throws `TypeError` when `modelJson` cannot represent JSON, or `FinstackError` with kind `validation` when the model fails its wire contract or semantic checks.
#[wasm_bindgen(js_name = financialModelForecastPeriods, unchecked_return_type = "string[]")]
pub fn financial_model_forecast_periods(
    #[wasm_bindgen(
        js_name = "modelJson",
        unchecked_param_type = "generated.statements.FinancialModelSpec | string"
    )]
    model_json: JsValue,
) -> Result<JsValue, JsValue> {
    let model = super::load_model(&model_json, "modelJson")?;
    let periods: Vec<_> = model
        .forecast_periods()
        .map(|period| period.to_string())
        .collect();
    to_js_value(&periods)
}

/// List every retained finding in a check report.
/// @param reportJson - Check report object or its JSON text.
/// @returns Findings in check declaration order, then in their reported order within each check.
/// @throws `TypeError` when `reportJson` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = checkReportFindings, unchecked_return_type = "CheckFinding[]")]
pub fn check_report_findings(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "CheckReport | string")]
    report_json: JsValue,
) -> Result<JsValue, JsValue> {
    let report: CheckReport = from_js_json(&report_json, "reportJson")?;
    let findings: Vec<_> = report.findings().collect();
    to_js_value(&findings)
}

/// Read whether the check suite recorded a passing verdict.
/// @param reportJson - Check report object or its JSON text.
/// @returns `true` for a `pass` verdict. Failed, incomplete, and unevaluated reports return `false`.
/// @throws `TypeError` when `reportJson` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = checkReportPassed)]
pub fn check_report_passed(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "CheckReport | string")]
    report_json: JsValue,
) -> Result<bool, JsValue> {
    let report: CheckReport = from_js_json(&report_json, "reportJson")?;
    Ok(report.passed())
}

/// Count the findings retained by the check suite's reporting filters.
/// @param reportJson - Check report object or its JSON text.
/// @returns Number of findings in individual results, including every retained severity.
/// @throws `TypeError` when `reportJson` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = checkReportTotalFindings)]
pub fn check_report_total_findings(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "CheckReport | string")]
    report_json: JsValue,
) -> Result<usize, JsValue> {
    let report: CheckReport = from_js_json(&report_json, "reportJson")?;
    Ok(report.total_findings())
}

/// Whether a check report holds at least one error-severity finding.
///
/// Free-function twin of Python `CheckReport.has_errors` (Rust
/// `CheckReport::has_errors`).
/// @param reportJson - `CheckReport` returned by `runChecks` or carried on a statement result (object or JSON).
/// @returns `true` when the summary counts at least one error.
///
/// # Errors
///
/// Throws with kind `validation` if the report input is malformed.
#[wasm_bindgen(js_name = checkReportHasErrors)]
pub fn check_report_has_errors(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "CheckReport | string")]
    report_json: JsValue,
) -> Result<bool, JsValue> {
    let report: CheckReport = from_js_json(&report_json, "reportJson")?;
    Ok(report.has_errors())
}

/// Whether a check report holds at least one warning-severity finding.
///
/// Free-function twin of Python `CheckReport.has_warnings` (Rust
/// `CheckReport::has_warnings`).
/// @param reportJson - `CheckReport` returned by `runChecks` or carried on a statement result (object or JSON).
/// @returns `true` when the summary counts at least one warning.
///
/// # Errors
///
/// Throws with kind `validation` if the report input is malformed.
#[wasm_bindgen(js_name = checkReportHasWarnings)]
pub fn check_report_has_warnings(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "CheckReport | string")]
    report_json: JsValue,
) -> Result<bool, JsValue> {
    let report: CheckReport = from_js_json(&report_json, "reportJson")?;
    Ok(report.has_warnings())
}

/// Retained findings of one severity.
///
/// Free-function twin of Python `CheckReport.findings_by_severity` (Rust
/// `CheckReport::findings_by_severity`).
/// @param reportJson - `CheckReport` returned by `runChecks` or carried on a statement result (object or JSON).
/// @param severity - `"info"`, `"warning"` or `"error"`.
/// @returns `CheckFinding` objects of that severity, in check order.
///
/// # Errors
///
/// Throws with kind `validation` if the report input is malformed or
/// `severity` is not a severity name.
#[wasm_bindgen(js_name = checkReportFindingsBySeverity, unchecked_return_type = "CheckFinding[]")]
pub fn check_report_findings_by_severity(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "CheckReport | string")]
    report_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "CheckSeverity")] severity: JsValue,
) -> Result<JsValue, JsValue> {
    let report: CheckReport = from_js_json(&report_json, "reportJson")?;
    let severity: Severity = crate::utils::wire::js_wire(&severity, "severity")?;
    to_js_value(&report.findings_by_severity(severity))
}

/// List the instrument identifiers in a capital-structure cashflow schedule.
/// @param cashflowsJson - Original capital-structure cashflows JSON text. Passing through a JavaScript object can reorder array-index keys.
/// @returns Instrument identifiers in the serialized order of the `by_instrument` map.
/// @throws `TypeError` when `cashflowsJson` is not a string, or `FinstackError` with kind `validation` when it is malformed.
#[wasm_bindgen(js_name = capitalStructureCashflowsInstrumentIds, unchecked_return_type = "string[]")]
pub fn capital_structure_cashflows_instrument_ids(
    #[wasm_bindgen(js_name = "cashflowsJson", unchecked_param_type = "string")]
    cashflows_json: JsValue,
) -> Result<JsValue, JsValue> {
    if !cashflows_json.is_string() {
        return Err(invalid_type("cashflowsJson", "expected original JSON text"));
    }
    let cashflows: CapitalStructureCashflows = from_js_json(&cashflows_json, "cashflowsJson")?;
    let ids: Vec<_> = cashflows.instrument_ids().collect();
    to_js_value(&ids)
}

/// List the periods covered by capital-structure cashflows.
/// @param cashflowsJson - Capital-structure cashflows object or its JSON text.
/// @returns Distinct period identifiers from instrument flows and totals, in ascending Rust period order.
/// @throws `TypeError` when `cashflowsJson` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = capitalStructureCashflowsPeriods, unchecked_return_type = "string[]")]
pub fn capital_structure_cashflows_periods(
    #[wasm_bindgen(
        js_name = "cashflowsJson",
        unchecked_param_type = "generated.statements.CapitalStructureCashflows | string"
    )]
    cashflows_json: JsValue,
) -> Result<JsValue, JsValue> {
    let cashflows: CapitalStructureCashflows = from_js_json(&cashflows_json, "cashflowsJson")?;
    let periods: Vec<_> = cashflows
        .periods()
        .iter()
        .map(ToString::to_string)
        .collect();
    to_js_value(&periods)
}

/// Read one capital-structure component for an instrument or reporting total.
///
/// # Arguments
///
/// * `cashflows_json` - Capital-structure cashflows object or its serialized JSON.
/// * `component` - One of `interest_expense` (cash plus PIK), `interest_expense_cash`,
///   `interest_expense_pik`, `interest_income`, `principal_payment`,
///   `prepayment_premium`, `debt_balance`, `fees`, `accrued_interest` (cash interest earned and not yet due),
///   `interest_arrears` (cash interest due and unpaid), `principal_pending`,
///   `principal_arrears`, `principal_advance_reserve`, the receipts `fee_rebates` and `repayment_refunds`, or the funding amounts `funding_proceeds` (signed company cash) and `funding_principal`, `distress_cash` (signed company cash of recoveries, accrual paid on default and protection payments, outside debt service), or the non-cash discount amounts of term loans and revolvers `oid_amortization`, `oid_write_off` and `unamortized_oid` (balance at the close). Flows are positive payment/receipt magnitudes;
///   debt balance is closing principal. Rate hedges have zero debt balance and
///   debt accrued interest.
/// * `instrument_or_total` - Instrument identifier for native-currency amounts,
///   `total` for the consolidated reporting-currency total, or `total.<CCY>`
///   for one native currency's total. This lookup performs no FX.
/// * `period_id` - Reporting-period label such as `2025Q1` present in the result.
///
/// @returns Requested amount in major currency units; absent optional interest income is zero.
///
/// # Errors
///
/// Throws with kind `validation` for malformed inputs or period labels, and
/// kind `computation` for an unknown component or malformed scope, a scope
/// with no data for the period (including a consolidated total that could not
/// be formed), or a component the breakdown does not record.
/// @param cashflowsJson - Capital-structure cashflows object or its serialized JSON.
/// @param component - One of `interest_expense` (cash plus PIK), `interest_expense_cash`, `interest_expense_pik`, `interest_income`, `net_interest_expense_cash`, `principal_payment` and its parts `scheduled_principal`, `mandatory_prepayment`, `voluntary_prepayment` and `sweep_prepayment`, `prepayment_premium` (call premium paid on top of the principal), `scheduled_cash_interest_due` and `scheduled_principal_due` (scheduled service recognized once on its contractual due date, paid or not), `fees`, `opening_balance`, `debt_balance`, `accrued_interest`, `interest_arrears`, `principal_pending`, `principal_arrears`, `principal_advance_reserve`, the receipts `fee_rebates` and `repayment_refunds`, or the funding amounts `funding_proceeds` (signed company cash) and `funding_principal`, `distress_cash` (signed company cash of recoveries, accrual paid on default and protection payments, outside debt service), or the non-cash discount amounts of term loans and revolvers `oid_amortization`, `oid_write_off` and `unamortized_oid` (balance at the close). Flows are positive magnitudes; balances are period-close economic principal.
/// @param instrumentOrTotal - The scope: an instrument identifier for its native-currency amount, `total` for the consolidated total in the reporting currency, or `total.<CCY>` (for example `total.EUR`) for the total of the instruments in one native currency. This lookup performs no FX.
/// @param periodId - Reporting-period label such as `2025Q1` present in the result.
#[wasm_bindgen(js_name = capitalStructureCashflowsGetComponent)]
pub fn capital_structure_cashflows_get_component(
    #[wasm_bindgen(
        js_name = "cashflowsJson",
        unchecked_param_type = "generated.statements.CapitalStructureCashflows | string"
    )]
    cashflows_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] component: JsValue,
    #[wasm_bindgen(js_name = "instrumentOrTotal", unchecked_param_type = "string")]
    instrument_or_total: JsValue,
    #[wasm_bindgen(js_name = "periodId", unchecked_param_type = "string")] period_id: JsValue,
) -> Result<f64, JsValue> {
    let cashflows: CapitalStructureCashflows = from_js_json(&cashflows_json, "cashflowsJson")?;
    cashflows
        .get_component(
            &js_string(&component, "component")?,
            &js_string(&instrument_or_total, "instrumentOrTotal")?,
            &self::period_id(&period_id)?,
        )
        .map_err(to_js_err)
}

/// Read one capital-structure amount as exact money.
///
/// Free-function twin of Python `CapitalStructureCashflows.get_money` (Rust
/// `CapitalStructureCashflows::get_money`): the typed form of
/// `capitalStructureCashflowsGetComponent`, with the same component and scope
/// names.
///
/// @returns `Money` wire object (`{amount, currency}`): the exact amount in the scope's currency.
///
/// # Errors
///
/// Throws with kind `validation` for malformed inputs or period labels, and
/// kind `computation` for an unknown component or malformed scope, a scope
/// with no data for the period (including a consolidated total that could not
/// be formed), or a component the breakdown does not record.
/// @param cashflowsJson - Capital-structure cashflows object or its serialized JSON.
/// @param component - A component name accepted by `capitalStructureCashflowsGetComponent`, for example `interest_expense_cash` or `debt_balance`.
/// @param scope - An instrument identifier for its native-currency amount, `total` for the consolidated total in the reporting currency, or `total.<CCY>` for the total of the instruments in one native currency. This lookup performs no FX.
/// @param periodId - Reporting-period label such as `2025Q1` present in the result.
#[wasm_bindgen(js_name = capitalStructureCashflowsGetMoney, unchecked_return_type = "generated.statements.Money")]
pub fn capital_structure_cashflows_get_money(
    #[wasm_bindgen(
        js_name = "cashflowsJson",
        unchecked_param_type = "generated.statements.CapitalStructureCashflows | string"
    )]
    cashflows_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] component: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] scope: JsValue,
    #[wasm_bindgen(js_name = "periodId", unchecked_param_type = "string")] period_id: JsValue,
) -> Result<JsValue, JsValue> {
    let cashflows: CapitalStructureCashflows = from_js_json(&cashflows_json, "cashflowsJson")?;
    let component = js_string(&component, "component")?
        .parse()
        .map_err(to_js_err)?;
    let scope = js_string(&scope, "scope")?.parse().map_err(to_js_err)?;
    let money = cashflows
        .get_money(component, &scope, &self::period_id(&period_id)?)
        .map_err(to_js_err)?;
    to_js_value(&money)
}
