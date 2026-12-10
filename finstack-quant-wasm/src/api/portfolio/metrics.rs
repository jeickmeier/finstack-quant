//! WASM bindings for portfolio metric aggregation.

use crate::utils::input::{from_js_json, js_string};
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Aggregate portfolio metrics from a valuation.
///
/// Money uses the FX stamped by pricing. Named quantities retain their
/// factor units. Only complete, unambiguous measures enter `aggregated`.
/// See `subtotals` for separate bases or incomplete coverage.
/// @param valuationJson - `PortfolioValuation` object or JSON, for example the result of `valuePortfolio`.
///
/// # Errors
///
/// Throws a JavaScript exception if the valuation input is malformed, an
/// out-of-base position carries no stamped FX rate, or the metrics cannot be
/// converted to a JavaScript value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = aggregateMetrics, unchecked_return_type = "PortfolioMetrics")]
pub fn aggregate_metrics(
    #[wasm_bindgen(
        js_name = "valuationJson",
        unchecked_param_type = "PortfolioValuation | string"
    )]
    valuation_json: JsValue,
) -> Result<JsValue, JsValue> {
    let valuation: finstack_quant_portfolio::valuation::PortfolioValuation =
        from_js_json(&valuation_json, "valuationJson")?;
    let metrics =
        finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).map_err(to_js_err)?;
    to_js_value(&metrics)
}

/// Decoded series of one base metric from aggregated portfolio metrics.
///
/// Free-function twin of Python `PortfolioMetrics.metric_series` (Rust
/// `PortfolioMetrics::metric_series`): every aggregated key that encodes a
/// series of `base` (e.g. `bucketed_dv01::USD-OIS::10y`) is decoded into its
/// components.
/// @param metricsJson - `PortfolioMetrics` from `aggregateMetrics` (object or JSON).
/// @param base - Canonical base metric identifier (e.g. `"bucketed_dv01"`).
/// @returns Decoded coordinates, basis, currency, theta period, completeness flag, missing holdings and amounts for each aggregate or subtotal, in Rust order.
///
/// # Errors
///
/// Throws with kind `validation` if the metrics input is malformed or `base`
/// is not a canonically encoded metric key.
#[wasm_bindgen(js_name = portfolioMetricsSeries, unchecked_return_type = "MetricSeriesEntry[]")]
pub fn portfolio_metrics_series(
    #[wasm_bindgen(
        js_name = "metricsJson",
        unchecked_param_type = "PortfolioMetrics | string"
    )]
    metrics_json: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] base: JsValue,
) -> Result<JsValue, JsValue> {
    let metrics: finstack_quant_portfolio::metrics::PortfolioMetrics =
        from_js_json(&metrics_json, "metricsJson")?;
    let base: finstack_quant_valuations::metrics::MetricId =
        js_string(&base, "base")?.parse().map_err(to_js_err)?;
    to_js_value(&metrics.metric_series(&base))
}
