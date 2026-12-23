#![allow(clippy::result_large_err)]

//! Calibration envelope builders and quote-perturbation WASM entry points.

use super::execute::load_envelope;
use crate::utils::input::{js_f64, js_string};
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Derive an envelope without one quote or any references to it.
/// @param envelope - Calibration envelope containing the quoted observation.
/// @param quoteId - Exact stable ID of the quote.
/// @returns Independent envelope with matching references removed.
/// @throws `TypeError` for malformed arguments, `CalibrationEnvelopeError` for an envelope that fails strict loading, or `FinstackError` for an unknown or non-quote ID.
#[wasm_bindgen(js_name = calibrationEnvelopeWithoutQuote, unchecked_return_type = "CalibrationEnvelope")]
pub fn calibration_envelope_without_quote(
    #[wasm_bindgen(unchecked_param_type = "CalibrationEnvelope")] envelope: JsValue,
    #[wasm_bindgen(js_name = "quoteId", unchecked_param_type = "string")] quote_id: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope = load_envelope(&envelope, "envelope")?;
    let quote_id = js_string(&quote_id, "quoteId")?;
    to_js_value(&envelope.without_quote(&quote_id).map_err(to_js_err)?)
}

/// Apply a signed rate or spread shock to a derived calibration envelope.
/// @param envelope - Calibration envelope with the original market inputs.
/// @param quoteSet - Exact quote-set name or null to select every quote once.
/// @param bp - Finite signed basis points. One basis point adds 0.0001 to decimal rates, lowers rate-futures prices by 0.01, or adds one to spreads quoted in basis points.
/// @returns Independent envelope with the selected quotes shifted.
/// @throws `TypeError` for malformed arguments, `CalibrationEnvelopeError` for an envelope that fails strict loading, or `FinstackError` for nonfinite shocks, unknown sets or references, or quotes without a rate or spread bump basis.
#[wasm_bindgen(js_name = calibrationEnvelopeBumpQuotesBp, unchecked_return_type = "CalibrationEnvelope")]
pub fn calibration_envelope_bump_quotes_bp(
    #[wasm_bindgen(unchecked_param_type = "CalibrationEnvelope")] envelope: JsValue,
    #[wasm_bindgen(js_name = "quoteSet", unchecked_param_type = "string | null")]
    quote_set: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] bp: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope = load_envelope(&envelope, "envelope")?;
    let quote_set = if quote_set.is_null() {
        None
    } else {
        Some(js_string(&quote_set, "quoteSet")?)
    };
    let bp = js_f64(&bp, "bp")?;
    to_js_value(
        &envelope
            .bump_quotes_bp(quote_set.as_deref(), bp)
            .map_err(to_js_err)?,
    )
}
