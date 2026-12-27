//! WASM bindings for TWRR / MWRR return linking.

use crate::utils::input::{from_js_json, js_string_seq};
use crate::utils::{parse_iso_dates, to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Compute a Modified-Dietz TWRR sub-period return from period JSON.
/// @param periodJson - `TwrrPeriod` JSON: ISO `start` and `end` dates, `beginning_market_value`, `ending_market_value` and optional `cashflows: [{ date, amount }]` (omitted means no flows); a positive `amount` is a contribution into the portfolio, and each flow, dated within `(start, end]`, is weighted by the calendar days from its date to `end` over the days of the period. Unknown keys are rejected.
///
/// # Errors
///
/// Throws a JavaScript exception if `periodJson` is malformed, has unknown
/// keys, or the return is undefined (non-positive adjusted denominator,
/// out-of-range cashflow weight, non-finite inputs), below `-1`, an exact
/// loss with nonzero closing value, a partial loss rounding to `-1`, or a
/// nonzero result outside the finite nonzero binary64 range.
/// @returns Sub-period time-weighted return as a decimal.
#[wasm_bindgen(js_name = twrrModifiedDietz)]
pub fn twrr_modified_dietz(
    #[wasm_bindgen(
        js_name = "periodJson",
        unchecked_param_type = "generated.portfolio.TwrrPeriod | string"
    )]
    period_json: JsValue,
) -> Result<f64, JsValue> {
    let period: finstack_quant_portfolio::performance::TwrrPeriod =
        from_js_json(&period_json, "periodJson")?;
    finstack_quant_portfolio::performance::twrr_modified_dietz(&period).map_err(to_js_err)
}

/// Geometrically link TWRR sub-period returns over a contiguous valuation-date grid.
/// @param returns - Nonempty numeric sub-period return-series JSON (`r > -1`, with exact `-1` admitted only in the final period).
/// @param valuationDates - Strictly increasing ISO-8601 boundary dates (`valuationDates.length === returns.length + 1`). Annualised ACT/365F return is populated only from the first calendar anniversary (`start.add_months(12)`).
///
/// # Errors
///
/// Throws a JavaScript exception if `returns` or `valuationDates` is malformed,
/// `returns` is empty, `valuationDates` has the wrong length or is not strictly
/// increasing, any return is invalid or non-final `-1`, or compounded/annualised
/// growth overflows or a nonzero annualised return underflows to zero.
/// @returns Linked time-weighted return object (`LinkedReturn`), including optional `annualised` rate and `terminal_loss` status.
/// Only an exact final loss sets `terminal_loss`. A cumulative or annualised
/// return of `-1` can also result from rounding positive remaining wealth.
#[wasm_bindgen(js_name = twrrLinked, unchecked_return_type = "LinkedReturn")]
pub fn twrr_linked(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | string")] returns: JsValue,
    #[wasm_bindgen(js_name = "valuationDates", unchecked_param_type = "string[]")]
    valuation_dates: JsValue,
) -> Result<JsValue, JsValue> {
    let dates = parse_iso_dates(&js_string_seq(&valuation_dates, "valuationDates")?)?;
    let returns: Vec<f64> = from_js_json(&returns, "returns")?;
    let result =
        finstack_quant_portfolio::performance::twrr_linked(&returns, &dates).map_err(to_js_err)?;
    to_js_value(&result)
}

/// Compute money-weighted return via XIRR from dated cashflow JSON.
///
/// Binds Rust `mwr_xirr`. Returns the annualized decimal return under
/// Act/365F, finite and greater than -1: the unique root, or the root closest
/// to zero (smallest absolute rate) when the flows have several.
///
/// # Arguments
///
/// * `cashflows_json` - JSON array of `{ date, amount }` flows from the
///   investor's cash account (contributions negative, distributions and
///   terminal value positive). Dates are sorted and equal-date amounts netted;
///   remaining nonzero flows need both signs and may change sign any number of
///   times.
///
/// # Errors
///
/// Throws a JavaScript exception if `cashflowsJson` is malformed, contains an
/// invalid date or insufficient net cash flows, the nonzero net flows have one
/// sign only, no rate solves them, or no sufficiently accurate finite return
/// greater than -1 can be found.
/// @param cashflowsJson - JSON array of `{ date, amount }` flows from the investor's cash account (contributions negative, distributions and terminal value positive). Dates are sorted and equal-date amounts netted; remaining nonzero flows need both signs and may change sign any number of times.
/// @returns Annualized money-weighted return as a decimal.
#[wasm_bindgen(js_name = mwrXirr)]
pub fn mwr_xirr(
    #[wasm_bindgen(
        js_name = "cashflowsJson",
        unchecked_param_type = "generated.portfolio.DatedCashflow[] | string"
    )]
    cashflows_json: JsValue,
) -> Result<f64, JsValue> {
    let cashflows: Vec<finstack_quant_portfolio::performance::DatedCashflow> =
        from_js_json(&cashflows_json, "cashflowsJson")?;
    finstack_quant_portfolio::performance::mwr_xirr(&cashflows).map_err(to_js_err)
}

/// Compute the investors' money-weighted return (XIRR) of one period written from the portfolio's books.
///
/// Binds Rust `mwr_xirr_from_period`. Takes the same period as
/// `twrrModifiedDietz`: the beginning market value is paid in at `start`, each
/// flow is paid in (positive `amount`, a contribution) or taken out on its
/// date, and the ending market value is taken out at `end`. The signs are
/// flipped inside, so the flows keep the Dietz convention.
/// @param periodJson - `TwrrPeriod` JSON: ISO `start` and `end` dates, `beginning_market_value`, `ending_market_value` and optional `cashflows: [{ date, amount }]` dated within `(start, end]`, positive for a contribution into the portfolio.
/// @returns Annualized money-weighted return as a decimal greater than -1, on Act/365F; the root closest to zero when the flows have several.
/// @throws Error if `periodJson` is malformed, `end` is not after `start`, a flow lies outside `(start, end]`, or no rate solves the investor flows.
/// @example
/// ```typescript
/// import { portfolio } from "finstack-quant-wasm";
/// const rate = portfolio.mwrXirrFromPeriod({
///   start: "2023-01-01", end: "2024-01-01",
///   beginning_market_value: 100, ending_market_value: 110,
/// });
/// console.log(rate.toFixed(6)); // "0.100000"
/// ```
#[wasm_bindgen(js_name = mwrXirrFromPeriod)]
pub fn mwr_xirr_from_period(
    #[wasm_bindgen(
        js_name = "periodJson",
        unchecked_param_type = "generated.portfolio.TwrrPeriod | string"
    )]
    period_json: JsValue,
) -> Result<f64, JsValue> {
    let period: finstack_quant_portfolio::performance::TwrrPeriod =
        from_js_json(&period_json, "periodJson")?;
    finstack_quant_portfolio::performance::mwr_xirr_from_period(&period).map_err(to_js_err)
}
