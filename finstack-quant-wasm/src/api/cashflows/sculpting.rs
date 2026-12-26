//! DSCR / target-coverage debt sculpting WASM entry points.

use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_cashflows::sculpting::{SculptingRequest, sculpt_debt};
use finstack_quant_core::market_data::context::MarketContext;
use wasm_bindgen::prelude::*;

/// Size debt capacity and sculpt a principal repayment schedule to target DSCR without market curves.
///
/// @param request - Loan terms and CFADS as a wire object or JSON. Use decimal annual rates and annual fees in basis points. Set `constraints.non_negative_principal` to `false` to permit capitalization of unpaid coupon interest (default `true`). Fees, and interest in the grace period, stay payable in cash and limit the debt size.
/// @returns Sized principal, replayable amortization, cashflows and coverage by accrual period. Cash service includes fees earned during that period and excludes `capitalized_interest`.
/// @throws If the request is malformed (kind `invalid_type`), or the terms are infeasible (kind `validation`).
#[wasm_bindgen(js_name = sculptDebt, unchecked_return_type = "generated.cashflows.SculptedDebtResult")]
pub fn sculpt_debt_js(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.SculptingRequest | string")]
    request: JsValue,
) -> Result<JsValue, JsValue> {
    sculpt(&request, None)
}

/// Size debt capacity and sculpt a principal repayment schedule to target DSCR using market curves.
///
/// @param request - Loan terms and CFADS as a wire object or JSON. Use decimal annual rates and annual fees in basis points. Set `constraints.non_negative_principal` to `false` to permit capitalization of unpaid coupon interest (default `true`). Fees, and interest in the grace period, stay payable in cash and limit the debt size.
/// @param market - `MarketContext` handle holding forward curves, historical fixings, and optional LLCR discount curve.
/// @returns Sized principal, replayable amortization, cashflows and coverage by accrual period. Cash service includes fees earned during that period and excludes `capitalized_interest`.
/// @throws If the request is malformed (kind `invalid_type`), a referenced curve is missing (kind `not_found`), or the terms are infeasible (kind `validation`).
#[wasm_bindgen(
    js_name = sculptDebtWithMarket,
    unchecked_return_type = "generated.cashflows.SculptedDebtResult"
)]
pub fn sculpt_debt_with_market_js(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.SculptingRequest | string")]
    request: JsValue,
    market: &JsMarketContext,
) -> Result<JsValue, JsValue> {
    sculpt(&request, Some(market.inner()))
}

fn sculpt(request: &JsValue, market: Option<&MarketContext>) -> Result<JsValue, JsValue> {
    let request: SculptingRequest = from_js_json(request, "request")?;
    to_js_value(&sculpt_debt(&request, market).map_err(to_js_err)?)
}
