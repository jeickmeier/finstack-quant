//! Materialization of projected fixings across a market roll.

use super::schedule::schedules_arg;
use crate::api::core::market_context::JsMarketContext;
use crate::utils::to_js_err;
use crate::utils::wire::js_date;
use wasm_bindgen::prelude::*;

/// Materialize the reset observations crossed by a realized-forward market roll.
///
/// A projected observation enters the market when its scheduled benchmark
/// publication crosses the selected cutoffs. Each index uses its own release
/// lag and calendar. Existing exact-date observations take precedence.
///
/// @param market - `MarketContext` handle of the pre-roll market; it is not modified.
/// @param schedules - Schedules projected on `market` at `oldDate`: `CashFlowSchedule` handles, canonical JSON strings or plain objects.
/// @param oldDate - ISO-8601 date of the opening cutoff. Its published-fixing markers identify the indices already released that day.
/// @param newDate - ISO-8601 closing date on or after oldDate. The roll carries each benchmark's pre-release or post-release phase to this date.
/// @returns A new `MarketContext` handle with the crossed fixings materialized; release it with free().
/// @throws If the window runs backward, a fixing-series identifier is malformed, a crossed projection is unavailable or non-finite, or two schedules project the same index and date differently (kind `validation`).
#[wasm_bindgen(js_name = materializeFixings)]
pub fn materialize_fixings(
    market: &JsMarketContext,
    #[wasm_bindgen(unchecked_param_type = "readonly (CashFlowSchedule | JsonInput)[]")]
    schedules: JsValue,
    #[wasm_bindgen(js_name = "oldDate", unchecked_param_type = "string")] old_date: JsValue,
    #[wasm_bindgen(js_name = "newDate", unchecked_param_type = "string")] new_date: JsValue,
) -> Result<JsMarketContext, JsValue> {
    let schedules = schedules_arg(&schedules, "schedules")?;
    finstack_quant_cashflows::fixings::materialize_fixings(
        market.inner(),
        schedules
            .iter()
            .flat_map(|schedule| &schedule.get_meta().projected_fixings),
        js_date(&old_date, "oldDate")?,
        js_date(&new_date, "newDate")?,
    )
    .map(JsMarketContext::from_inner)
    .map_err(to_js_err)
}
