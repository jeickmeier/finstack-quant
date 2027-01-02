//! WASM bindings for scenario application and scenario P&L.

use super::JsPortfolio;
use crate::utils::input::json_text;

use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::{from_js_json, js_string_seq, opt_from_js_json};
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Apply a scenario to an already-built `Portfolio` handle and revalue.
/// Returns a JS object with structured `valuation` and `report` values.
/// @param portfolio - Built portfolio object whose positions and weights are used by the calculation.
/// @param scenarioJson - Scenario specification JSON.
/// @param market - Constructed `core.MarketContext` handle supplying curves, quotes, and FX data.
/// @param options - Optional portfolio valuation options as an object or JSON. Omit for strict risk with standard metrics. Passing `strict_risk: false` keeps the admitted PV after an isolated risk failure and records the cause and withheld keys in `valuation_result.metric_failure`.
///
/// Each position's `valuation_result` matches what `priceInstrument` returns:
/// plain JSON data, with the 64-bit Monte Carlo `seed` as a decimal string.
/// `position_values` and `by_entity` are plain objects keyed by id: JavaScript
/// enumerates integer-like ids (such as `"10"`, `"2"`) in ascending numeric
/// order before other keys, not in the Rust (and Python) insertion order; take
/// valuation order from `spec.positions` when it matters.
///
/// # Errors
///
/// Throws a JavaScript exception if the scenario JSON is malformed or invalid,
/// scenario application or portfolio revaluation fails, or the structured
/// result cannot be converted to a JavaScript value.
/// @returns Revalued result object and scenario application report.
#[wasm_bindgen(js_name = applyScenarioAndRevalue, unchecked_return_type = "ScenarioRevalueView")]
pub fn apply_scenario_and_revalue(
    portfolio: &JsPortfolio,
    #[wasm_bindgen(
        js_name = "scenarioJson",
        unchecked_param_type = "generated.scenarios.ScenarioSpec | string"
    )]
    scenario_json: JsValue,
    market: &JsMarketContext,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.portfolio.PortfolioValuationOptions | string | null"
    )]
    options: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let scenario_json: &str = &json_text(&scenario_json, "scenarioJson")?;
    let scenario =
        finstack_quant_scenarios::ScenarioSpec::from_json(scenario_json).map_err(to_js_err)?;
    let options: Option<finstack_quant_portfolio::valuation::PortfolioValuationOptions> =
        opt_from_js_json(options.as_ref(), "options")?;
    let config = finstack_quant_core::config::FinstackConfig::default();
    let out = finstack_quant_portfolio::scenarios::apply_scenario_and_revalue(
        &portfolio.inner,
        &scenario,
        market.inner(),
        &config,
        options.as_ref(),
    )
    .map_err(to_js_err)?;
    to_js_value(&out)
}
/// Attribute scenario P&L with the original contracts repriced before contract changes.
/// @param portfolio - Opening holdings, quantities and valuation date.
/// @param scenario - Ordered shocks, including any market, clock or instrument changes.
/// @param market - Opening market snapshot used for base valuation and the shock.
/// @param method - Optional native factor attribution method. The default is parallel.
/// @returns Stressed revaluation, market attribution, contract increment, and marked and economic total P&L.
/// @throws `TypeError` for invalid host shapes or `FinstackError` if scenario execution, pricing or reconciliation fails.
#[wasm_bindgen(js_name = attributeScenarioPnl, unchecked_return_type = "ScenarioAttributionView")]
pub fn attribute_scenario_pnl(
    portfolio: &JsPortfolio,
    #[wasm_bindgen(unchecked_param_type = "generated.scenarios.ScenarioSpec | string")]
    scenario: JsValue,
    market: &JsMarketContext,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.attribution.AttributionMethod | null"
    )]
    method: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let scenario =
        finstack_quant_scenarios::ScenarioSpec::from_json(&json_text(&scenario, "scenario")?)
            .map_err(to_js_err)?;
    let method = method
        .as_ref()
        .filter(|value| !value.is_null())
        .map(|value| crate::utils::wire::js_wire(value, "method"))
        .transpose()?
        .unwrap_or_default();
    let config = finstack_quant_core::config::FinstackConfig::default();
    let result = finstack_quant_portfolio::scenarios::attribute_scenario_pnl(
        &portfolio.inner,
        &scenario,
        market.inner(),
        &config,
        &method,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Compute the profit and loss attributable to each scenario for an
/// already-built `Portfolio` handle.
///
/// The Rust engine values the unstressed base leg once for the whole request,
/// then applies and revalues each scenario independently. Returns one
/// `ScenarioPnlBatchItem` (`scenario_id`, a structured `pnl` with
/// base-currency `total` plus `by_position`, `report` and `reconciliation`)
/// per input scenario, in input order. Reconciliation includes opening and
/// stressed dates, scaled holding marks, the stressed value, the holding
/// P&L subtotal and headline less subtotal. Money amounts are decimal
/// strings. An empty array returns `[]` without a valuation.
/// @param portfolio - Built portfolio valued for the shared base and every scenario.
/// @param scenarios - Array of `ScenarioSpec` objects or its JSON. Nonempty arrays are validated item by item after base valuation.
/// @param market - `core.MarketContext` handle holding the unshocked market snapshot.
/// @returns The ordered `ScenarioPnlBatchItem` array.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `scenarios` is not a JSON
/// string or array, and a `FinstackError` if a scenario is malformed or
/// inconsistent (kind `validation`), or scenario application, valuation or
/// base-currency differencing fails; the error is the earliest failing
/// scenario's.
#[wasm_bindgen(js_name = scenarioPnl, unchecked_return_type = "ScenarioPnlBatchItem[]")]
pub fn scenario_pnl(
    portfolio: &JsPortfolio,
    #[wasm_bindgen(unchecked_param_type = "ScenarioSpec[] | string")] scenarios: JsValue,
    market: &JsMarketContext,
) -> Result<JsValue, JsValue> {
    if !scenarios.is_string() && !js_sys::Array::is_array(&scenarios) {
        return Err(crate::utils::input::invalid_type(
            "scenarios",
            "expected an array or JSON text",
        ));
    }
    let scenarios = json_text(&scenarios, "scenarios")?;
    let config = finstack_quant_core::config::FinstackConfig::default();
    let items = finstack_quant_portfolio::scenarios::scenario_pnl_from_json(
        &portfolio.inner,
        &scenarios,
        market.inner(),
        &config,
    )
    .map_err(to_js_err)?;
    to_js_value(&items)
}

/// Arrange a batch of scenario P&L as a historical position-risk source.
///
/// One row per position in `positionIds` order, one column per scenario in
/// batch order, each the position's base-currency P&L (losses negative): the
/// `PositionRiskSource` a `PositionRiskRequest` takes for historical VaR, ES
/// and component VaR.
/// @param batch - Ordered `ScenarioPnlBatchItem` array returned by `scenarioPnl`, or its JSON. Each historical scenario must share the same opening holdings and values and valuation horizon.
/// @param positionIds - Distinct positions to include, in risk-request order. Each must appear in every scenario's `by_position`.
/// @returns The `historical` `PositionRiskSource` as a plain object.
/// @throws FinstackError (kind `validation`) for an empty or inconsistent batch, invalid reconciliation, repeated position IDs or missing or nonfinite P&L.
///
/// # Arguments
///
/// * `batch` - Ordered scenario P&L results, one per historical scenario.
/// * `position_ids` - Positions to include, in risk-request order.
///
/// # Errors
///
/// Throws when the batch is malformed or empty or a position is missing from a scenario.
#[wasm_bindgen(js_name = historicalRiskSource, unchecked_return_type = "generated.factor.PositionRiskSource")]
pub fn historical_risk_source(
    #[wasm_bindgen(unchecked_param_type = "ScenarioPnlBatchItem[] | string")] batch: JsValue,
    #[wasm_bindgen(js_name = "positionIds", unchecked_param_type = "string[]")]
    position_ids: JsValue,
) -> Result<JsValue, JsValue> {
    let batch: Vec<finstack_quant_portfolio::scenarios::ScenarioPnlBatchItem> =
        from_js_json(&batch, "batch")?;
    let position_ids: Vec<finstack_quant_portfolio::types::PositionId> =
        js_string_seq(&position_ids, "positionIds")?
            .into_iter()
            .map(finstack_quant_portfolio::types::PositionId::new)
            .collect();
    let source = finstack_quant_portfolio::scenarios::historical_risk_source(&batch, &position_ids)
        .map_err(to_js_err)?;
    to_js_value(&source)
}

/// Scenario P&L as a decimal share of the unstressed portfolio value.
/// @param pnl - `ScenarioPnl` object or JSON with base-currency values. An empty position map can carry a headline-only result. Full holding evidence is on the batch item.
/// @returns `total / base_value`; `-0.0172` is a loss of 1.72% of the book's value.
/// @throws FinstackError (kind `validation`) for a malformed object, inconsistent currencies or a zero base value.
///
/// # Arguments
///
/// * `pnl` - Scenario P&L carrying `total` and `base_value`.
///
/// # Errors
///
/// Throws for a malformed object or a zero unstressed portfolio value.
#[wasm_bindgen(js_name = scenarioPnlTotalReturn)]
pub fn scenario_pnl_total_return(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.ScenarioPnl | string")] pnl: JsValue,
) -> Result<f64, JsValue> {
    let pnl: finstack_quant_portfolio::scenarios::ScenarioPnl = from_js_json(&pnl, "pnl")?;
    pnl.total_return().map_err(to_js_err)
}
