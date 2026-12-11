//! WASM bindings for portfolio valuation.

use super::JsPortfolio;
use crate::utils::input::{js_opt_bool, js_opt_string_seq};

use crate::api::core::market_context::JsMarketContext;
use crate::utils::{to_js_err, to_js_value_with_bigints};
use finstack_quant_portfolio::metrics::{PortfolioMetrics, aggregate_metrics};
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics,
};
use wasm_bindgen::prelude::*;

/// Value a portfolio using constructed portfolio and market handles.
/// @param portfolio - Built portfolio object whose positions and weights are used by the calculation.
/// @param market - Constructed `core.MarketContext` handle supplying curves, quotes, and FX data.
/// @param strictRisk - Optional; when omitted or `undefined`, uses the Rust
///   `PortfolioValuationOptions` default, `true` (fail closed when a requested
///   risk metric fails to compute). Pass `false` to retain the admitted PV on an
///   isolated risk error. Inspect `valuation_result.metric_failure` for the
///   cause and withheld keys. Base pricing and required FX errors always abort.
/// @param metrics - Optional risk-metric ids to offer every position. Omit for
///   the standard set (PV plus `dv01`; pricer-specific metrics such as `theta`
///   or `cs01` must be listed explicitly); an empty array performs PV-only
///   valuation. Names resolve exactly as in `priceInstrument`: every id
///   `listStandardMetrics()` returns is accepted and an unknown name throws.
///   The list is a menu, not a per-position request: one list is chosen for a
///   book of mixed instrument types, so each position is asked for exactly the
///   entries its own instrument can compute (a composite position: the additive
///   entries at least one leg supports), and the rest appear on that position's
///   `inapplicable_metrics`. Narrowing covers structural inapplicability only;
///   `strictRisk` still governs a metric an instrument supports but fails to
///   compute. `priceInstrument` keeps the opposite contract and throws on a
///   metric its instrument cannot produce. Mirrors the Python `metrics=`
///   keyword.
///
/// Each position's `valuation_result` matches what `priceInstrument` returns:
/// the 64-bit Monte Carlo `seed` is a `BigInt` and path counts are plain
/// numbers, so serialize one with `valuations.valuationResultToJson`.
/// `position_values` and `by_entity` are plain objects keyed by id: JavaScript
/// enumerates integer-like ids (such as `"10"`, `"2"`) in ascending numeric
/// order before other keys, not in the Rust (and Python) insertion order; take
/// valuation order from `spec.positions` when it matters.
///
/// # Errors
///
/// Throws a JavaScript exception if a requested
/// metric name is unknown, portfolio valuation fails, strict risk calculation
/// cannot produce a requested metric, a required FX conversion is unavailable,
/// or the valuation cannot be converted to a JavaScript value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = valuePortfolio, unchecked_return_type = "PortfolioValuation")]
pub fn value_portfolio(
    portfolio: &JsPortfolio,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "strictRisk", unchecked_optional_param_type = "boolean")] strict_risk: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string[]")] metrics: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let valuation = value(portfolio, market, strict_risk.as_ref(), metrics.as_ref())?;
    to_js_value_with_bigints(&valuation)
}

