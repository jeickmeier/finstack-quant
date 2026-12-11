//! Financial statement check execution and report rendering WASM entry points.

use crate::api::statements::load_model_text;
use crate::utils::input::{from_js_json, json_text, opt_json_text};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::checks::{CheckSuite, CheckSuiteSpec};
use finstack_quant_statements::evaluator::{ObservationCutoff, StatementResult};
use finstack_quant_statements_analytics::analysis::{
    credit_underwriting_checks, three_statement_checks,
};
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

/// Run checks from a suite spec against a model.
///
/// Evaluates the model when results are absent, resolves built-in and formula
/// checks, and returns a structured check report.
///
/// # Errors
///
/// Rejects malformed model, suite, or supplied result JSON; check-suite
/// resolution failures; model-evaluation failures when results are omitted;
/// missing nodes, incompatible data, or invalid check configuration during
/// execution; or failure to convert the report to JavaScript.
/// @returns Structured check report with individual results and aggregate summary.
/// @param modelJson - Financial-model specification object or JSON text. A forecast seed is a decimal string; a `bigint` in an object is read as that text.
/// @param suiteSpecJson - Check-suite specification object or JSON text. Malformed specs and invalid default thresholds are rejected before reading the model.
/// @param resultsJson - Evaluated statement-result JSON, or a rollup of it (`statementResultRollup`), which is checked at its target periods.
#[wasm_bindgen(js_name = runChecks, unchecked_return_type = "CheckReport")]
pub fn run_checks(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "suiteSpecJson", unchecked_param_type = "JsonInput")] suite_spec_json: JsValue,
    #[wasm_bindgen(
        js_name = "resultsJson",
        unchecked_optional_param_type = "JsonInput | null"
    )]
    results_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let spec: CheckSuiteSpec = from_js_json(&suite_spec_json, "json")?;
    // Preserve the worker's suite admission order. Model loading still
    // precedes resolution of the admitted suite's check identifiers.
    spec.config.validate().map_err(to_js_err)?;
    let model = json_text(&model_json, "modelJson")?;
    run_check_suite(&model, results_json.as_ref(), || {
        spec.resolve().map_err(to_js_err)
    })
}

/// Run three-statement checks using node mappings.
///
/// Accepts a model and a mapping JSON, builds the appropriate check suite, and
/// evaluates the model only when precomputed results are absent.
///
/// # Errors
///
/// Rejects malformed model, mapping, or supplied result JSON; model-evaluation
/// failures when results are omitted; incompatible data or invalid check
/// configuration; or failure to convert the report to JavaScript. A mapped node
/// that is missing from the model does not throw: its check is skipped or
/// reported as a finding.
/// @returns Structured three-statement check report with results and aggregate summary.
/// @param modelJson - Financial-model specification object or JSON text. A forecast seed is a decimal string; a `bigint` in an object is read as that text.
/// @param mappingJson - `ThreeStatementMapping` (object or JSON) naming the model nodes that feed each check.
/// @param resultsJson - Evaluated statement-result JSON.
#[wasm_bindgen(js_name = runThreeStatementChecks, unchecked_return_type = "CheckReport")]
pub fn run_three_statement_checks(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "mappingJson", unchecked_param_type = "JsonInput")]
    mapping_json: JsValue,
    #[wasm_bindgen(
        js_name = "resultsJson",
        unchecked_optional_param_type = "JsonInput | null"
    )]
    results_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    run_mapped_check_suite(
        &model_json,
        &mapping_json,
        results_json.as_ref(),
        three_statement_checks,
    )
}

/// Run credit underwriting checks using credit-specific mappings.
///
/// # Errors
///
/// Rejects malformed model, mapping, or supplied result JSON; model-evaluation
/// failures when results are omitted; incompatible data or invalid check
/// configuration; or failure to convert the report to JavaScript. A mapped node
/// that is missing from the model does not throw: its check is skipped or
/// reported as a finding.
/// @returns Structured credit-underwriting check report with results and aggregate summary.
/// @param modelJson - Financial-model specification object or JSON text. A forecast seed is a decimal string; a `bigint` in an object is read as that text.
/// @param mappingJson - `CreditMapping` (object or JSON) naming the debt, EBITDA and interest nodes plus the optional warning bands (`leverage_warn` is a `(min, max)` band in turns).
/// @param resultsJson - Evaluated statement-result JSON.
#[wasm_bindgen(js_name = runCreditUnderwritingChecks, unchecked_return_type = "CheckReport")]
pub fn run_credit_underwriting_checks(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "mappingJson", unchecked_param_type = "JsonInput")]
    mapping_json: JsValue,
    #[wasm_bindgen(
        js_name = "resultsJson",
        unchecked_optional_param_type = "JsonInput | null"
    )]
    results_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    run_mapped_check_suite(
        &model_json,
        &mapping_json,
        results_json.as_ref(),
        credit_underwriting_checks,
    )
}

fn run_mapped_check_suite<T: DeserializeOwned>(
    model: &JsValue,
    mapping: &JsValue,
    results: Option<&JsValue>,
    build_suite: impl FnOnce(T) -> finstack_quant_statements::Result<CheckSuite>,
) -> Result<JsValue, JsValue> {
    let model = json_text(model, "modelJson")?;
    let mapping = json_text(mapping, "mappingJson")?;
    run_check_suite(&model, results, || {
        let mapping = serde_json::from_str(&mapping).map_err(to_js_err)?;
        build_suite(mapping).map_err(to_js_err)
    })
}

fn run_check_suite(
    model: &str,
    results: Option<&JsValue>,
    build_suite: impl FnOnce() -> Result<CheckSuite, JsValue>,
) -> Result<JsValue, JsValue> {
    let results = opt_json_text(results, "resultsJson")?;
    let model = load_model_text(model)?;
    let suite = build_suite()?;
    let results = results
        .as_deref()
        .map(serde_json::from_str::<StatementResult>)
        .transpose()
        .map_err(to_js_err)?;
    let report = suite
        .run_model(&model, &ObservationCutoff::FullSnapshot, results.as_ref())
        .map_err(to_js_err)?;
    to_js_value(&report)
}

/// Render a check report as plain text.
///
/// # Errors
///
/// Rejects `report_json` when it is malformed or incompatible with the check
/// report schema.
/// @param reportJson - Check-report JSON.
/// @returns Plain-text check report.
#[wasm_bindgen(js_name = renderCheckReportText)]
pub fn render_check_report_text(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "JsonInput")]
    report_json: JsValue,
) -> Result<String, JsValue> {
    let report_json: &str = &json_text(&report_json, "reportJson")?;
    let report: finstack_quant_statements::checks::CheckReport =
        serde_json::from_str(report_json).map_err(to_js_err)?;
    Ok(finstack_quant_statements_analytics::analysis::render_check_report_text(&report))
}

/// Render a check report as HTML.
///
/// # Errors
///
/// Rejects `report_json` when it is malformed or incompatible with the check
/// report schema.
/// @param reportJson - Check-report JSON.
/// @returns HTML check report.
#[wasm_bindgen(js_name = renderCheckReportHtml)]
pub fn render_check_report_html(
    #[wasm_bindgen(js_name = "reportJson", unchecked_param_type = "JsonInput")]
    report_json: JsValue,
) -> Result<String, JsValue> {
    let report_json: &str = &json_text(&report_json, "reportJson")?;
    let report: finstack_quant_statements::checks::CheckReport =
        serde_json::from_str(report_json).map_err(to_js_err)?;
    Ok(finstack_quant_statements_analytics::analysis::render_check_report_html(&report))
}
