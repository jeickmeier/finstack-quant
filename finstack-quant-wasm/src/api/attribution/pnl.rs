//! Attribution execution, bridge, batch, and return-contribution WASM entry points.

//! Structured inputs use canonical wire objects. JSON result methods preserve
//! exact decimal amounts and field order.

use crate::api::core::market_context::{JsMarketContext, load_market};
use crate::utils::input::{from_js_json, invalid_type, is_plain_object, js_string, json_text};
use crate::utils::to_js_err;
use finstack_quant_attribution::{
    AttributionEnvelope, AttributionInputs, AttributionOptions, AttributionResult,
    AttributionResultEnvelope, PnlAttribution, PnlBucketShare,
};
use finstack_quant_valuations::pricer::{ParsedInstrument, parse_boxed_instrument_from_json};
use wasm_bindgen::prelude::*;

fn attribution_inputs<T: serde::de::DeserializeOwned>(
    value: &JsValue,
    label: &str,
    expected: &str,
) -> Result<T, JsValue> {
    if !is_plain_object(value) {
        return Err(invalid_type(label, expected));
    }
    from_js_json(value, label)
}

fn attribution_instrument(value: &JsValue) -> Result<ParsedInstrument, JsValue> {
    parse_boxed_instrument_from_json(&json_text(value, "instrument")?, None, None)
        .map_err(to_js_err)
}

fn run_attribute_pnl(instrument: &JsValue, inputs: &JsValue) -> Result<AttributionResult, JsValue> {
    let instrument = attribution_instrument(instrument)?;
    attribution_inputs::<AttributionInputs>(
        inputs,
        "inputs",
        "expected an AttributionInputs object",
    )?
    .attribute_pnl(instrument)
    .map_err(to_js_err)
}

/// Attribute one instrument using shared market snapshots and execution options.
/// @param instrument - Canonical versioned instrument envelope as an object or JSON string.
/// @param inputs - Opening and closing market states, ISO dates, method and optional model or execution controls.
/// @returns The attribution result in its native or configured reporting currency.
/// @throws FinstackError on invalid instrument, market, valuation date, method or pricing controls, missing market data, or internal execution failure.
#[wasm_bindgen(js_name = attributePnl, unchecked_return_type = "PnlAttribution")]
pub fn attribute_pnl(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] instrument: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AttributionInputs")] inputs: JsValue,
) -> Result<JsValue, JsValue> {
    let result = run_attribute_pnl(&instrument, &inputs)?;
    crate::utils::to_js_value(&result.attribution)
}

/// Attribute one instrument and serialize the result as canonical Rust JSON.
/// @param instrument - Canonical versioned instrument envelope as an object or JSON string.
/// @param inputs - Opening and closing market states, ISO dates, method and optional model or execution controls.
/// @returns Compact attribution JSON preserving exact decimal amounts and map order.
/// @throws FinstackError if instrument preparation, attribution or serialization fails.
#[wasm_bindgen(js_name = attributePnlJson)]
pub fn attribute_pnl_json(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] instrument: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AttributionInputs")] inputs: JsValue,
) -> Result<String, JsValue> {
    let result = run_attribute_pnl(&instrument, &inputs)?;
    serde_json::to_string(&result.attribution).map_err(to_js_err)
}

fn run_attribute_pnl_envelope(value: &JsValue) -> Result<AttributionResultEnvelope, JsValue> {
    if !is_plain_object(value) {
        return Err(invalid_type(
            "envelope",
            "expected an AttributionEnvelope object",
        ));
    }
    let envelope: AttributionEnvelope = from_js_json(value, "envelope")?;
    finstack_quant_attribution::attribute_pnl_envelope(&envelope).map_err(to_js_err)
}

/// Execute an attribution request and return the result with its policy metadata.
/// @param envelope - Versioned attribution request object with an instrument and shared inputs.
/// @returns The attribution result envelope as a plain object.
/// @throws FinstackError if the request violates its wire shape or attribution fails.
#[wasm_bindgen(js_name = attributePnlEnvelope, unchecked_return_type = "AttributionResultEnvelope")]
pub fn attribute_pnl_envelope(
    #[wasm_bindgen(unchecked_param_type = "generated.attribution.AttributionEnvelope")]
    envelope: JsValue,
) -> Result<JsValue, JsValue> {
    let result = run_attribute_pnl_envelope(&envelope)?;
    crate::utils::to_js_value(&result)
}

