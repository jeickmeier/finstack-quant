//! `ValuationResult` methods as free functions.
//!
//! WASM valuation results are plain objects, so each Rust `ValuationResult` method that Python exposes on its typed
//! wrapper is a function taking the result here.

use crate::utils::input::{from_js_json, js_string};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::results::ValuationResult;
use indexmap::IndexMap;
use wasm_bindgen::prelude::*;

fn parse(result: &JsValue) -> Result<ValuationResult, JsValue> {
    from_js_json(result, "result")
}

/// One measure of a valuation result by its metric key.
///
/// Twin of Python `ValuationResult.get_metric` (Rust `ValuationResult::get_metric`).
/// @param result - `ValuationResult` object returned by `priceInstrument` (or its canonical JSON).
/// @param key - Fully qualified metric key, e.g. `"dv01"` or `"bucketed_dv01::USD-OIS::10y"`.
/// @returns The measure value, or `undefined` when the result has no such key.
/// @throws Error - Throws with kind `validation` if `result` does not match the `ValuationResult` schema, and kind `invalid_type` if `key` is not a string.
#[wasm_bindgen(js_name = valuationResultGetMetric)]
pub fn valuation_result_get_metric(
    #[wasm_bindgen(unchecked_param_type = "ValuationResult | string")] result: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
) -> Result<Option<f64>, JsValue> {
    Ok(parse(&result)?.get_metric(&js_string(&key, "key")?))
}

/// Unit of every measure in a valuation result.
///
/// Twin of Python `ValuationResult.metric_units` (Rust `ValuationResult::metric_units`).
/// @param result - `ValuationResult` object returned by `priceInstrument` (or its canonical JSON).
/// @returns Metric keys and units in measure order. Percent values use 5.0 for 5%. Contract marks resolve to price_points, index_points, fx_rate or currency_per_unit according to the producer.
/// @throws Error - Throws with kind `validation` if `result` does not match the `ValuationResult` schema.
#[wasm_bindgen(js_name = valuationResultMetricUnits, unchecked_return_type = "Record<string, string>")]
pub fn valuation_result_metric_units(
    #[wasm_bindgen(unchecked_param_type = "ValuationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    let units: IndexMap<String, &'static str> = parse(&result)?
        .metric_units()
        .into_iter()
        .map(|(key, unit)| (key, unit.as_str()))
        .collect();
    to_js_value(&units)
}

/// Named Monte Carlo estimates the pricer reported beside the value.
///
/// Twin of Python `ValuationResult.estimates` (Rust `ValuationResult::estimates`).
/// A stochastically drawn revolving facility reports `pv` and `draw_spread_attribution`
/// from the same paths; every other result returns an empty object, and a
/// single-estimate Monte Carlo pricer publishes its estimate as the `mc_*` measures.
/// @param result - `ValuationResult` object returned by `priceInstrument` (or its canonical JSON).
/// @returns Estimate name to `MoneyEstimate` (mean, standard error, 95% interval and path counts in the commitment currency), in the pricer's order.
/// @throws Error - Throws with kind `validation` if `result` does not match the `ValuationResult` schema.
#[wasm_bindgen(js_name = valuationResultEstimates, unchecked_return_type = "Record<string, generated.models.MoneyEstimate>")]
pub fn valuation_result_estimates(
    #[wasm_bindgen(unchecked_param_type = "ValuationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&parse(&result)?.estimates())
}

pub(super) fn valuation_result_json(result: ValuationResult) -> Result<String, JsValue> {
    serde_json::to_string(&result).map_err(to_js_err)
}

/// Convert a [`ValuationResult`] into a structured JavaScript object.
///
/// The `price*` entry points return this rather than a JSON string so JS
/// callers read `result.value.amount` / `result.get_measures().dv01` directly, the
/// same way Python callers read `PyValuationResult` getters. The object is
/// plain JSON data: a Monte Carlo seed spans the full `u64` range and is a
/// decimal string, as in the canonical JSON.
pub(super) fn valuation_result_value(result: &ValuationResult) -> Result<JsValue, JsValue> {
    crate::api::models::capture::result_value(result)
}

/// Validate and serialize a `ValuationResult` object or JSON text to canonical JSON.
///
/// The inverse of the structured `priceInstrument*` return: it accepts the
/// plain object those entry points return and writes the same canonical JSON
/// as Python `ValuationResult.to_json()`: Rust validates the result and fixes
/// the key order and number formatting, which `JSON.stringify` does not.
/// @param result - Canonical JSON text or a `ValuationResult` object returned by `priceInstrument`,
/// `ParsedInstrument.price`, a typed instrument's `price`, or a portfolio
/// valuation's `valuation_result` entry.
/// @returns Canonical `ValuationResult` JSON text.
/// @throws Error - Throws with kind `validation` if `result` does not match the `ValuationResult` schema (for example a seed given as a number), or kind `internal` if the canonical result cannot be serialized.
#[wasm_bindgen(js_name = valuationResultToJson)]
pub fn valuation_result_to_json(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] result: JsValue,
) -> Result<String, JsValue> {
    let result: ValuationResult = from_js_json(&result, "result")?;
    valuation_result_json(result)
}

/// Decoded series of one composite base metric from a valuation result.
///
/// Free-function twin of Python `ValuationResult.metric_series` (Rust
/// `ValuationResult::metric_series`): every measure key that encodes a series
/// of `base` (e.g. `bucketed_dv01::USD-OIS::10y`) is decoded into its
/// components; scalar entries stored directly under `base` are excluded.
/// @param result - `ValuationResult` object returned by `priceInstrument` (or its canonical JSON).
/// @param base - Canonical base metric identifier (e.g. `"bucketed_dv01"`).
/// @returns `[components, value]` pairs in measure order.
/// @throws Error - Throws with kind `validation` if `result` does not match the `ValuationResult` schema or `base` is not a canonically encoded metric key.
#[wasm_bindgen(js_name = valuationResultMetricSeries, unchecked_return_type = "[string[], number][]")]
pub fn valuation_result_metric_series(
    #[wasm_bindgen(unchecked_param_type = "ValuationResult | string")] result: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] base: JsValue,
) -> Result<JsValue, JsValue> {
    let result: ValuationResult = from_js_json(&result, "result")?;
    let base: finstack_quant_valuations::metrics::MetricId =
        js_string(&base, "base")?.parse().map_err(to_js_err)?;
    to_js_value(&result.metric_series(&base))
}

/// Metric conventions stamped on a valuation result (mirrors Rust `ValuationResult::get_metric_conventions`).
/// @param result - `ValuationResult` object returned by `priceInstrument` (or its canonical JSON).
/// @returns Map from metric key to its stamped `MetricConvention` metadata (unit, normalization, denominator).
/// @throws Error - Throws with kind `validation` if `result` does not match the `ValuationResult` schema.
#[wasm_bindgen(js_name = valuationResultMetricConventions, unchecked_return_type = "Record<string, generated.valuations.MetricConvention>")]
pub fn valuation_result_metric_conventions(
    #[wasm_bindgen(unchecked_param_type = "ValuationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(parse(&result)?.get_metric_conventions())
}
