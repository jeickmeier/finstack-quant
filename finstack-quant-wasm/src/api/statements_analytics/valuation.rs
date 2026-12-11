//! DCF, WACC, goal-seek, formula explanation, and report WASM entry points.

use crate::api::core::market_context::load_optional_market;
use crate::utils::input::{from_js_json, js_string, js_string_seq, json_text};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements_analytics::analysis::{Explanation, ExplanationStep};
use wasm_bindgen::prelude::*;

/// Compute weighted-average cost of capital (WACC) using exact capital weights.
///
/// The costs of equity and debt are annual effective rates above -100%. The
/// debt cost is multiplied by `1 - tax_rate` before weighting.
/// @param inputs - Capital weights as exact decimal strings summing to one, annual effective equity and pre-tax debt costs as decimal numbers, and a marginal tax rate in [0, 1].
/// @returns The finite blended annual effective rate as a decimal.
/// @throws TypeError if the object contains a non-JSON value. FinstackError for malformed structured inputs, inexact capital allocation, invalid effective rates or tax domain, or unrepresentable output.
#[wasm_bindgen(js_name = wacc)]
pub fn wacc(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.WaccInputs | string")]
    inputs: JsValue,
) -> Result<f64, JsValue> {
    let inputs: finstack_quant_statements_analytics::analysis::WaccInputs =
        from_js_json(&inputs, "inputs")?;
    finstack_quant_statements_analytics::analysis::wacc(&inputs).map_err(to_js_err)
}

/// Validate the elected dates, target units and bounded root-search controls.
/// @param spec - Complete goal-seek assumptions, including the driver, target and both absolute tolerances.
/// @returns The canonical request with the dates and numerical search controls checked.
/// @throws Validation error if the request fields or bounds are invalid.
#[wasm_bindgen(js_name = goalSeekSpec, unchecked_return_type = "generated.statements_analytics.GoalSeekSpec")]
pub fn goal_seek_spec(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.GoalSeekSpec | string")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: finstack_quant_statements_analytics::analysis::GoalSeekSpec =
        from_js_json(&spec, "spec")?;
    spec.validate().map_err(to_js_err)?;
    to_js_value(&spec)
}

