//! Portfolio historical VaR / expected shortfall by full revaluation.
//!
//! Mirrors `finstack-quant-py/src/bindings/valuations/var.rs`: binds
//! `finstack_quant_valuations::pricer::calculate_var`,
//! returning the `VarResult` plain object.

use crate::api::core::market_context::load_market;
use crate::utils::input::{from_js_json, js_opt_string, json_text, opt_from_js_json};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::metrics::risk::MarketHistory;
use wasm_bindgen::prelude::*;

/// Historical VaR and expected shortfall of a list of instruments.
///
/// Mirrors Rust `pricer::calculate_var`: every instrument
/// is repriced under every `historyJson` scenario, the per-scenario P&Ls are
/// summed across instruments in reporting currency, VaR is read as the signed
/// R type-7 linear-interpolated quantile at `1 - confidence_level`, and
/// expected shortfall is the signed mean of exactly the lowest
/// `1 - confidence_level` empirical probability mass without zero clipping, so
/// offsetting positions diversify. Quote-recalibrated shocks (credit spreads)
/// use the same recalibration provider as `priceInstrument`.
/// @param instrumentsJson - Array of plain `finstack_quant.instrument/1` envelope objects, or one JSON string holding that array; nested JSON strings are rejected. The whole inventory is capped at 16 MiB; an empty array requires an explicit `reporting_currency` in `config` and validated scenarios, yielding zero P&L per scenario (or `null` tails when `historyJson` has zero scenarios).
/// @param marketJson - Unshocked base market (JSON string or plain object) every scenario perturbs.
/// @param historyJson - `MarketHistory` (JSON string or plain object); a non-empty portfolio needs at least one scenario.
/// @param asOf - ISO-8601 valuation date for the base and every scenario revaluation.
/// @param config - Optional `VarConfig` (JSON string or plain object): `confidence_level` (decimal strictly in `(0.5, 1)`), `method` (`"full_revaluation"` or `"taylor_approximation"`) and `reporting_currency` (required for mixed-currency or empty portfolios). Omit for the Rust default: 95%, full revaluation, natural currency.
/// @param model - Optional model key applied to every instrument; omit or `"default"` for each instrument's canonical pricing path.
/// @returns `VarResult` plain object: signed `var` and `expected_shortfall` (`null` for an empty distribution), ascending `pnl_distribution`, `num_scenarios`, `confidence_level`, and `tail_mass`.
/// @throws Error - Throws with kind `validation` if an envelope, the market, history, config, `asOf` or `model` is invalid, the confidence level is outside `(0.5, 1)`, a non-empty portfolio has no scenarios, or a mixed-currency or empty portfolio has no reporting currency; kind `not_found` if required market data is missing; kind `invalid_type` for a wrong argument type; and kind `computation` if a scenario revaluation fails.
#[wasm_bindgen(js_name = calculateVar, unchecked_return_type = "generated.valuations.VarResult")]
pub fn calculate_var(
    #[wasm_bindgen(
        js_name = "instrumentsJson",
        unchecked_param_type = "generated.valuations.InstrumentEnvelope[] | string"
    )]
    instruments_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "historyJson", unchecked_param_type = "JsonInput")]
    history_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.valuations.VarConfig | string | null"
    )]
    config: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] model: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let parsed = finstack_quant_valuations::pricer::parse_boxed_instruments_from_json(&json_text(
        &instruments_json,
        "instrumentsJson",
    )?)
    .map_err(to_js_err)?;
    let market = load_market(&market_json, "marketJson")?;
    let history: MarketHistory = from_js_json(&history_json, "historyJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let config = opt_from_js_json(config.as_ref(), "config")?;
    let model = js_opt_string(model.as_ref(), "model")?;
    let refs: Vec<_> = parsed.iter().map(|p| p.as_ref()).collect();
    let result = finstack_quant_valuations::pricer::calculate_var(
        &refs,
        &market,
        &history,
        as_of,
        config,
        model.as_deref(),
        finstack_quant_calibration::recalibration::pricing_options().recalibration_provider,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}
