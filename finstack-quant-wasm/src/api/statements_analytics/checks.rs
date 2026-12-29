//! Financial statement check execution and report rendering WASM entry points.

use crate::api::statements::{load_model_text, observation_cutoff};
use crate::utils::input::{from_js_json, json_text, opt_json_text};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::checks::{CheckSuite, CheckSuiteSpec};
use finstack_quant_statements::evaluator::{ObservationCutoff, StatementResult};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements_analytics::analysis::{
    CreditPolicy, ThreeStatementPolicy, credit_underwriting_checks, three_statement_checks,
};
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
/// @param modelJson - Financial-model specification object or JSON text. A forecast seed is a decimal string.
/// @param observationCutoff - Inclusive ISO calendar date through which observations are visible, or `"full_snapshot"`. Supplied results must use the same cutoff.
/// @param suiteSpecJson - Check-suite specification object or JSON text. Malformed specs and invalid default thresholds are rejected before reading the model.
/// @param resultsJson - Evaluated statement-result JSON, or a rollup of it (`statementResultRollup`), which is checked at its target periods.
#[wasm_bindgen(js_name = runChecks, unchecked_return_type = "CheckReport")]
pub fn run_checks(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "observationCutoff", unchecked_param_type = "string")] cutoff: JsValue,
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
    run_check_suite(
        &model,
        observation_cutoff(&cutoff)?,
        results_json.as_ref(),
        |_| spec.resolve().map_err(to_js_err),
    )
}

/// Run the three-statement check suite on a model of standard taxonomy items.
///
/// The suite reads its line items from the model by taxonomy id
/// (`total_assets`, `net_income`, `cash`, ...). The balance sheet identity and
/// the retained-earnings and cash roll-forwards are its core: when the model
/// lacks an item of one, or the policy does not state its dated opening, that
/// check and the report are `incomplete`. Any other check that cannot run is
/// listed as `unevaluated`, with one informational finding that says why, and
/// does not change the report's outcome. The model is
/// evaluated only when precomputed results are absent.
///
/// # Errors
///
/// Rejects malformed model, policy, or supplied result JSON; model-evaluation
/// failures when results are omitted; incompatible data or invalid check
/// configuration; or failure to convert the report to JavaScript. A standard
/// item that is missing from the model does not throw.
/// @returns Structured three-statement check report with results and aggregate summary.
/// @param modelJson - Financial-model specification object or JSON text whose nodes carry standard taxonomy ids. A forecast seed is a decimal string.
/// @param observationCutoff - Inclusive ISO calendar date through which observations are visible, or `"full_snapshot"`. Supplied results must use the same cutoff.
/// @param policyJson - `ThreeStatementPolicy` (object or JSON): the dated `opening_cash` and `opening_retained_earnings`, the dated `opening_dividends_payable` read when the model has `dividends_payable`, and the comparison `config`. Omit for the default policy, which states no opening.
/// @param resultsJson - Evaluated statement-result JSON.
/// @throws FinstackError with kind `validation` if the policy carries an unknown key, such as a node key of the removed node mappings.
#[wasm_bindgen(js_name = runThreeStatementChecks, unchecked_return_type = "CheckReport")]
pub fn run_three_statement_checks(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "observationCutoff", unchecked_param_type = "string")] cutoff: JsValue,
    #[wasm_bindgen(
        js_name = "policyJson",
        unchecked_optional_param_type = "generated.statements_analytics.ThreeStatementPolicy | string | null"
    )]
    policy_json: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "resultsJson",
        unchecked_optional_param_type = "JsonInput | null"
    )]
    results_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let policy: ThreeStatementPolicy =
        crate::utils::wire::js_opt_wire(policy_json.as_ref(), "policyJson")?.unwrap_or_default();
    let model = json_text(&model_json, "modelJson")?;
    run_check_suite(
        &model,
        observation_cutoff(&cutoff)?,
        results_json.as_ref(),
        |model| three_statement_checks(model, policy).map_err(to_js_err),
    )
}

/// Run the credit-underwriting check suite on a model of standard taxonomy items.
///
/// The suite reads `total_debt`, `ebitda`, `interest_expense`,
/// `free_cash_flow`, `cash` and `cash_burn` from the model by id. Leverage and
/// coverage are its core: when the model lacks an item of either, that check
/// and the report are `incomplete`. Any other check whose items the model
/// lacks is listed as `unevaluated`, with one informational finding whose
/// `nodes` are the missing ids, and does not change the report's outcome.
///
/// # Errors
///
/// Rejects malformed model, policy, or supplied result JSON; model-evaluation
/// failures when results are omitted; incompatible data or invalid check
/// configuration; or failure to convert the report to JavaScript. A standard
/// item that is missing from the model does not throw.
/// @returns Structured credit-underwriting check report with results and aggregate summary.
/// @param modelJson - Financial-model specification object or JSON text whose nodes carry standard taxonomy ids. A forecast seed is a decimal string.
/// @param observationCutoff - Inclusive ISO calendar date through which observations are visible, or `"full_snapshot"`. Supplied results must use the same cutoff.
/// @param policyJson - `CreditPolicy` (object or JSON): the optional warning bands (`leverage_warn` is a `(min, max)` band in turns, `coverage_min_warn` a minimum in turns) and the comparison `config`. Omit for the defaults.
/// @param resultsJson - Evaluated statement-result JSON.
/// @throws FinstackError with kind `validation` if the policy carries an unknown key, such as a node key of the removed node mappings.
#[wasm_bindgen(js_name = runCreditUnderwritingChecks, unchecked_return_type = "CheckReport")]
pub fn run_credit_underwriting_checks(
    #[wasm_bindgen(js_name = "modelJson", unchecked_param_type = "JsonInput")] model_json: JsValue,
    #[wasm_bindgen(js_name = "observationCutoff", unchecked_param_type = "string")] cutoff: JsValue,
    #[wasm_bindgen(
        js_name = "policyJson",
        unchecked_optional_param_type = "generated.statements_analytics.CreditPolicy | string | null"
    )]
    policy_json: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "resultsJson",
        unchecked_optional_param_type = "JsonInput | null"
    )]
    results_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let policy: CreditPolicy =
        crate::utils::wire::js_opt_wire(policy_json.as_ref(), "policyJson")?.unwrap_or_default();
    let model = json_text(&model_json, "modelJson")?;
    run_check_suite(
        &model,
        observation_cutoff(&cutoff)?,
        results_json.as_ref(),
        |model| credit_underwriting_checks(model, policy).map_err(to_js_err),
    )
}

fn run_check_suite(
    model: &str,
    cutoff: ObservationCutoff,
    results: Option<&JsValue>,
    build_suite: impl FnOnce(&FinancialModelSpec) -> Result<CheckSuite, JsValue>,
) -> Result<JsValue, JsValue> {
    let results = opt_json_text(results, "resultsJson")?;
    let model = load_model_text(model)?;
    let suite = build_suite(&model)?;
    let results = results
        .as_deref()
        .map(serde_json::from_str::<StatementResult>)
        .transpose()
        .map_err(to_js_err)?;
    let report = suite
        .run_model(&model, &cutoff, results.as_ref())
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