/// Value a portfolio and aggregate its metrics on the native valuation.
///
/// # Arguments
///
/// * `portfolio` - Built portfolio whose positions and weights are valued.
/// * `market` - Curves and quotes for pricing, including FX spots recorded in the valuation.
/// * `strict_risk` - Fail closed when requested risk metrics cannot be computed.
///   Omission defaults to `true`; `false` withholds the failed risk batch and retains the admitted PV.
/// * `metrics` - Menu of standard metric IDs, with the same per-position
///   applicability and omission behavior as `value_portfolio`.
///
/// # Errors
///
/// Returns an error for invalid options, pricing or required FX conversion
/// failures, or an output that cannot be serialized.
///
/// @param portfolio - Built portfolio whose positions and weights are valued.
/// @param market - Native market handle supplying curves, quotes and FX spots.
/// @param strictRisk - Fail closed on a requested risk calculation failure by default; pass false to retain the admitted PV on an isolated risk error.
/// @param metrics - Standard metric IDs offered to each position. Omit for PV plus dv01, or use an empty array for PV only.
/// @returns Portfolio valuation with exact BigInt fields, and financial totals and subtotals with coverage and units.
/// @throws Error if a metric is unknown, valuation or metric aggregation fails, required FX data is unavailable, or the result cannot be serialized.
#[wasm_bindgen(js_name = valuePortfolioWithMetrics, unchecked_return_type = "{ valuation: PortfolioValuation; metrics: PortfolioMetrics }")]
pub fn value_portfolio_with_metrics(
    portfolio: &JsPortfolio,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "strictRisk", unchecked_optional_param_type = "boolean")] strict_risk: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string[]")] metrics: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    #[derive(serde::Serialize)]
    struct ValuationWithMetrics {
        valuation: PortfolioValuation,
        metrics: PortfolioMetrics,
    }

    let valuation = value(portfolio, market, strict_risk.as_ref(), metrics.as_ref())?;
    let metrics = aggregate_metrics(&valuation).map_err(to_js_err)?;
    to_js_value_with_bigints(&ValuationWithMetrics { valuation, metrics })
}

/// Roll position values up the portfolio's book hierarchy.
///
/// Twin of Python `aggregate_by_book` (Rust
/// `grouping::aggregate_by_book` over the portfolio's books and base
/// currency). Each book's total is its own positions' base-currency values
/// plus the totals of every book in its `child_book_ids`, recursively;
/// traversal follows `child_book_ids` only, not `parent_id`.
/// @param valuation - `PortfolioValuation` of `portfolio` (object or JSON from `valuePortfolio`), supplying each position's `value_base`.
/// @param portfolio - Built portfolio supplying the book tree and the base currency of the sums.
/// @returns Plain object keyed by book id with each rolled-up total as `MoneyValue` in the base currency (integer-like ids enumerate in numeric order).
/// @throws Error if `valuation` does not match the `PortfolioValuation` schema or lacks a position a book holds, a book references an unknown child, the child links form a cycle or nest too deeply, or a monetary addition fails.
#[wasm_bindgen(js_name = aggregateByBook, unchecked_return_type = "Record<string, MoneyValue>")]
pub fn aggregate_by_book(
    #[wasm_bindgen(unchecked_param_type = "PortfolioValuation | string")] valuation: JsValue,
    portfolio: &JsPortfolio,
) -> Result<JsValue, JsValue> {
    let valuation: PortfolioValuation = crate::utils::input::from_js_json(&valuation, "valuation")?;
    let totals = finstack_quant_portfolio::grouping::aggregate_by_book(
        &valuation,
        &portfolio.inner.books,
        portfolio.inner.base_currency,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&totals)
}

fn value(
    portfolio: &JsPortfolio,
    market: &JsMarketContext,
    strict_risk: Option<&JsValue>,
    metrics: Option<&JsValue>,
) -> Result<PortfolioValuation, JsValue> {
    let strict_risk = js_opt_bool(strict_risk, "strictRisk")?;
    let metrics = js_opt_string_seq(metrics, "metrics")?;
    let config = finstack_quant_core::config::FinstackConfig::default();
    // Strict parsing via the canonical portfolio-crate helper (shared with
    // the Python binding): an unknown metric name throws instead of silently
    // degrading to PV-only valuation.
    let mut options = PortfolioValuationOptions {
        metrics: RequestedMetrics::try_from_metric_names(metrics).map_err(to_js_err)?,
        ..Default::default()
    };
    if let Some(strict_risk) = strict_risk {
        options.strict_risk = strict_risk;
    }
    finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio.inner,
        market.inner(),
        &config,
        &options,
    )
    .map_err(to_js_err)
}
