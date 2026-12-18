//! Result report lookup and report-level quote projection.
//!
//! WASM calibration results are plain `CalibrationResultEnvelope` objects, so
//! the Rust `CalibrationResult::step_report` and `CalibrationReport::quote_rows`
//! methods are exposed as functions taking those objects.

use super::execute::{execute_error_to_js, load_result};
use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::{from_js_json, js_string, json_text};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_calibration::CalibrationReport;
use finstack_quant_calibration::api::schema::CalibrationPlan;
use finstack_quant_calibration::api::validate::CalibrationValidationReport;
use wasm_bindgen::prelude::*;

/// Report of one calibration step, read from a calibration result.
///
/// Free-function twin of Python `CalibrationResultEnvelope.step_report` (Rust
/// `CalibrationResult::step_report`).
/// @param resultJson - `CalibrationResultEnvelope` returned by `calibrate` (object or JSON).
/// @param stepId - Identifier of the calibration step, as given in the plan.
/// @returns The step's `CalibrationReport`, with raw residuals keyed by quote id.
///
/// # Errors
///
/// Throws a `CalibrationEnvelopeError` if the result is malformed or exceeds
/// the default load limits, and a `FinstackError` with `kind: "not_found"`
/// naming the available step ids if no step has the given `stepId`.
#[wasm_bindgen(js_name = calibrationResultStepReport, unchecked_return_type = "generated.calibration.CalibrationReport")]
pub fn calibration_result_step_report(
    #[wasm_bindgen(
        js_name = "resultJson",
        unchecked_param_type = "CalibrationResultEnvelope | string"
    )]
    result_json: JsValue,
    #[wasm_bindgen(js_name = "stepId", unchecked_param_type = "string")] step_id: JsValue,
) -> Result<JsValue, JsValue> {
    let result_json: &str = &json_text(&result_json, "resultJson")?;
    let step_id: &str = &js_string(&step_id, "stepId")?;
    let result = load_result(result_json).map_err(execute_error_to_js)?;
    let report = result.result.step_report(step_id).map_err(to_js_err)?;
    to_js_value(report)
}

/// Per-quote fit rows of a calibration report.
///
/// The same projection as Python `CalibrationReport.to_arrow()`. Without
/// recorded diagnostics, each residual produces a row with omitted `quote_value`,
/// omitted `sensitivity`, and `sensitivity_unavailable_reason: "not_computed"`.
/// @param report - Calibration report returned by `calibrationResultStepReport` or a calibrator (object or JSON).
/// @returns One `QuoteQuality` row per quote: `quote_label`, `quote_value` (the market quote in its native units, when recorded), `residual` (signed error in the report's declared units; the target is zero), signed `sensitivity` (when computed), and `sensitivity_unavailable_reason` (when unavailable).
/// @throws `TypeError` for invalid host shapes or `FinstackError` with `kind: "validation"` if the report does not match the schema.
#[wasm_bindgen(js_name = calibrationReportQuoteRows, unchecked_return_type = "generated.calibration.QuoteQuality[]")]
pub fn calibration_report_quote_rows(
    #[wasm_bindgen(unchecked_param_type = "generated.calibration.CalibrationReport | string")]
    report: JsValue,
) -> Result<JsValue, JsValue> {
    let report: CalibrationReport = from_js_json(&report, "report")?;
    to_js_value(&report.quote_rows())
}

/// Restore the final calibrated market snapshot as a pricing handle.
/// @param result - Calibration result envelope returned by `calibrate`, as an object or JSON string.
/// @returns A market context containing the calibrated curves, surfaces, scalars and carried market data.
/// @throws `TypeError` for an unsupported input type, `CalibrationEnvelopeError` for a malformed or oversized result, or `FinstackError` if the market cannot be restored.
#[wasm_bindgen(js_name = calibrationResultMarket)]
pub fn calibration_result_market(
    #[wasm_bindgen(unchecked_param_type = "CalibrationResultEnvelope | string")] result: JsValue,
) -> Result<JsMarketContext, JsValue> {
    let result = load_result(&json_text(&result, "result")?).map_err(execute_error_to_js)?;
    result
        .result
        .market()
        .map(JsMarketContext::from_inner)
        .map_err(to_js_err)
}

