//! Prepayment and default rate-conversion WASM entry points.

use crate::utils::input::{js_f64, js_uint};
use crate::utils::to_js_err;
use wasm_bindgen::prelude::*;

/// Convert annual conditional prepayment or default mortality to monthly mortality.
///
/// Uses `monthly = 1 - (1 - annual)^(1/12)` with twelve monthly periods.
///
/// @param annual - Finite annual mortality as a decimal in `[0, 1]` (CPR or CDR); no calendar day-count adjustment applies.
/// @returns Monthly mortality as a decimal; zero and one map to themselves.
/// @throws If `annual` is not a number (kind `invalid_type`), is non-finite, or lies outside `[0, 1]` (kind `validation`).
/// A `computation` error means the positive monthly rate is too small to represent.
#[wasm_bindgen(js_name = annualToMonthly)]
pub fn annual_to_monthly(
    #[wasm_bindgen(unchecked_param_type = "number")] annual: JsValue,
) -> Result<f64, JsValue> {
    let annual = js_f64(&annual, "annual")?;
    finstack_quant_cashflows::builder::annual_to_monthly(annual).map_err(to_js_err)
}

/// Convert monthly conditional prepayment or default mortality to annual mortality.
///
/// Uses `annual = 1 - (1 - monthly)^12` with twelve monthly periods.
///
/// @param monthly - Finite monthly mortality as a decimal in `[0, 1]` (SMM or MDR); no calendar day-count adjustment applies.
/// @returns Annual mortality as a decimal; zero and one map to themselves.
/// @throws If `monthly` is not a number (kind `invalid_type`), is non-finite, or lies outside `[0, 1]` (kind `validation`).
#[wasm_bindgen(js_name = monthlyToAnnual)]
pub fn monthly_to_annual(
    #[wasm_bindgen(unchecked_param_type = "number")] monthly: JsValue,
) -> Result<f64, JsValue> {
    let monthly = js_f64(&monthly, "monthly")?;
    finstack_quant_cashflows::builder::monthly_to_annual(monthly).map_err(to_js_err)
}

/// Convert an ABS speed to the single-month mortality for a seasoning month.
///
/// Mirrors Rust `abs_to_smm`: the ABS convention (auto-loan and consumer
/// ABS) prepays a constant share of the original loan count each month, so
/// `SMM_t = speed / (1 − speed · (t − 1))`. From the first month that
/// depletes the benchmark loan count, SMM remains at one.
///
/// @param speed - Monthly prepayment as a decimal fraction of the original loan count (`0.015` = 1.5% ABS), in `[0, 1]`.
/// @param month - Applied loan month from origination (positive 32-bit unsigned integer).
/// @returns Single-month mortality as a decimal in `[0, 1]`.
/// @throws If the month is zero or speed is non-finite or outside `[0, 1]` (kind `validation`), or `month` is not a non-negative integer (kind `invalid_type`).
#[wasm_bindgen(js_name = absToSmm)]
pub fn abs_to_smm(
    #[wasm_bindgen(unchecked_param_type = "number")] speed: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] month: JsValue,
) -> Result<f64, JsValue> {
    let speed = js_f64(&speed, "speed")?;
    let month: u32 = js_uint(&month, "month")?;
    finstack_quant_cashflows::builder::abs_to_smm(speed, month).map_err(to_js_err)
}
