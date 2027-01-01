//! Standalone SIMM calculation for instrument envelopes.

use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::{js_opt_currency, js_opt_string, js_opt_uint, json_text};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::contract::{ContractError, DEFAULT_MAX_BYTES};
use finstack_quant_margin::SimmVersion;
use finstack_quant_valuations::instruments::envelope::instrument_load_error;
use finstack_quant_valuations::pricer::parse_boxed_instrument_from_json;
use wasm_bindgen::prelude::*;

fn add_array_bytes(
    total_bytes: usize,
    separator_bytes: usize,
    item_bytes: usize,
    max_bytes: usize,
) -> Result<usize, finstack_quant_core::Error> {
    let next = total_bytes
        .checked_add(separator_bytes)
        .and_then(|bytes| bytes.checked_add(item_bytes));
    match next {
        Some(found) if found <= max_bytes => Ok(found),
        Some(found) => Err(instrument_load_error(ContractError::LimitExceeded {
            what: "bytes",
            found,
            limit: max_bytes,
        })),
        None => Err(instrument_load_error(ContractError::LimitExceeded {
            what: "bytes",
            found: usize::MAX,
            limit: max_bytes,
        })),
    }
}

fn parse_instruments(
    instruments: &JsValue,
) -> Result<Vec<finstack_quant_valuations::pricer::ParsedInstrument>, JsValue> {
    if !js_sys::Array::is_array(instruments) {
        return Err(crate::utils::input::invalid_type(
            "instruments",
            "expected an array",
        ));
    }
    let mut total_bytes = 2usize; // enclosing `[` and `]`
    js_sys::Array::from(instruments)
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let text = json_text(&item, "instrument")?;
            let separator = usize::from(index > 0);
            total_bytes = add_array_bytes(total_bytes, separator, text.len(), DEFAULT_MAX_BYTES)
                .map_err(to_js_err)?;
            parse_boxed_instrument_from_json(&text, None, None).map_err(to_js_err)
        })
        .collect()
}