/// Read the identifiers of executed calibration steps in Rust string sort order.
/// @param result - Calibration result envelope returned by `calibrate`, as an object or JSON string.
/// @returns Step identifiers sorted lexicographically by UTF-8 byte order, including integer-like identifiers.
/// @throws `TypeError` for an unsupported input type, `CalibrationEnvelopeError` for a malformed or oversized result, or `FinstackError` if the identifier array cannot be serialized.
#[wasm_bindgen(js_name = calibrationResultStepIds, unchecked_return_type = "string[]")]
pub fn calibration_result_step_ids(
    #[wasm_bindgen(unchecked_param_type = "CalibrationResultEnvelope | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    let result = load_result(&json_text(&result, "result")?).map_err(execute_error_to_js)?;
    to_js_value(&result.result.step_ids())
}

/// Read the identifiers of calibration steps in plan execution order.
/// @param plan - Calibration plan containing ordered steps and quote-set references, as an object or JSON string.
/// @returns Ordered step identifiers, independent of the generated market object identifiers.
/// @throws `TypeError` for an unsupported input type or `FinstackError` if the plan is malformed or the identifiers cannot be serialized.
#[wasm_bindgen(js_name = calibrationPlanStepIds, unchecked_return_type = "string[]")]
pub fn calibration_plan_step_ids(
    #[wasm_bindgen(unchecked_param_type = "generated.calibration.CalibrationPlan | string")]
    plan: JsValue,
) -> Result<JsValue, JsValue> {
    let plan: CalibrationPlan = from_js_json(&plan, "plan")?;
    to_js_value(&plan.step_ids())
}

/// Read the effective stopping tolerance of the report's numerical solver.
/// @param report - Calibration report as an object or JSON string. Omitted solver settings use the Rust defaults.
/// @returns Effective solver tolerance in the solver's residual units. This is distinct from the calibration acceptance tolerance.
/// @throws `TypeError` for an unsupported input type or `FinstackError` if the report or its solver settings are malformed.
#[wasm_bindgen(js_name = calibrationReportSolverTolerance)]
pub fn calibration_report_solver_tolerance(
    #[wasm_bindgen(unchecked_param_type = "generated.calibration.CalibrationReport | string")]
    report: JsValue,
) -> Result<f64, JsValue> {
    let report: CalibrationReport = from_js_json(&report, "report")?;
    Ok(report.solver_config.tolerance())
}

/// Read the effective iteration limit of the report's numerical solver.
/// @param report - Calibration report as an object or JSON string. Omitted solver settings use the Rust defaults.
/// @returns Maximum solver iterations, a positive integer.
/// @throws `TypeError` for an unsupported input type or `FinstackError` if the report or its solver settings are malformed.
#[wasm_bindgen(js_name = calibrationReportSolverMaxIterations)]
pub fn calibration_report_solver_max_iterations(
    #[wasm_bindgen(unchecked_param_type = "generated.calibration.CalibrationReport | string")]
    report: JsValue,
) -> Result<usize, JsValue> {
    let report: CalibrationReport = from_js_json(&report, "report")?;
    Ok(report.solver_config.max_iterations())
}

/// Check whether a calibration validation report contains no structural errors.
/// @param report - Validation report returned by `dryRun`, as an object or JSON string.
/// @returns True when the report contains no structural validation errors.
/// @throws `TypeError` for an unsupported input type or `FinstackError` if the validation report is malformed.
#[wasm_bindgen(js_name = calibrationValidationReportIsValid)]
pub fn calibration_validation_report_is_valid(
    #[wasm_bindgen(unchecked_param_type = "CalibrationValidationReport | string")] report: JsValue,
) -> Result<bool, JsValue> {
    let report: CalibrationValidationReport = from_js_json(&report, "report")?;
    Ok(report.is_valid())
}
