//! Result report lookup and report-level quote projection.
//!
//! WASM calibration results are plain `CalibrationResultEnvelope` objects, so
//! the Rust `CalibrationResult::step_report` and `CalibrationReport::quote_rows`
//! methods are exposed as functions taking those objects.

use super::execute::{execute_error_to_js, load_result};
use crate::utils::input::{from_js_json, js_string, json_text};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_calibration::CalibrationReport;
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
/// recorded diagnostics, each residual produces a row with no quote value
/// and a `NaN` sensitivity.
/// @param report - Calibration report returned by `calibrationResultStepReport` or a calibrator (object or JSON).
/// @returns One `QuoteQuality` row per quote: `quote_label`, `quote_value` (the market quote in its native units, when recorded), `residual` (signed error in the report's declared units; the target is zero) and `sensitivity`.
/// @throws `TypeError` for invalid host shapes or `FinstackError` with `kind: "validation"` if the report does not match the schema.
#[wasm_bindgen(js_name = calibrationReportQuoteRows, unchecked_return_type = "generated.calibration.QuoteQuality[]")]
pub fn calibration_report_quote_rows(
    #[wasm_bindgen(unchecked_param_type = "generated.calibration.CalibrationReport | string")]
    report: JsValue,
) -> Result<JsValue, JsValue> {
    let report: CalibrationReport = from_js_json(&report, "report")?;
    to_js_value(&report.quote_rows())
}