/// Find and verify a target at a fixed publication cutoff and market pricing date.
/// @param model - Original statement model with the elected editable forecast assumption.
/// @param spec - Explicit driver and target periods, typed amount, tolerances and search policy.
/// @param market - Held market data for linked financing. Omit for an empty market.
/// @returns Typed solved driver and target amounts, absolute tolerance, verified run
///   evidence, and a verified model copy when requested.
/// @throws If the selected observations, units, dates or root search are inadmissible,
///   or if the verified objective misses the elected target tolerance.
#[wasm_bindgen(js_name = goalSeek, unchecked_return_type = "GoalSeekResult")]
pub fn goal_seek(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.GoalSeekSpec | string")]
    spec: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let spec = from_js_json(&spec, "spec")?;
    let market = load_optional_market(market.as_ref(), "market")?.unwrap_or_default();
    let result = finstack_quant_statements_analytics::analysis::goal_seek(&model, &spec, &market)
        .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Explain a formula for a specific node and period (JSON in, structured
/// object out).
///
/// Returns the Rust `Explanation` as a structured object: `source` names the
/// value source selected for the cell (`value`, `forecast` or `formula`; absent
/// for a masked or missing cell), `forecast` carries the node's forecast spec for a
/// forecast cell, and `breakdown` lists the formula's components (including
/// `cs.*` references) when the formula produced the value. A non-finite
/// `final_value` or breakdown `value` (for example a `lag` node at the first
/// period) is the JavaScript number `NaN` or `±Infinity`. The Rust JSON form
/// writes it as the string `"nan"`, `"inf"` or `"-inf"`.
///
/// # Errors
///
/// Rejects malformed model or result JSON, an invalid `period` identifier, a
/// missing model node or node-period result, an invalid formula used to build
/// the breakdown, or failure to serialize the explanation to JavaScript.
/// @param modelJson - Financial-model specification object or JSON text. A forecast seed is a decimal string; a `bigint` in an object is read as that text.
/// @param resultsJson - Evaluated statement-result JSON.
/// @param nodeId - Stable node identifier used to select the required domain object.
/// @param period - Model period label for the requested statement value or calculation.
/// @returns Structured formula breakdown for the selected node and period.
#[wasm_bindgen(js_name = explainFormula, unchecked_return_type = "Explanation")]
pub fn explain_formula(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "resultsJson", unchecked_param_type = "JsonInput")]
    results_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<JsValue, JsValue> {
    let explanation = explain_formula_from_js(&model_json, &results_json, &node_id, &period)?;
    let js = crate::utils::to_js_value_numeric(&explanation)?;
    let breakdown = js_sys::Reflect::get(&js, &JsValue::from("breakdown"))?;
    crate::utils::restore_non_finite_rows::<ExplanationStep>(&breakdown)?;
    Ok(js)
}

/// Explain a formula for a specific node and period as formatted text.
///
/// # Errors
///
/// Rejects malformed model or result JSON, an invalid `period` identifier, a
/// missing model node or node-period result, or an invalid formula used to
/// build the explanation breakdown.
/// @param modelJson - Financial-model specification object or JSON text. A forecast seed is a decimal string; a `bigint` in an object is read as that text.
/// @param resultsJson - Evaluated statement-result JSON.
/// @param nodeId - Stable node identifier used to select the required domain object.
/// @param period - Model period label for the requested statement value or calculation.
/// @returns Formatted formula explanation for the selected node and period.
#[wasm_bindgen(js_name = explainFormulaText)]
pub fn explain_formula_text(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "resultsJson", unchecked_param_type = "JsonInput")]
    results_json: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<String, JsValue> {
    Ok(explain_formula_from_js(&model_json, &results_json, &node_id, &period)?.to_text())
}

fn explain_formula_from_js(
    model_json: &JsValue,
    results_json: &JsValue,
    node_id: &JsValue,
    period: &JsValue,
) -> Result<Explanation, JsValue> {
    let model_json: &str = &json_text(model_json, "modelJson")?;
    let results_json: &str = &json_text(results_json, "resultsJson")?;
    let node_id: &str = &js_string(node_id, "nodeId")?;
    let period: &str = &js_string(period, "period")?;
    let model = crate::api::statements::load_model_text(model_json)?;
    let results: finstack_quant_statements::evaluator::StatementResult =
        serde_json::from_str(results_json).map_err(to_js_err)?;
    let pid: finstack_quant_core::dates::PeriodId = period.parse().map_err(to_js_err)?;
    finstack_quant_statements_analytics::analysis::explain_formula(&model, &results, node_id, &pid)
        .map_err(to_js_err)
}

/// Generate a P&L summary report as formatted text.
///
/// # Errors
///
/// Rejects malformed `results_json`, `line_items` or `periods` values that are
/// not JavaScript string arrays, or any period string that is not a valid
/// statement period identifier.
/// @param resultsJson - Evaluated statement-result JSON.
/// @param lineItems - Ordered statement line-item definitions included in the summary report.
/// @param periods - Ordered period labels or observations aligned with the supplied data.
/// @returns Returns a human-readable text report, not JSON.
#[wasm_bindgen(js_name = plSummaryReportText)]
pub fn pl_summary_report_text(
    #[wasm_bindgen(js_name = "resultsJson", unchecked_param_type = "JsonInput")]
    results_json: JsValue,
    #[wasm_bindgen(js_name = "lineItems", unchecked_param_type = "string[]")] line_items: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] periods: JsValue,
) -> Result<String, JsValue> {
    let results_json: &str = &json_text(&results_json, "resultsJson")?;
    let results: finstack_quant_statements::evaluator::StatementResult =
        serde_json::from_str(results_json).map_err(to_js_err)?;
    let items = js_string_seq(&line_items, "lineItems")?;
    let period_strs = js_string_seq(&periods, "periods")?;
    let period_ids: Vec<finstack_quant_core::dates::PeriodId> = period_strs
        .iter()
        .map(|p| p.parse().map_err(to_js_err))
        .collect::<Result<Vec<_>, _>>()?;
    let report = finstack_quant_statements_analytics::analysis::PLSummaryReport::new(
        &results, items, period_ids,
    );
    Ok(report.to_string())
}

