//! Cashflow envelope export and aggregation WASM implementations.

use crate::api::core::market_context::load_market;
use crate::utils::input::{js_string, json_text};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::pricer::parse_boxed_instrument_from_json;
use wasm_bindgen::prelude::*;

/// Per-flow cashflow envelope for an instrument, as a plain object.
///
/// Returns the Rust `InstrumentCashflowEnvelope` as a structured value.
/// Tracked events include `opening` with pre-event Money and coverage dates.
/// A principal instruction carries exact signed Money in `principal_delta`
/// and its economic date in `principal_date`, including zero movements.
/// Each source row preserves its signed Money in `native_amount` and its
/// optional attributed Money in `native_pv`. When principal is tracked,
/// `closing_outstanding` gives the full closing balance on the principal
/// date or, for other rows, the covered payment date.
/// Hazard-rate export rejects bonds with call, put, or
/// return-floor rights because static rows cannot represent
/// exercise-contingent value.
/// @param instrumentJson - Required `finstack_quant.instrument/1` envelope.
/// @param marketJson - Canonical market-context JSON supplying curves, quotes, and FX data.
/// @param asOf - ISO-8601 valuation date used to resolve date-dependent market data.
/// @param model - Must be `"discounting"` or `"hazard_rate"`; `"default"` is not accepted.
/// @returns `InstrumentCashflowEnvelope` with one row per flow and the total PV.
/// @throws Error - Throws with kind `invalid_type` if an argument has the wrong JS type, kind `validation` if the instrument or market payload or `asOf` is invalid, `model` is unsupported or incompatible, a bond with embedded exercise rights is requested under a static cashflow model, or currencies mix, kind `not_found` if required curves are missing, or kind `computation` if canonical pricing fails.
#[wasm_bindgen(js_name = instrumentCashflows, unchecked_return_type = "generated.valuations.InstrumentCashflowEnvelope")]
pub fn instrument_cashflows(
    #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "JsonInput")] instrument_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] model: JsValue,
) -> Result<JsValue, JsValue> {
    let instrument_json: &str = &json_text(&instrument_json, "instrumentJson")?;
    let as_of: &str = &js_string(&as_of, "asOf")?;
    let model: &str = &js_string(&model, "model")?;
    // Parse the instrument before the market so instrument errors surface first.
    let instrument =
        parse_boxed_instrument_from_json(instrument_json, None, None).map_err(to_js_err)?;
    let market = load_market(&market_json, "marketJson")?;
    cashflows_prepared(&instrument, &market, as_of, model)
}

/// Bucket model-priced native cash and default recovery by period and currency.
///
/// @param envelope - Instrument cashflow envelope returned by the selected pricer, as an object or JSON.
/// @param periods - Contiguous Gregorian or fiscal reporting plan of 1 to 100,000 half-open periods. Payments use their cash date and recovery uses its interval end date.
/// @returns The plan and sparse ordered native-currency Money totals before FX conversion and scenario price shocks.
/// @throws Error - Throws a validation error if the envelope or period grid is malformed, the plan has a gap or invalid bounds, or a total is out of range.
#[wasm_bindgen(js_name = nativePvByPeriod, unchecked_return_type = "generated.cashflows.PeriodAggregation")]
pub fn native_pv_by_period(
    #[wasm_bindgen(
        unchecked_param_type = "generated.valuations.InstrumentCashflowEnvelope | string"
    )]
    envelope: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.core.PeriodPlan")] periods: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope: finstack_quant_valuations::instruments::cashflow_export::InstrumentCashflowEnvelope =
        crate::utils::input::from_js_json(&envelope, "envelope")?;
    let periods =
        crate::utils::wire::js_wire::<finstack_quant_core::dates::PeriodPlan>(&periods, "periods")?;
    to_js_value(&envelope.native_pv_by_period(&periods).map_err(to_js_err)?)
}