/// Execute an attribution request and serialize the result envelope as native JSON.
/// @param envelope - Versioned attribution request object with an instrument and shared inputs.
/// @returns Compact result-envelope JSON preserving exact decimal amounts and map order.
/// @throws FinstackError if the request violates its wire shape, attribution fails, or the result cannot be serialized.
#[wasm_bindgen(js_name = attributePnlEnvelopeJson)]
pub fn attribute_pnl_envelope_json(
    #[wasm_bindgen(unchecked_param_type = "generated.attribution.AttributionEnvelope")]
    envelope: JsValue,
) -> Result<String, JsValue> {
    let result = run_attribute_pnl_envelope(&envelope)?;
    serde_json::to_string(&result).map_err(to_js_err)
}

/// Validate an attribution specification JSON.
///
/// Deserializes against the `AttributionEnvelope` schema, checks the
/// `schema` version tag used by `attributePnlEnvelope` and returns canonical
/// JSON.
///
/// # Errors
///
/// Rejects malformed, schema-incompatible, or unsupported-version `json`, or
/// failure to serialize the canonical attribution envelope.
/// @param json - Canonical JSON string defining the object to deserialize or normalize.
/// @returns Canonical attribution-envelope JSON after schema validation.
#[wasm_bindgen(js_name = validateAttributionJson)]
pub fn validate_attribution_json(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] json: JsValue,
) -> Result<String, JsValue> {
    let json: &str = &json_text(&json, "json")?;
    finstack_quant_attribution::validate_attribution_json(json).map_err(to_js_err)
}

/// Return the default waterfall factor ordering as canonical snake-case values.
///
/// # Errors
///
/// Rejects if the default factor identifiers cannot be serialized to
/// JavaScript.
/// @returns Default waterfall factor names in execution order.
#[wasm_bindgen(js_name = defaultWaterfallOrder, unchecked_return_type = "string[]")]
pub fn default_waterfall_order() -> Result<JsValue, JsValue> {
    let factors: Vec<String> = finstack_quant_attribution::default_waterfall_order()
        .into_iter()
        .map(|factor| factor.as_str().to_owned())
        .collect();
    crate::utils::to_js_value(&factors)
}

/// Return the default metric IDs used by metrics-based attribution.
///
/// # Errors
///
/// Rejects if the default metric identifiers cannot be serialized to
/// JavaScript.
/// @returns Default metric identifiers used by metrics-based attribution.
#[wasm_bindgen(js_name = defaultAttributionMetrics, unchecked_return_type = "string[]")]
pub fn default_attribution_metrics() -> Result<JsValue, JsValue> {
    let metrics: Vec<String> = finstack_quant_attribution::default_attribution_metrics()
        .into_iter()
        .map(|m| m.to_string())
        .collect();
    crate::utils::to_js_value(&metrics)
}

/// Headline P&L bridge: `value(T₁) − value(T₀)` in one currency.
///
/// Mirrors Python `pnl_bridge` (Rust `pnl_bridge`): two repricings and no
/// factor loop. The T₀ value converts into `targetCurrency` with the T₀
/// market's FX and the T₁ value with the T₁ market's FX. Use `attributePnl`
/// when the factor decomposition matters.
/// @param instrumentJson - Canonical `finstack_quant.instrument/1` envelope (object or JSON).
/// @param marketT0Json - Canonical MarketContext at the opening date.
/// @param marketT1Json - Canonical MarketContext at the closing date.
/// @param asOfT0 - Opening valuation date as an ISO-8601 string.
/// @param asOfT1 - Closing valuation date as an ISO-8601 string.
/// @param targetCurrency - ISO-4217 currency of the returned P&L.
/// @returns The P&L as a `Money` handle in `targetCurrency`.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, kind `not_found`
/// if a curve, market item or FX leg is missing, and kind `computation` if
/// pricing fails.
#[wasm_bindgen(js_name = pnlBridge)]
pub fn pnl_bridge(
    #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "JsonInput")] instrument_json: JsValue,
    #[wasm_bindgen(js_name = "marketT0Json", unchecked_param_type = "JsonInput")]
    market_t0_json: JsValue,
    #[wasm_bindgen(js_name = "marketT1Json", unchecked_param_type = "JsonInput")]
    market_t1_json: JsValue,
    #[wasm_bindgen(js_name = "asOfT0", unchecked_param_type = "string")] as_of_t0: JsValue,
    #[wasm_bindgen(js_name = "asOfT1", unchecked_param_type = "string")] as_of_t1: JsValue,
    #[wasm_bindgen(js_name = "targetCurrency", unchecked_param_type = "string")]
    target_currency: JsValue,
) -> Result<crate::api::core::money::JsMoney, JsValue> {
    let instrument = finstack_quant_valuations::pricer::parse_boxed_instrument_from_json(
        &json_text(&instrument_json, "instrumentJson")?,
        None,
        None,
    )
    .map_err(to_js_err)?;
    let instrument: std::sync::Arc<dyn finstack_quant_valuations::instruments::Instrument> =
        std::sync::Arc::from(instrument.into_boxed());
    let market_t0 = load_market(&market_t0_json, "marketT0Json")?;
    let market_t1 = load_market(&market_t1_json, "marketT1Json")?;
    let target_currency: finstack_quant_core::currency::Currency =
        js_string(&target_currency, "targetCurrency")?
            .parse()
            .map_err(to_js_err)?;
    let inner = finstack_quant_attribution::pnl_bridge(
        &instrument,
        &market_t0,
        &market_t1,
        crate::utils::parse_iso_date(&js_string(&as_of_t0, "asOfT0")?)?,
        crate::utils::parse_iso_date(&js_string(&as_of_t1, "asOfT1")?)?,
        target_currency,
    )
    .map_err(to_js_err)?;
    Ok(crate::api::core::money::JsMoney { inner })
}

