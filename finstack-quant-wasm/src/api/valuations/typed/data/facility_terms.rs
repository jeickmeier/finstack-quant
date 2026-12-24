//! Asset-backed facility projection and amortization-event helpers.

use crate::utils::input::{from_js_json, js_f64};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::{
    AmortizationEvent, FacilityProjection,
};
use wasm_bindgen::prelude::*;

/// Compute lender cashflows of an asset-backed facility projection.
/// @param projection - Facility projection object or JSON text containing the projected payments, fees and draws.
/// @returns Dated signed lender cashflows as ISO date and Money wire value pairs.
/// @throws Error - Throws with kind `validation` for malformed projection data or when the signed cashflows cannot be combined.
#[wasm_bindgen(js_name = facilityProjectionLenderCashflows, unchecked_return_type = "[string, MoneyValue][]")]
pub fn facility_projection_lender_cashflows(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.FacilityProjection | string")]
    projection: JsValue,
) -> Result<JsValue, JsValue> {
    let projection: FacilityProjection = from_js_json(&projection, "projection")?;
    let cashflows: Vec<_> = projection
        .lender_cashflows()
        .map_err(to_js_err)?
        .into_iter()
        .map(|(date, money)| (date.to_string(), money))
        .collect();
    to_js_value(&cashflows)
}

/// Total every amount column of an asset-backed facility projection.
///
/// Free-function twin of Python `FacilityProjection.totals` (Rust `FacilityProjection::totals`).
/// @param projection - Facility projection object or JSON text containing the projected payments, fees and draws.
/// @returns `TableEnvelope` with one row and columns `interest`, `principal`, `commitment_fee`, `draw`, `lender_total` and `residual`: undiscounted sums in the facility currency.
/// @throws Error - Throws with kind `validation` for malformed projection data or mixed currencies, or kind `computation` for a total that is not finite.
#[wasm_bindgen(js_name = facilityProjectionTotals, unchecked_return_type = "TableEnvelope")]
pub fn facility_projection_totals(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.FacilityProjection | string")]
    projection: JsValue,
) -> Result<JsValue, JsValue> {
    let projection: FacilityProjection = from_js_json(&projection, "projection")?;
    crate::utils::to_js_table_numeric(&projection.totals().map_err(to_js_err)?)
}

// ---------------------------------------------------------------------------
// Asset-backed facility terms
// ---------------------------------------------------------------------------

/// Validate an amortization event and return its plain object.
fn amortization_event(event: AmortizationEvent) -> Result<JsValue, JsValue> {
    event.validate().map_err(to_js_err)?;
    to_js_value(&event)
}

/// `AmortizationEvent::Date`: revolving stops on a scheduled date.
/// @param date - Date revolving stops, as an ISO-8601 string.
/// @returns The `AmortizationEvent` plain object.
/// @throws Error - Throws with kind `validation` if `date` is malformed, and kind `invalid_type` if it is not a string.
#[wasm_bindgen(js_name = amortizationEventDate, unchecked_return_type = "generated.valuations.AmortizationEvent")]
pub fn amortization_event_date(
    #[wasm_bindgen(unchecked_param_type = "string")] date: JsValue,
) -> Result<JsValue, JsValue> {
    amortization_event(AmortizationEvent::Date {
        date: js_date(&date, "date")?,
    })
}

/// `AmortizationEvent::CumulativeLoss`: revolving stops when losses pass a limit.
/// @param maxCumulativeLoss - Cumulative net loss limit as a decimal fraction of the original pool balance (`0.05` = 5%).
/// @returns The `AmortizationEvent` plain object.
/// @throws Error - Throws with kind `validation` if the limit is outside `(0, 1]`, and kind `invalid_type` if it is not a number.
#[wasm_bindgen(js_name = amortizationEventCumulativeLoss, unchecked_return_type = "generated.valuations.AmortizationEvent")]
pub fn amortization_event_cumulative_loss(
    #[wasm_bindgen(js_name = "maxCumulativeLoss", unchecked_param_type = "number")]
    max_cumulative_loss: JsValue,
) -> Result<JsValue, JsValue> {
    amortization_event(AmortizationEvent::CumulativeLoss {
        max_cumulative_loss: js_f64(&max_cumulative_loss, "maxCumulativeLoss")?,
    })
}

/// `AmortizationEvent::ExcessSpread`: revolving stops when excess spread falls below a floor.
/// @param minExcessSpread3m - Minimum three-month average annualized excess spread as a decimal (`0.01` = 1%).
/// @returns The `AmortizationEvent` plain object.
/// @throws Error - Throws with kind `validation` if the floor is not finite, and kind `invalid_type` if it is not a number.
#[wasm_bindgen(js_name = amortizationEventExcessSpread, unchecked_return_type = "generated.valuations.AmortizationEvent")]
pub fn amortization_event_excess_spread(
    #[wasm_bindgen(js_name = "minExcessSpread3m", unchecked_param_type = "number")]
    min_excess_spread_3m: JsValue,
) -> Result<JsValue, JsValue> {
    amortization_event(AmortizationEvent::ExcessSpread {
        min_excess_spread_3m: js_f64(&min_excess_spread_3m, "minExcessSpread3m")?,
    })
}
