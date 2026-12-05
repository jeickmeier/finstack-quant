//! DSCR / target-coverage debt sculpting WASM entry points.

use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_cashflows::sculpting::{SculptingRequest, sculpt_debt as rust_sculpt_debt};
use wasm_bindgen::prelude::*;

/// Size debt capacity and sculpt a principal repayment schedule to target DSCR without market curves.
///
/// @param request - `SculptingRequest` wire object specifying dates, CFADS, target DSCR, rate, schedule, and constraints.
/// @returns `SculptedDebtResult` wire object with sized principal, binding constraint, amortization spec, schedule, and per-period DSCR diagnostics.
/// @throws If `request` fails schema or financial validation (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = sculptDebt, unchecked_return_type = "generated.cashflows.SculptedDebtResult")]
pub fn sculpt_debt_js(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.SculptingRequest | string")]
    request: JsValue,
) -> Result<JsValue, JsValue> {
    let req: SculptingRequest = from_js_json(&request, "request")?;
    let res = rust_sculpt_debt(&req, None).map_err(to_js_err)?;
    to_js_value(&res)
}

/// Size debt capacity and sculpt a principal repayment schedule to target DSCR using market curves.
///
/// @param request - `SculptingRequest` wire object specifying dates, CFADS, target DSCR, rate, schedule, and constraints.
/// @param market - `MarketContext` handle holding forward curves, historical fixings, and optional LLCR discount curve.
/// @returns `SculptedDebtResult` wire object with sized principal, binding constraint, amortization spec, schedule, and per-period DSCR diagnostics.
/// @throws If `request` fails validation, a referenced curve is missing (kind `not_found`), or sculpting fails (kind `validation`).
#[wasm_bindgen(
    js_name = sculptDebtWithMarket,
    unchecked_return_type = "generated.cashflows.SculptedDebtResult"
)]
pub fn sculpt_debt_with_market_js(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.SculptingRequest | string")]
    request: JsValue,
    market: &JsMarketContext,
) -> Result<JsValue, JsValue> {
    let req: SculptingRequest = from_js_json(&request, "request")?;
    let res = rust_sculpt_debt(&req, Some(market.inner())).map_err(to_js_err)?;
    to_js_value(&res)
}
