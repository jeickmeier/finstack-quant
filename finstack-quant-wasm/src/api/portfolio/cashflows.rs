//! WASM bindings for the portfolio cashflow ladder.

use super::JsPortfolio;
use crate::utils::input::{from_js_json, invalid_type, js_opt_bool, js_string, json_text};

use crate::api::core::market_context::JsMarketContext;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_portfolio::cashflows::PortfolioCashflows;
use wasm_bindgen::prelude::*;

/// Aggregate the full classified cashflow ladder using reusable portfolio and market handles.
/// @param portfolio - Built portfolio object whose positions and weights are used by the calculation.
/// @param market - Constructed `core.MarketContext` handle supplying curves, quotes, and FX data.
/// @param allowPartial - Optional; when omitted or `undefined`, uses the Rust
///   `CashflowAggregationOptions` default, `false` (fail closed if any
///   position fails schedule construction). Pass `true` to keep a partial
///   ladder with issues on the result.
///
/// # Errors
///
/// Throws a JavaScript exception if any position
/// fails schedule construction while `allowPartial` is not `true`, monetary
/// cash-flow aggregation overflows, or the aggregate cannot be converted to
/// a JavaScript value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = aggregateFullCashflows, unchecked_return_type = "PortfolioCashflows")]
pub fn aggregate_full_cashflows(
    portfolio: &JsPortfolio,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "allowPartial", unchecked_optional_param_type = "boolean")]
    allow_partial: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let allow_partial = js_opt_bool(allow_partial.as_ref(), "allowPartial")?;
    let mut options = finstack_quant_portfolio::cashflows::CashflowAggregationOptions::default();
    if let Some(allow_partial) = allow_partial {
        options.allow_partial = allow_partial;
    }
    let cashflows = finstack_quant_portfolio::cashflows::aggregate_full_cashflows(
        &portfolio.inner,
        market.inner(),
        &options,
    )
    .map_err(to_js_err)?;
    to_js_value(&cashflows)
}

/// Net same-currency cashflow amounts per date from an aggregated report.
///
/// Mirrors Python `PortfolioCashflows.net_in_currency_by_date`.
/// @param cashflows - `PortfolioCashflows` object from `aggregateFullCashflows`.
/// @param currency - ISO-4217 code selecting which per-date currency bucket to net.
/// @returns `[isoDate, netAmount]` pairs in report date order; dates with no flows in `currency` are omitted.
///
/// # Errors
///
/// Throws a TypeError if the report is not an object and an error with kind
/// `validation` if the report, currency or monetary total is invalid.
#[wasm_bindgen(js_name = netInCurrencyByDate, unchecked_return_type = "[string, number][]")]
pub fn net_in_currency_by_date(
    #[wasm_bindgen(unchecked_param_type = "PortfolioCashflows")] cashflows: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
) -> Result<JsValue, JsValue> {
    if !cashflows.is_object() || js_sys::Array::is_array(&cashflows) {
        return Err(invalid_type(
            "cashflows",
            "expected a PortfolioCashflows object",
        ));
    }
    let cashflows: PortfolioCashflows = from_js_json(&cashflows, "cashflows")?;
    let currency = js_string(&currency, "currency")?
        .parse()
        .map_err(to_js_err)?;
    let rows = cashflows
        .net_in_currency_by_date(currency)
        .map_err(to_js_err)?;
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(date, amount)| (date.to_string(), amount))
        .collect();
    to_js_value(&rows)
}

/// Net same-currency cashflow amounts per date from cashflow-ladder JSON.
/// @param cashflowsJson - Full report or bare `{date: {ccy: {kind: money}}}` ladder as JSON text.
/// @param currency - ISO-4217 code selecting which per-date currency bucket to net.
/// @returns `[isoDate, netAmount]` pairs sorted by date, omitting dates with no flows in `currency`.
/// @throws TypeError for non-string inputs and an error with kind `validation` for malformed JSON, invalid money or currency, or a non-finite total.
#[wasm_bindgen(js_name = netInCurrencyByDateJson, unchecked_return_type = "[string, number][]")]
pub fn net_in_currency_by_date_json(
    #[wasm_bindgen(js_name = "cashflowsJson", unchecked_param_type = "string")]
    cashflows_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
) -> Result<JsValue, JsValue> {
    let rows = finstack_quant_portfolio::cashflows::net_in_currency_by_date_json(
        &js_string(&cashflows_json, "cashflowsJson")?,
        &js_string(&currency, "currency")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&rows)
}

/// Collapse a multi-currency cashflow ladder into the base currency per date and kind.
///
/// Free-function twin of Python `PortfolioCashflows.collapse_to_base_by_date_kind_json`
/// (Rust `PortfolioCashflows::collapse_to_base_by_date_kind`): each flow is
/// converted at the CIP forward `F(T) = S × DF_from(T) / DF_base(T)` from the
/// `asOf` spot.
/// @param cashflowsJson - `PortfolioCashflows` from `aggregateFullCashflows` (object or JSON).
/// @param market - `core.MarketContext` handle supplying the FX matrix and discount curves.
/// @param baseCurrency - ISO-4217 reporting currency.
/// @param asOf - ISO-8601 valuation date for spot FX and the start of each discount interval.
/// @param discountCurves - Optional `{ currency: curveId }` map; a missing entry uses the ISO code as the curve id.
/// @returns Nested `{ isoDate: { kind: Money } }` ladder in the base currency.
///
/// # Errors
///
/// Throws if an input is malformed, an FX rate or discount factor needed for a
/// conversion is missing or invalid, or monetary aggregation fails.
#[wasm_bindgen(js_name = collapseToBaseByDateKind, unchecked_return_type = "Record<string, Record<string, MoneyValue>>")]
pub fn collapse_to_base_by_date_kind(
    #[wasm_bindgen(
        js_name = "cashflowsJson",
        unchecked_param_type = "PortfolioCashflows | string"
    )]
    cashflows_json: JsValue,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "baseCurrency", unchecked_param_type = "string")]
    base_currency: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(
        js_name = "discountCurves",
        unchecked_optional_param_type = "Record<string, string> | null"
    )]
    discount_curves: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let cashflows: finstack_quant_portfolio::cashflows::PortfolioCashflows =
        serde_json::from_str(&json_text(&cashflows_json, "cashflowsJson")?).map_err(to_js_err)?;
    let base_currency: finstack_quant_core::currency::Currency =
        js_string(&base_currency, "baseCurrency")?
            .parse()
            .map_err(to_js_err)?;
    let as_of = crate::utils::parse_iso_date(&js_string(&as_of, "asOf")?)?;
    let discount_curves: Option<
        std::collections::HashMap<
            finstack_quant_core::currency::Currency,
            finstack_quant_core::types::CurveId,
        >,
    > = match discount_curves.as_ref() {
        Some(value) if !value.is_undefined() && !value.is_null() => {
            Some(crate::utils::input::from_js_json(value, "discountCurves")?)
        }
        _ => None,
    };
    let collapsed = cashflows
        .collapse_to_base_by_date_kind(
            market.inner(),
            base_currency,
            as_of,
            discount_curves.as_ref(),
        )
        .map_err(to_js_err)?;
    to_js_value(&collapsed)
}
