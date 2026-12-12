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

/// Compare hold-versus-tender economics for a distressed exchange offer.
///
/// Returns an object with `exchange_type`, `old_npv`, `new_npv`,
/// `consent_fee`, `equity_sweetener_value`, `tender_total`, `delta_npv`,
/// `breakeven_recovery` and `tender_recommended`. Tendering is recommended
/// only when the total consideration exceeds the hold-out value by more than
/// 2%.
/// @param offer - `ExchangeOffer` object or JSON text: `old_pv`, `new_pv`, `consent_fee` and `equity_sweetener_value` (non-negative, one monetary unit) and `exchange_type` (`par_for_par`, `discount`, `uptier` or `downtier`).
/// @returns Tender total, NPV pickup, breakeven recovery, and recommendation.
///
/// # Errors
///
/// Throws a JavaScript exception if the offer is malformed, has an unknown
/// field or structure, or any monetary input is negative or non-finite.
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

/// Minimum NPV ratio at which a tender is recommended. Twin of the Rust and
/// Python constant `TENDER_RECOMMENDATION_HURDLE`: a holder is advised to
/// tender when the tender NPV exceeds `old_npv` times this hurdle.
/// @returns The dimensionless hurdle multiple.
#[wasm_bindgen(js_name = tenderRecommendationHurdle)]
pub fn tender_recommendation_hurdle() -> f64 {
    finstack_quant_models::credit::liability_management::TENDER_RECOMMENDATION_HURDLE
}