/// Total cash of the selected kinds paid after `start` and up to and including `end`.
///
/// Free-function twin of Python `InstrumentCashflowEnvelope.cash_amount` (Rust
/// `InstrumentCashflowEnvelope::cash_amount`). Amounts are the rows' signed, undiscounted
/// `native_amount` from the holder's perspective, before FX and scenario price shocks; model recovery never counts.
/// @param envelope - `InstrumentCashflowEnvelope` returned by `instrumentCashflows`, as an object or JSON.
/// @param kinds - Cashflow kind labels to add, at least one, e.g. `["commitment_fee", "facility_fee"]`.
/// @param start - ISO-8601 exclusive start of the payment window.
/// @param end - ISO-8601 inclusive end of the payment window, after `start`.
/// @returns `Money` total in the selected flows' currency, or zero in the envelope's currency when no flow is selected.
/// @throws Error - Throws a `validation` error if the envelope is malformed, `kinds` is empty or holds an unknown label, `end` is not after `start`, or the selected flows mix currencies.
#[wasm_bindgen(js_name = cashAmount, unchecked_return_type = "Money")]
pub fn cash_amount(
    #[wasm_bindgen(
        unchecked_param_type = "generated.valuations.InstrumentCashflowEnvelope | string"
    )]
    envelope: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] kinds: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] end: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope: finstack_quant_valuations::instruments::cashflow_export::InstrumentCashflowEnvelope =
        crate::utils::input::from_js_json(&envelope, "envelope")?;
    let kinds = crate::utils::input::js_string_seq(&kinds, "kinds")?
        .iter()
        .map(|kind| kind.parse::<finstack_quant_core::cashflow::CFKind>())
        .collect::<finstack_quant_core::Result<Vec<_>>>()
        .map_err(to_js_err)?;
    let total = envelope
        .cash_amount(
            &kinds,
            crate::utils::wire::js_date(&start, "start")?,
            crate::utils::wire::js_date(&end, "end")?,
        )
        .map_err(to_js_err)?;
    to_js_value(&total)
}

/// Sum a cashflow envelope's flows by kind and row currency.
///
/// Free-function twin of Python `InstrumentCashflowEnvelope.totals_by_kind` (Rust
/// `InstrumentCashflowEnvelope::totals_by_kind`). `amount` adds the signed, undiscounted
/// row amounts in the row currency; `pv` adds the row PVs in the reporting currency.
/// Model recovery is not a flow and is not included.
/// @param envelope - `InstrumentCashflowEnvelope` returned by `instrumentCashflows`, as an object or JSON.
/// @returns `TableEnvelope` with columns `kind`, `currency`, `amount`, `pv` and `count`, one row per kind and row currency in first-appearance order.
/// @throws Error - Throws a `validation` error if `envelope` is malformed, or an internal error if a total is not finite.
#[wasm_bindgen(js_name = totalsByKind, unchecked_return_type = "TableEnvelope")]
pub fn totals_by_kind(
    #[wasm_bindgen(
        unchecked_param_type = "generated.valuations.InstrumentCashflowEnvelope | string"
    )]
    envelope: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope: finstack_quant_valuations::instruments::cashflow_export::InstrumentCashflowEnvelope =
        crate::utils::input::from_js_json(&envelope, "envelope")?;
    crate::utils::to_js_table_numeric(&envelope.totals_by_kind().map_err(to_js_err)?)
}

/// Calendar-year ladders of a cashflow envelope, one per row currency.
///
/// Free-function twin of Python `InstrumentCashflowEnvelope.calendar_year_ladder_by_currency`
/// (Rust `InstrumentCashflowEnvelope::calendar_year_ladder_by_currency`). Currencies never mix;
/// each ladder reads `native_pv`, the row-currency PV before FX conversion and any scenario price shock.
/// @param envelope - `InstrumentCashflowEnvelope` returned by `instrumentCashflows`, as an object or JSON.
/// @returns One `CurrencyLadder` per row currency, in first-appearance order of `flows`; rows ascend by year.
/// @throws Error - Throws a `validation` error if `envelope` is malformed or an amount or native PV is non-finite.
#[wasm_bindgen(js_name = calendarYearLadderByCurrency, unchecked_return_type = "CurrencyLadder[]")]
pub fn calendar_year_ladder_by_currency(
    #[wasm_bindgen(
        unchecked_param_type = "generated.valuations.InstrumentCashflowEnvelope | string"
    )]
    envelope: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope: finstack_quant_valuations::instruments::cashflow_export::InstrumentCashflowEnvelope =
        crate::utils::input::from_js_json(&envelope, "envelope")?;
    to_js_value(
        &envelope
            .calendar_year_ladder_by_currency()
            .map_err(to_js_err)?,
    )
}

pub(super) fn cashflows_prepared(
    instrument: &finstack_quant_valuations::pricer::ParsedInstrument,
    market: &MarketContext,
    as_of: &str,
    model: &str,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &finstack_quant_valuations::instruments::cashflow_export::instrument_cashflows_validated(
            instrument.lifecycle(),
            market,
            as_of,
            model,
        )
        .map_err(to_js_err)?,
    )
}
