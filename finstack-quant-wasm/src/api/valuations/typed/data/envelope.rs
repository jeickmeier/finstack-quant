//! Canonical instrument envelope construction from bare specs.

use crate::utils::input::js_string;
use crate::utils::to_js_err;
use wasm_bindgen::prelude::*;

// ---------------------------------------------------------------------------
// Instrument JSON helpers
// ---------------------------------------------------------------------------

/// Wrap a bare instrument spec in the canonical envelope after validating it.
///
/// Mirrors Rust `pricer::instrument_envelope_from_spec`. Build a registered
/// instrument type's bare `spec` object and pass the returned envelope object
/// straight to `priceInstrument` or `instrumentCashflows`, even when working
/// from raw JSON rather than a typed class builder.
/// @param typeTag - Canonical instrument discriminator, one of `valuations.schema.instrumentTypes()`, e.g. `"forward_rate_agreement"` or `"fx_spot"`.
/// @param spec - The bare `spec` object for that type (plain object or JSON string); tagged `{type, spec}` payloads and envelopes are rejected.
/// @returns The canonical `finstack_quant.instrument/1` envelope as a plain object (`{ schema, instrument: { type, spec } }`); use `JSON.stringify` when the wire text is needed.
/// @throws Error - Throws with kind `validation` if `spec` is not a bare object, does not deserialize as a `typeTag` instrument, or fails instrument validation; kind `invalid_type` for a wrong argument type.
#[wasm_bindgen(js_name = instrumentEnvelopeFromSpec, unchecked_return_type = "generated.valuations.InstrumentEnvelope")]
pub fn instrument_envelope_from_spec(
    #[wasm_bindgen(js_name = "typeTag", unchecked_param_type = "string")] type_tag: JsValue,
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope = finstack_quant_valuations::pricer::instrument_envelope_from_spec(
        &js_string(&type_tag, "typeTag")?,
        crate::utils::input::from_js_json(&spec, "spec")?,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&envelope)
}
