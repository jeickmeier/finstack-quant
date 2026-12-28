//! Currency-preserving aggregation of dated cashflows.

use super::schedule::dated_flows_arg;
use crate::utils::input::{js_currency, js_string};
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_cashflows::aggregation::{
    PeriodAggregation, aggregate_by_period as rust_aggregate_by_period,
    calendar_year_ladder as rust_calendar_year_ladder, cash_total as rust_cash_total,
};
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::{Period, PeriodId};
use wasm_bindgen::prelude::*;

/// Sum dated amounts into reporting periods, keeping currencies separate.
///
/// @param flows - `{ date, amount }` entries: ISO-8601 date and `Money` amount of each flow. A flow falls in the period whose `[start, end)` contains its date; flows outside every period are dropped.
/// @param periods - `Period` wire objects (`{ id, start, end, is_actual }`) with Gregorian ids whose `start`/`end` are the id's canonical bounds, sorted by date and non-overlapping.
/// @returns `PeriodAggregation`: `{ periodId: { currency: Money } }`, with only periods that received a flow.
/// @throws If an argument does not match its wire type, a period has a fiscal id or non-canonical bounds, the periods are unsorted, overlapping or repeat an id, or a period total is non-finite or out of range (kind `validation`).
#[wasm_bindgen(js_name = aggregateByPeriod, unchecked_return_type = "generated.cashflows.PeriodAggregation")]
pub fn aggregate_by_period(
    #[wasm_bindgen(unchecked_param_type = "readonly DatedFlowJson[]")] flows: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly generated.core.Period[]")] periods: JsValue,
) -> Result<JsValue, JsValue> {
    let flows = dated_flows_arg(&flows, "flows")?;
    let periods = js_wire::<Vec<Period>>(&periods, "periods")?;
    to_js_value(&rust_aggregate_by_period(&flows, &periods).map_err(to_js_err)?)
}

/// Read one period's currency totals.
///
/// @param aggregation - Period-to-currency map with currency-tagged Money values; currency keys must agree with their amounts.
/// @param period - Period label, such as `"2025Q1"`.
/// @returns An independent currency map, including an empty map for a stored empty bucket, or null for a period with no flow. No FX conversion is performed.
/// @throws If aggregation has an invalid wire shape or mismatched currencies, or period is not a period label (kind `validation`), or period is not a string (kind `invalid_type`).
#[wasm_bindgen(js_name = periodAggregationGetPeriod, unchecked_return_type = "Record<string, MoneyValue> | null")]
pub fn period_aggregation_get_period(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.PeriodAggregation")]
    aggregation: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<JsValue, JsValue> {
    let aggregation = js_wire::<PeriodAggregation>(&aggregation, "aggregation")?;
    let period = parse_period(&period)?;
    to_js_value(&aggregation.get_period(period))
}

/// Read one period's total in one currency.
///
/// @param aggregation - Period-to-currency map with currency-tagged Money values; currency keys must agree with their amounts.
/// @param period - Period label, such as `"2025Q1"`.
/// @param currency - ISO-4217 currency code of the requested total; no FX conversion is performed.
/// @returns The Money value, or null when the period has no flow in the currency.
/// @throws If aggregation or currency has an invalid wire shape, currency keys disagree with amounts, or period is not a period label (kind `validation`), or period is not a string (kind `invalid_type`).
#[wasm_bindgen(js_name = periodAggregationGetAmount, unchecked_return_type = "MoneyValue | null")]
pub fn period_aggregation_get_amount(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.PeriodAggregation")]
    aggregation: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.core.Currency | Lowercase<generated.core.Currency>"
    )]
    currency: JsValue,
) -> Result<JsValue, JsValue> {
    let aggregation = js_wire::<PeriodAggregation>(&aggregation, "aggregation")?;
    let period = parse_period(&period)?;
    let currency = js_currency(&currency, "currency")?;
    to_js_value(&aggregation.get_amount(period, currency))
}

fn parse_period(period: &JsValue) -> Result<PeriodId, JsValue> {
    js_string(period, "period")?.parse().map_err(to_js_err)
}

/// Total dated cash that must all be in one currency.
///
/// @param flows - `{ date, amount }` entries: ISO-8601 date and `Money` amount of each flow. The dates have no effect on the total.
/// @param currency - ISO-4217 currency code every flow must be in; no FX conversion is applied.
/// @returns `Money` wire object: the total in `currency`, zero for no flows.
/// @throws If a flow is in another currency or the total cannot be represented (kind `validation`), or an argument does not match its wire type.
#[wasm_bindgen(js_name = cashTotal, unchecked_return_type = "MoneyValue")]
pub fn cash_total(
    #[wasm_bindgen(unchecked_param_type = "readonly DatedFlowJson[]")] flows: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.core.Currency | Lowercase<generated.core.Currency>"
    )]
    currency: JsValue,
) -> Result<JsValue, JsValue> {
    let flows = dated_flows_arg(&flows, "flows")?;
    let currency = js_currency(&currency, "currency")?;
    to_js_value(&rust_cash_total(&flows, currency).map_err(to_js_err)?)
}

/// Total cash rows by payment year and currency.
///
/// @param flows - `CashFlow` wire objects of cash kinds, in any order and currency. Past and future payment dates are both counted.
/// @returns `{ year, principal_cash, other_cash }` rows sorted by year and then currency code.
/// @throws If a row does not match its wire type or is not cash (`pik` capitalization, `defaulted_notional` write-down), or a total cannot be represented (kind `validation`).
#[wasm_bindgen(js_name = calendarYearLadder, unchecked_return_type = "CalendarYearCash[]")]
pub fn calendar_year_ladder(
    #[wasm_bindgen(unchecked_param_type = "readonly generated.cashflows.CashFlow[]")]
    flows: JsValue,
) -> Result<JsValue, JsValue> {
    let flows = js_wire::<Vec<CashFlow>>(&flows, "flows")?;
    to_js_value(&rust_calendar_year_ladder(&flows).map_err(to_js_err)?)
}