/// Format the assessment-period credit metrics without evaluating the statements again.
///
/// @param assessment - Structured report returned by `creditAssessment`, or its JSON encoding.
/// @returns Multiline text headed by the assessment period, with available ratios in turns and cash/liquidity figures in native statement units tagged with the ISO currency code when monetary.
/// @throws FinstackError with kind `validation` if the assessment does not match its JSON schema, or TypeError if the input contains a non-JSON value.
#[wasm_bindgen(js_name = creditAssessmentToText)]
pub fn credit_assessment_to_text(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CreditAssessment | string"
    )]
    assessment: JsValue,
) -> Result<String, JsValue> {
    let assessment: finstack_quant_statements_analytics::analysis::CreditAssessment =
        from_js_json(&assessment, "assessment")?;
    Ok(assessment.to_text())
}

/// Compute a structured credit assessment (leverage, coverage, FCF).
///
/// Returns a structured JavaScript object whose `series` covers every period
/// of the results' `periods` up to `period`, in timeline order.
/// Ratios are `null` when their inputs have mixed scalar/money representations,
/// different currencies, or non-finite arithmetic.
/// Trailing-year ratios step through the results' period plan in its own
/// calendar: they need every annual, semiannual, quarterly or monthly period
/// of the twelve months, or every calendar day of a daily plan (a
/// business-day grid is incomplete, so its ratios are `null`).
///
/// # Errors
///
/// Rejects malformed `results_json`, a `period` value that is not a valid
/// statement period identifier, a `period` that is not one of the results'
/// `periods` (kind `validation`), a ratio that requires a trailing-year
/// window on a weekly plan, or failure to serialize the assessment to JavaScript.
/// @param resultsJson - Evaluated statement-result JSON.
/// @param period - Statement period identifier, such as `2025Q4`, that is a period of the results in the model's own frequency: `2025` is the annual period, not the last quarter of a quarterly model.
/// @param config - Optional `CreditAssessmentConfig` (object or JSON) mapping debt, EBITDA, interest, cash, cash interest, CapEx, FCF, and liquidity node names. Omit to use standard node names.
/// @returns Credit-assessment result object from the statement results.
#[wasm_bindgen(js_name = creditAssessment, unchecked_return_type = "CreditAssessment")]
pub fn credit_assessment(
    #[wasm_bindgen(js_name = "resultsJson", unchecked_param_type = "JsonInput")]
    results_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.statements_analytics.CreditAssessmentConfig | string | null"
    )]
    config: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let results_json: &str = &json_text(&results_json, "resultsJson")?;
    let period: &str = &js_string(&period, "period")?;
    let results: finstack_quant_statements::evaluator::StatementResult =
        serde_json::from_str(results_json).map_err(to_js_err)?;
    let period: finstack_quant_core::dates::PeriodId = period.parse().map_err(to_js_err)?;
    let config: finstack_quant_statements_analytics::analysis::CreditAssessmentConfig =
        crate::utils::wire::js_opt_wire(config.as_ref(), "config")?.unwrap_or_default();
    let assessment =
        finstack_quant_statements_analytics::analysis::credit_assessment(&results, period, &config)
            .map_err(to_js_err)?;
    to_js_value(&assessment)
}