/// Calculate model SIMM for a single selected set of trades.
/// @param instruments - Canonical instrument envelopes from one netting set. Each trades at its own contractual amount and direction. The whole array is capped at 64 MiB.
/// @param market - MarketContext supplying the trades' SIMM risk factors.
/// @param asOf - ISO-8601 valuation date used for sensitivities and the result.
/// @param version - Embedded SIMM label, omitted for the registered default.
/// @param mporDays - Positive margin period of risk in business days, omitted for the version's default.
/// @param currency - USD calculation currency, omitted for USD. Sensitivities must already be USD.
/// @returns Initial margin in USD, with breakdown, methodology, valuation date and approximation flag.
/// @throws TypeError for a mistyped input, or FinstackError for an invalid instrument, empty set, unsupported currency, invalid version or margin period, missing market data or failed repricing.
#[wasm_bindgen(js_name = calculateSimm, unchecked_return_type = "generated.margin.ImResult")]
pub fn calculate_simm(
    #[wasm_bindgen(
        unchecked_param_type = "readonly (generated.valuations.InstrumentEnvelope | string)[]"
    )]
    instruments: JsValue,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] version: Option<JsValue>,
    #[wasm_bindgen(js_name = "mporDays", unchecked_optional_param_type = "number | null")]
    mpor_days: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] currency: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let instruments = parse_instruments(&instruments)?;
    let refs = instruments
        .iter()
        .map(|item| item.as_instrument())
        .collect::<Vec<_>>();
    let as_of = js_date(&as_of, "asOf")?;
    let version = js_opt_string(version.as_ref(), "version")?
        .map(|value| value.parse::<SimmVersion>())
        .transpose()
        .map_err(to_js_err)?;
    let mpor_days = js_opt_uint(mpor_days.as_ref(), "mporDays")?;
    let currency = js_opt_currency(currency.as_ref(), "currency")?;
    let result = finstack_quant_valuations::margin::calculate_simm(
        &refs,
        market.inner(),
        as_of,
        version,
        mpor_days,
        currency,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Calculate model SIMM for a netting set using an explicit prepared valuation model basis (mirrors Rust `calculate_simm_with_model`).
/// @param instruments - Canonical instrument envelopes from one netting set. Each trades at its own contractual amount and direction. The whole array is capped at 64 MiB.
/// @param market - MarketContext supplying the trades' SIMM risk factors.
/// @param asOf - ISO-8601 valuation date used for sensitivities and the result.
/// @param version - Embedded SIMM label, omitted for the registered default.
/// @param mporDays - Positive margin period of risk in business days, omitted for the version's default.
/// @param currency - USD calculation currency, omitted for USD. Sensitivities must already be USD.
/// @param model - Optional explicit pricing model key selecting the prepared valuation basis (`"discounting"`, etc.); omitted uses each instrument's default model.
/// @returns Initial margin in USD, with breakdown, methodology, valuation date and approximation flag.
/// @throws TypeError for a mistyped input, or FinstackError for an invalid instrument, empty set, non-default model mismatch, unsupported currency, invalid version or margin period, missing market data or failed repricing.
#[wasm_bindgen(js_name = calculateSimmWithModel, unchecked_return_type = "generated.margin.ImResult")]
pub fn calculate_simm_with_model(
    #[wasm_bindgen(
        unchecked_param_type = "readonly (generated.valuations.InstrumentEnvelope | string)[]"
    )]
    instruments: JsValue,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] version: Option<JsValue>,
    #[wasm_bindgen(js_name = "mporDays", unchecked_optional_param_type = "number | null")]
    mpor_days: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] currency: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] model: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let instruments = parse_instruments(&instruments)?;
    let refs = instruments
        .iter()
        .map(|item| item.as_instrument())
        .collect::<Vec<_>>();
    let as_of = js_date(&as_of, "asOf")?;
    let version = js_opt_string(version.as_ref(), "version")?
        .map(|value| value.parse::<SimmVersion>())
        .transpose()
        .map_err(to_js_err)?;
    let mpor_days = js_opt_uint(mpor_days.as_ref(), "mporDays")?;
    let currency = js_opt_currency(currency.as_ref(), "currency")?;
    let model = js_opt_string(model.as_ref(), "model")?
        .as_deref()
        .map(finstack_quant_valuations::pricer::parse_model_key)
        .transpose()
        .map_err(to_js_err)?;
    let result = finstack_quant_valuations::margin::calculate_simm_with_model(
        &refs,
        market.inner(),
        as_of,
        version,
        mpor_days,
        currency,
        model,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Calculate BCBS-IOSCO regulatory-schedule initial margin for a selected set of trades.
///
/// Each trade is priced for its mark and classified by its regulatory notional,
/// schedule asset class and residual maturity; gross IM (notional times the
/// schedule rate) is scaled by `0.4 + 0.6 * NGR`. Expired trades contribute nothing.
/// @param instruments - Canonical instrument envelopes from one netting set. Each trades at its own contractual amount and direction. The whole array is capped at 64 MiB.
/// @param market - MarketContext the trades are priced on.
/// @param asOf - ISO-8601 valuation date for the marks, maturities and result.
/// @param currency - Calculation currency, omitted for USD. Every mark and notional must already be in it.
/// @returns Schedule initial margin with its asset-class breakdown, methodology, MPOR and valuation date.
/// @throws Error - Throws with kind `invalid_type` for a mistyped input, kind `validation` for an invalid instrument, empty set, a set with no live trade, an unclassifiable trade, or a currency mismatch, kind `not_found` for missing market data, or kind `computation` for failed repricing.
#[wasm_bindgen(js_name = calculateScheduleIm, unchecked_return_type = "generated.margin.ImResult")]
pub fn calculate_schedule_im(
    #[wasm_bindgen(
        unchecked_param_type = "readonly (generated.valuations.InstrumentEnvelope | string)[]"
    )]
    instruments: JsValue,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] currency: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let instruments = parse_instruments(&instruments)?;
    let refs = instruments
        .iter()
        .map(|item| item.as_instrument())
        .collect::<Vec<_>>();
    let as_of = js_date(&as_of, "asOf")?;
    let currency = js_opt_currency(currency.as_ref(), "currency")?;
    let result = finstack_quant_valuations::margin::calculate_schedule_im(
        &refs,
        market.inner(),
        as_of,
        currency,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

#[cfg(test)]
mod tests {
    use super::add_array_bytes;
    use finstack_quant_core::contract::DEFAULT_MAX_BYTES;

    #[test]
    fn array_byte_budget_enforces_exact_whole_array_cap() {
        let mut total = 2; // `[]`
        let half = (DEFAULT_MAX_BYTES - 3) / 2;
        total = add_array_bytes(total, 0, half, DEFAULT_MAX_BYTES).expect("first item fits");
        total = add_array_bytes(total, 1, half, DEFAULT_MAX_BYTES).expect("second item fits");
        let remaining = DEFAULT_MAX_BYTES - total;
        let at_limit =
            add_array_bytes(total, 0, remaining, DEFAULT_MAX_BYTES).expect("exact cap should pass");
        assert_eq!(at_limit, DEFAULT_MAX_BYTES);

        let err = add_array_bytes(at_limit, 1, 1, DEFAULT_MAX_BYTES)
            .expect_err("exceeding whole-array cap must fail")
            .to_string();
        assert!(err.contains("input exceeds limit: bytes"), "{err}");

        let overflow = add_array_bytes(2, 1, usize::MAX, DEFAULT_MAX_BYTES)
            .expect_err("usize overflow must fail")
            .to_string();
        assert!(
            overflow.contains("input exceeds limit: bytes"),
            "{overflow}"
        );
    }
}
