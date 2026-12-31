//! Explicit hypothetical fixing materialization.

use crate::api::core::market_context::JsMarketContext;
use crate::utils::to_js_err;
use crate::utils::wire::js_wire;
use finstack_quant_cashflows::fixings::ProjectedFixing;
use finstack_quant_core::dates::Date;
use wasm_bindgen::prelude::*;

/// Materialize selected hypothetical observations in a copy of the frozen market.
///
/// @param market - Opening market with explicitly configured fixing series and sampling policies.
/// @param required - Exact unprefixed index identifiers paired with contractual ISO observation dates.
/// @param projections - Raw finite pre-roll quotes for the selected keys, excluding coupon adjustments.
/// @returns An independent market retaining hypothetical history separately from published observations. Release it with free().
/// @throws If a series or required observation is missing, an index or date is invalid, or projections conflict or were not requested.
#[wasm_bindgen(js_name = materializeFixings)]
pub fn materialize_fixings(
    market: &JsMarketContext,
    #[wasm_bindgen(unchecked_param_type = "readonly (readonly [string, string])[]")]
    required: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly generated.cashflows.ProjectedFixing[]")]
    projections: JsValue,
) -> Result<JsMarketContext, JsValue> {
    let required: Vec<(String, Date)> = js_wire(&required, "required")?;
    let projections: Vec<ProjectedFixing> = js_wire(&projections, "projections")?;
    finstack_quant_cashflows::fixings::materialize_fixings(market.inner(), &required, &projections)
        .map(JsMarketContext::from_inner)
        .map_err(to_js_err)
}