/// Attribute a batch using canonical shared inputs and instrument envelopes.
///
/// # Arguments
///
/// * `inputs` - Shared market states, dates, method and execution options.
/// * `instruments` - Ordered array of versioned instrument envelopes, each
///   an object or JSON string.
///
/// # Returns
///
/// One `PnlAttribution` object per instrument, in input order.
///
/// # Errors
///
/// Throws a classified `FinstackError` for malformed inputs or envelopes,
/// or the first instrument's pricing, market-data, currency or validation error.
/// @param inputs - Shared opening and closing market states, ISO dates, method and optional execution controls.
/// @param instruments - Ordered array of versioned instrument envelopes, each an object or JSON string.
/// @returns One `PnlAttribution` object per instrument, in input order.
#[wasm_bindgen(js_name = attributePnlMany, unchecked_return_type = "PnlAttribution[]")]
pub fn attribute_pnl_many(
    #[wasm_bindgen(unchecked_param_type = "AttributionInputs")] inputs: JsValue,
    #[wasm_bindgen(unchecked_param_type = "JsonInput[]")] instruments: JsValue,
) -> Result<JsValue, JsValue> {
    let inputs: finstack_quant_attribution::AttributionInputs =
        attribution_inputs(&inputs, "inputs", "expected an AttributionInputs object")?;
    let instruments = attribution_instruments(instruments)?;
    if instruments.is_empty() {
        return crate::utils::to_js_value(&Vec::<PnlAttribution>::new());
    }
    let (market_t0, market_t1) = inputs.evaluation_markets().map_err(to_js_err)?;
    let rows = finstack_quant_attribution::attribute_pnl_many(
        &inputs.options,
        &market_t0,
        &market_t1,
        instruments,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&rows)
}

fn attribution_instruments(instruments: JsValue) -> Result<Vec<ParsedInstrument>, JsValue> {
    let instruments = instruments
        .dyn_into::<js_sys::Array>()
        .map_err(|_| invalid_type("instruments", "expected an array of instrument envelopes"))?;
    instruments
        .iter()
        .map(|instrument| attribution_instrument(&instrument))
        .collect()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PnlReportDetails {
    explain: String,
    residual_within_tolerance: bool,
    buckets: Vec<PnlBucketShare>,
}

impl From<&PnlAttribution> for PnlReportDetails {
    fn from(attribution: &PnlAttribution) -> Self {
        Self {
            explain: attribution.explain(false),
            residual_within_tolerance: attribution.residual_within_tolerance(None, None),
            buckets: attribution.pct_of_total_by_bucket(),
        }
    }
}

#[derive(serde::Serialize)]
struct PnlReportRow<'a> {
    attribution: &'a PnlAttribution,
    #[serde(flatten)]
    details: PnlReportDetails,
}

