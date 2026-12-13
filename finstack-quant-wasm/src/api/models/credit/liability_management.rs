//! WASM bindings for `finstack_quant_models::credit` liability management.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/credit/liability_management.rs`.
//! Inputs are the canonical `ExchangeOffer` / `LmeTerms` objects, whose
//! structure labels are the snake_case wire values (`par_for_par`,
//! `discount`, `uptier`, `downtier`; `open_market_repurchase`, `tender_offer`,
//! `amend_and_extend`, `dropdown`); any other label throws. Results are
//! returned as plain JS objects with snake_case keys matching the serde
//! representation of the Rust result types.

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::credit::liability_management as lm;
use wasm_bindgen::prelude::*;

/// Check the resolved values for one holder position before comparing alternatives.
/// @param offer - An object or JSON text with a nonblank `position_id`, ISO `valuation_date`, `exchange_type` and same-currency Money fields. Supply exact decimal strings for the nonnegative holdout, replacement, separate cash, equity and minimum gain amounts. Optional `old_par` must be positive.
/// @returns The checked offer with canonical Money amounts including the caller's hurdle.
/// @throws FinstackError for malformed fields, invalid amounts, mixed currencies or unrepresentable totals.
#[wasm_bindgen(js_name = exchangeOffer, unchecked_return_type = "generated.models.ExchangeOffer")]
pub fn exchange_offer(
    #[wasm_bindgen(unchecked_param_type = "generated.models.ExchangeOffer | string")]
    offer: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&from_js_json::<lm::ExchangeOffer>(&offer, "offer")?)
}

/// Compare the present values of tendering and holding out for the same claim quantity.
/// @param offer - Resolved holder position as accepted by `exchangeOffer`. Include each entitlement once and use zero for absent consideration.
/// @returns The offer, exact tender PV, signed gain, break-even holdout PV and a strict gain-above-hurdle test. The uncapped ratio of tender PV to old face is null without old par.
/// @throws FinstackError for malformed fields, invalid amounts, mixed currencies or unrepresentable results.
#[wasm_bindgen(js_name = analyzeExchangeOffer, unchecked_return_type = "ExchangeOfferAnalysis")]
pub fn analyze_exchange_offer(
    #[wasm_bindgen(unchecked_param_type = "generated.models.ExchangeOffer | string")]
    offer: JsValue,
) -> Result<JsValue, JsValue> {
    let offer: lm::ExchangeOffer = from_js_json(&offer, "offer")?;
    to_js_value(&lm::analyze_exchange_offer(&offer).map_err(to_js_err)?)
}

/// Validate and return the transaction-specific terms of an issuer exercise.
/// @param terms - A tagged exercise or JSON text. Repurchases and tenders require a positive `purchase_price_fraction`, extensions a nonnegative `fee_fraction`. Debt exercises require positive `notional` and `participation_fraction` in [0, 1], with optional positive `ebitda` in the same currency. Dropdowns require only `asset_basis` and `transfer_fraction` in [0, 1] alongside the tag.
/// @returns The validated terms with the selected transaction's fields. All fractions are decimals, so 0.05 represents 5%.
/// @throws FinstackError when fields are unknown, missing, inappropriate to the transaction or outside the accepted domain.
#[wasm_bindgen(js_name = lmeTerms, unchecked_return_type = "generated.models.LmeTerms")]
pub fn lme_terms(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LmeTerms | string")] terms: JsValue,
) -> Result<JsValue, JsValue> {
    let terms: lm::LmeTerms = from_js_json(&terms, "terms")?;
    to_js_value(&terms)
}

/// Compute discount capture and target leverage for an issuer exercise.
/// @param terms - Tagged `LmeTerms` object or JSON text as accepted by `lmeTerms`. Supply price, fee, transfer and participation in decimal fractions and monetary amounts in one currency.
/// @returns Cash cost and par retired in that currency, signed `discount_capture_fraction` (null without retirement), `remaining_holder_impact_fraction` (asset share transferred for dropdowns), and optional leverage multiples.
/// @throws FinstackError for malformed or invalid terms or unrepresentable results.
#[wasm_bindgen(js_name = analyzeLme, unchecked_return_type = "LmeAnalysis")]
pub fn analyze_lme(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LmeTerms | string")] terms: JsValue,
) -> Result<JsValue, JsValue> {
    let terms: lm::LmeTerms = from_js_json(&terms, "terms")?;
    to_js_value(&lm::analyze_lme(&terms).map_err(to_js_err)?)
}
