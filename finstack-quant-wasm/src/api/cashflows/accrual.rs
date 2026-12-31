//! Settlement quotations for original cash coupons.

use super::schedule::JsCashFlowSchedule;
use crate::utils::wire::{js_date, js_parse, js_wire};
use crate::utils::{parse_iso_date, to_js_err, to_js_value};
use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest as rust_accrued_interest};
use finstack_quant_core::dates::Date;
use wasm_bindgen::prelude::*;

fn dates(values: &JsValue) -> Result<Vec<Option<Date>>, JsValue> {
    js_wire::<Vec<Option<String>>>(values, "firstExDates")?
        .iter()
        .map(|date| date.as_deref().map(parse_iso_date).transpose())
        .collect()
}

/// Quote accrued interest on original cash coupons, excluding PIK, fees and principal.
///
/// @param schedule - Complete original cashflow schedule.
/// @param asOf - ISO-8601 settlement date. Each coupon resets on its payment date.
/// @param currency - ISO-4217 code required for all cash coupons and the result.
/// @param firstExDates - One inclusive ISO first-ex date or null per cash coupon in schedule order. Pass [] to retain every coupon until payment.
/// @returns Signed quotation in the requested currency, including zero for no cash coupons.
/// @throws If a date or currency is invalid, original coupons are incomplete, currencies disagree, entitlement dates do not match the cash coupons or the result is unrepresentable.
#[wasm_bindgen(js_name = accruedInterest, unchecked_return_type = "MoneyValue")]
pub fn accrued_interest(
    schedule: &JsCashFlowSchedule,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.core.Currency")] currency: JsValue,
    #[wasm_bindgen(
        js_name = "firstExDates",
        unchecked_param_type = "(generated.core.DateWire | null)[]"
    )]
    first_ex_dates: JsValue,
) -> Result<JsValue, JsValue> {
    let accrued = rust_accrued_interest(
        &schedule.inner,
        js_date(&as_of, "asOf")?,
        js_parse(&currency, "currency")?,
        &dates(&first_ex_dates)?,
    )
    .map_err(to_js_err)?;
    to_js_value(&accrued)
}

/// Freeze the original cash coupons for repeated settlement quotations.
///
/// @example
/// ```typescript
/// import init, { cashflows } from "finstack-quant-wasm";
/// await init();
/// const terms = {
///   rate: "0.05",
///   coupon_type: "cash",
///   schedule: {
///     stub: "short_front", grid: "natural", adjust_accrual_dates: false,
///     frequency: { count: 6, unit: "months" },
///     day_count: "30_360",
///     business_day_convention: "modified_following",
///     calendar_id: "weekends_only",
///   },
/// } as const;
/// const schedule = cashflows.CashFlowSchedule.builder()
///   .principal({ amount: "1000000", currency: "USD" }, "2025-01-15", "2025-01-15", "2027-01-15")
///   .principalExchange("initial_and_final")
///   .amortization("none")
///   .fixedCf(terms)
///   .build();
/// const index = cashflows.AccrualIndex.build(schedule, "USD", []);
/// console.log(index.getAccrued("2025-04-15").amount);
/// index.free();
/// schedule.free();
/// ```
#[wasm_bindgen(js_name = AccrualIndex)]
pub struct JsAccrualIndex {
    inner: AccrualIndex,
}

#[wasm_bindgen(js_class = AccrualIndex)]
impl JsAccrualIndex {
    /// Build reusable accrual state for a schedule.
    ///
    /// @param schedule - `CashFlowSchedule` handle with coupon, PIK and notional flows.
    /// @param currency - ISO-4217 code required for every cash coupon and the result.
    /// @param firstExDates - One inclusive ISO first-ex date or null per cash coupon in order. Pass [] for cum treatment throughout.
    /// @returns A reusable quotation index. Release it with free().
    /// @throws If the currency or original coupon terms are invalid or the supplied entitlement dates do not match the cash coupons.
    #[wasm_bindgen]
    pub fn build(
        schedule: &JsCashFlowSchedule,
        #[wasm_bindgen(unchecked_param_type = "generated.core.Currency")] currency: JsValue,
        #[wasm_bindgen(
            js_name = "firstExDates",
            unchecked_param_type = "(generated.core.DateWire | null)[]"
        )]
        first_ex_dates: JsValue,
    ) -> Result<JsAccrualIndex, JsValue> {
        Ok(JsAccrualIndex {
            inner: AccrualIndex::build(
                &schedule.inner,
                js_parse(&currency, "currency")?,
                &dates(&first_ex_dates)?,
            )
            .map_err(to_js_err)?,
        })
    }

    /// Currency of the accrued interest returned by `getAccrued`.
    ///
    /// @returns ISO-4217 currency selected when building the index.
    /// @throws If the currency cannot be serialized.
    #[wasm_bindgen(js_name = getCurrency, unchecked_return_type = "generated.core.Currency")]
    pub fn get_currency(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.get_currency())
    }

    /// Accrued interest as of a date.
    ///
    /// @param asOf - ISO-8601 accrual snapshot date.
    /// @returns Signed settlement quotation in the selected currency.
    /// @throws If `asOf` is not an ISO-8601 string (kind `invalid_type` or `validation`), a day-count calculation fails, or the amount cannot be represented (kind `validation`).
    #[wasm_bindgen(js_name = getAccrued, unchecked_return_type = "MoneyValue")]
    pub fn get_accrued(
        &self,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let accrued = self
            .inner
            .get_accrued(js_date(&as_of, "asOf")?)
            .map_err(to_js_err)?;
        to_js_value(&accrued)
    }

    /// Quote remaining cash coupons after separately booked payments.
    ///
    /// @param asOf - ISO-8601 settlement date used for accrual, detachment and payment reset.
    /// @param paidThrough - Inclusive ISO-8601 cutoff for separately booked cash payments. Coupons paid by either this date or settlement are excluded.
    /// @returns Signed quotation for remaining cash coupons in the selected currency.
    /// @throws If either date, a day-count fraction or the resulting amount is invalid.
    #[wasm_bindgen(js_name = getAccruedAfterPayments, unchecked_return_type = "MoneyValue")]
    pub fn get_accrued_after_payments(
        &self,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(js_name = "paidThrough", unchecked_param_type = "string")]
        paid_through: JsValue,
    ) -> Result<JsValue, JsValue> {
        let accrued = self
            .inner
            .get_accrued_after_payments(
                js_date(&as_of, "asOf")?,
                js_date(&paid_through, "paidThrough")?,
            )
            .map_err(to_js_err)?;
        to_js_value(&accrued)
    }
}