/// Attribute a batch and return the native report fields for each result.
///
/// The explanation hides zero-valued factors and the residual verdict uses the
/// run's own tolerances. Bucket shares are signed percentages of total P&L.
///
/// # Arguments
///
/// * `options` - Shared ISO valuation dates, attribution method and optional
///   execution controls.
/// * `market_t0` - Opening market handle supplying T₀ prices, curves, fixings and FX.
/// * `market_t1` - Closing market handle supplying T₁ prices, curves, fixings and FX.
/// * `instruments` - Ordered array of versioned instrument envelopes, each
///   an object or a JSON string.
///
/// # Errors
///
/// Returns a classified error if input decoding, serialization or an
/// instrument's attribution fails.
///
/// @param options - Shared ISO valuation dates, attribution method and optional execution controls.
/// @param marketT0 - Native handle supplying opening market prices, curves, fixings and FX.
/// @param marketT1 - Native handle supplying closing market prices, curves, fixings and FX.
/// @param instruments - Ordered array of versioned instrument envelopes, each an object or JSON string.
/// @returns One row per instrument in input order, with attribution, explanation, residual verdict, and factor shares.
/// @throws FinstackError if input decoding, serialization or an instrument's attribution fails.
#[wasm_bindgen(
    js_name = attributePnlManyWithReport,
    unchecked_return_type = "{ attribution: PnlAttribution; explain: string; residualWithinTolerance: boolean; buckets: PnlBucketShare[] }[]"
)]
pub fn attribute_pnl_many_with_report(
    #[wasm_bindgen(unchecked_param_type = "AttributionOptions")] options: JsValue,
    #[wasm_bindgen(js_name = "marketT0")] market_t0: &JsMarketContext,
    #[wasm_bindgen(js_name = "marketT1")] market_t1: &JsMarketContext,
    #[wasm_bindgen(unchecked_param_type = "JsonInput[]")] instruments: JsValue,
) -> Result<JsValue, JsValue> {
    let options: AttributionOptions =
        attribution_inputs(&options, "options", "expected an AttributionOptions object")?;
    let instruments = attribution_instruments(instruments)?;
    let attributions = finstack_quant_attribution::attribute_pnl_many(
        &options,
        market_t0.inner(),
        market_t1.inner(),
        instruments,
    )
    .map_err(to_js_err)?;
    let report: Vec<_> = attributions
        .iter()
        .map(|attribution| PnlReportRow {
            attribution,
            details: attribution.into(),
        })
        .collect();
    crate::utils::to_js_value(&report)
}

/// Compute return-contribution attribution from a specification.
///
/// Mirrors Python `attribute_return_contribution` (Rust
/// `attribute_return_contribution`): per-position contributions, group and
/// factor roll-ups and, with a benchmark, Brinson-style allocation and
/// selection effects.
/// @param spec - `ReturnContributionSpec` (object or JSON): positions with weights and returns, weighting scheme and optional benchmark.
/// @returns Plain `ReturnContributionResult` object.
///
/// # Errors
///
/// Throws with kind `validation` if the spec is malformed or violates the
/// weighting/benchmark invariants (including a Brinson group with zero net
/// weight but nonzero contribution).
#[wasm_bindgen(js_name = attributeReturnContribution, unchecked_return_type = "ReturnContributionResult")]
pub fn attribute_return_contribution(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: finstack_quant_attribution::ReturnContributionSpec =
        crate::utils::input::from_js_json(&spec, "spec")?;
    let result =
        finstack_quant_attribution::attribute_return_contribution(&spec).map_err(to_js_err)?;
    crate::utils::to_js_value(&result)
}

/// Compute return-contribution attribution and return wire JSON.
///
/// Wire twin of `attributeReturnContribution` (Rust
/// `attribute_return_contribution_json`).
/// @param specJson - `ReturnContributionSpec` (object or JSON).
/// @returns Canonical `ReturnContributionResult` JSON text.
///
/// # Errors
///
/// Throws with kind `validation` if the spec is malformed or violates the
/// weighting/benchmark invariants.
#[wasm_bindgen(js_name = attributeReturnContributionJson)]
pub fn attribute_return_contribution_json(
    #[wasm_bindgen(js_name = "specJson", unchecked_param_type = "JsonInput")] spec_json: JsValue,
) -> Result<String, JsValue> {
    finstack_quant_attribution::attribute_return_contribution_json(&json_text(
        &spec_json, "specJson",
    )?)
    .map_err(to_js_err)
}

/// Validate a return-contribution specification and return its canonical JSON.
///
/// Wraps Rust `validate_return_contribution_json`: the spec is parsed and
/// executed, so a spec that validates here also computes.
/// @param specJson - `ReturnContributionSpec` (object or JSON).
/// @returns Canonical compact spec JSON.
///
/// # Errors
///
/// Throws with kind `validation` if the spec is malformed or violates the
/// weighting/benchmark invariants.
#[wasm_bindgen(js_name = validateReturnContributionJson)]
pub fn validate_return_contribution_json(
    #[wasm_bindgen(js_name = "specJson", unchecked_param_type = "JsonInput")] spec_json: JsValue,
) -> Result<String, JsValue> {
    finstack_quant_attribution::validate_return_contribution_json(&json_text(
        &spec_json, "specJson",
    )?)
    .map_err(to_js_err)
}
