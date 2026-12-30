//! Pricing and risk-ladder WASM implementations.

use super::super::results::valuation_result_value;
use crate::api::core::market_context::load_market;
use crate::utils::input::{
    call_sync, from_js_json, invalid_type, is_plain_object, js_json_value, js_opt_f64,
    js_opt_f64_seq, js_opt_string, js_opt_string_seq, js_string, json_text, opt_from_js_json,
};
use crate::utils::{to_js_err, to_js_table_numeric, to_js_value};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::pricer::{PriceExtras, parse_boxed_instrument_from_json};
use finstack_quant_valuations::results::ValuationResult;
use wasm_bindgen::prelude::*;

pub(super) fn metric_pricing_patch(
    overrides: Option<serde_json::Value>,
) -> Result<Option<serde_json::Map<String, serde_json::Value>>, JsValue> {
    match overrides {
        Some(serde_json::Value::Object(patch)) => Ok(Some(patch)),
        Some(serde_json::Value::Null) | None => Ok(None),
        Some(_) => Err(invalid_type(
            "metricPricingOverrides",
            "expected a plain object",
        )),
    }
}

pub(crate) fn price_result_with_context(
    instrument: &finstack_quant_valuations::pricer::ParsedInstrument,
    market: &MarketContext,
    as_of: &str,
    model: &str,
    metrics: Vec<String>,
    extras: PriceExtras,
) -> finstack_quant_core::Result<ValuationResult> {
    let options =
        extras.into_pricing_options(finstack_quant_calibration::recalibration::pricing_options());
    finstack_quant_valuations::pricer::price_instrument(
        instrument, market, as_of, model, &metrics, options,
    )
}

/// Validate a canonical v1 instrument envelope after optional metric-pricing
/// overrides are merged by the canonical pricing path.
///
/// Deserializes the input against the known instrument schema and
/// returns the canonical (re-serialized) JSON.
/// @param json - Required `finstack_quant.instrument/1` envelope.
/// @param metricPricingOverrides - Plain `MetricPricingOverridesPatch` object applied before native validation. Only supplied fields replace stored overrides; `{}` preserves them. Supplied `bump_config` fields merge into the stored object. Explicit `null` clears nullable fields to their Rust fallback. Omitting the argument or passing JavaScript `null`/`undefined` retains the envelope configuration.
/// @param typeTag - If supplied, the required canonical instrument discriminator, for example `"bond"`. Omitting it accepts every registered instrument type.
/// @returns Canonical instrument envelope JSON after domain validation.
/// @throws Error - Throws with kind `invalid_type` if a supplied patch is not a plain object or a supplied type tag is not a string, and kind `validation` if the merged envelope is malformed, fails domain validation, or its type differs from the requested tag.
#[wasm_bindgen(js_name = validateInstrumentJson)]
pub fn validate_instrument_json(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] json: JsValue,
    #[wasm_bindgen(
        js_name = "metricPricingOverrides",
        unchecked_optional_param_type = "generated.valuations.MetricPricingOverridesPatch | null"
    )]
    metric_pricing_overrides: Option<JsValue>,
    #[wasm_bindgen(js_name = "typeTag", unchecked_optional_param_type = "string | null")]
    type_tag: Option<JsValue>,
) -> Result<String, JsValue> {
    let json: &str = &json_text(&json, "json")?;
    let type_tag = js_opt_string(type_tag.as_ref(), "typeTag")?;
    let metric_pricing_overrides = metric_pricing_overrides
        .filter(|value| !value.is_undefined())
        .map(|value| js_json_value(&value, "metricPricingOverrides"))
        .transpose()?;
    let metric_pricing_overrides = metric_pricing_patch(metric_pricing_overrides)?;
    finstack_quant_valuations::pricer::validate_instrument_json(
        json,
        metric_pricing_overrides.as_ref(),
        type_tag.as_deref(),
    )
    .map_err(to_js_err)
}

/// Price an instrument from its canonical envelope and return a ValuationResult object.
///
/// Returns a plain JavaScript object (`instrument_id`, `as_of`, `value`,
/// `measures`, `meta`, …) — the same document Python callers reach through
/// `ValuationResult`.
///
/// Omit `model` (or pass `"default"`) to use the instrument-native default
/// model — matching the Python binding's `model="default"` default.
/// For bonds, `"discounting"` is non-callable rates-only PV,
/// `"hazard_rate"` is non-callable fractional recovery of par, `"tree"`
/// values rates-only exercise rights, and `"rates_credit"` values joint
/// rates-credit bonds including call, put, and return floors. When stochastic
/// factors are configured under `"rates_credit"`, `result.details` is tagged
/// `{ type: "monte_carlo", data: ... }` and reports the standard error, path
/// counts, random seed, simulation time grid, and variance-reduction flags.
/// That seed is a decimal string, so the result survives `JSON.stringify`.
/// @param instrumentJson - Required `finstack_quant.instrument/1` envelope.
/// @param marketJson - Canonical market-context JSON supplying curves, quotes, and FX data.
/// @param asOf - ISO-8601 valuation date used to resolve date-dependent market data.
/// @param model - Optional pricing-model identifier; omit for the instrument-native model.
/// @param metrics - Optional canonical metric IDs such as `"ytm"`, `"dv01"`,
/// `"hvar"`, or `"expected_shortfall"`. Omit, `null`, or `undefined` for a
/// valuation-only result. Mortgage OAS and CMO Z-spread consume clean prices
/// per 100 current face and include settlement accrued interest. MBS DV01,
/// bucketed DV01 and duration share rate-dependent prepayment assumptions.
/// FI TRS duration DV01 requires `duration_id` and a finite signed scalar in years.
/// Roll specialness is in basis points versus `repo_curve_id` (a discount curve),
/// or the discount curve when omitted; implied financing is an ACT/360 decimal.
/// @param extras - Optional `PriceExtras` (plain object or JSON text); omit,
/// `null`, or `undefined` for none. Keys, each optional:
/// `metric_pricing_overrides` - a `MetricPricingOverridesPatch` object
/// applied before validation; only supplied fields replace stored overrides
/// (`{}` preserves them), supplied `bump_config` fields merge into the stored
/// object, and an explicit `null` clears a nullable field to its Rust fallback.
/// Omitted keeps the envelope configuration.
/// `instrument_pricing_overrides` - a patch for instrument-owned market quotes
/// and model parameters. Omitted fields keep their stored values, and an
/// explicit `null` clears a nullable parameter for this pricing request.
/// `market_history` - a `MarketHistory` object (base date and daily
/// risk-factor shifts) required by historical risk metrics such as `"hvar"` and
/// `"expected_shortfall"`. Omitted prices without history.
/// `explain` - boolean, default `false`; `true` attaches a step trace as
/// `result.explanation`. Under `"discounting"` and `"hazard_rate"` it holds one
/// `cashflow_pv` entry per projected cashflow (date, amount, discount factor,
/// curve, survival probability, present value) summing to the price, capped at
/// 1000 entries. `total_entries` counts all cashflow and recovery rows before
/// truncation. If decomposition fails, the price is preserved and the trace
/// carries `unavailable_reason` with no rows. Use `instrumentCashflows` to require export.
/// `capture` - optional request retaining sampled pricing paths or a bounded tree window.
/// @returns Plain JavaScript `ValuationResult` (`instrument_id`, `as_of`,
/// `value`, `measures`, `meta`, `provenance`, …). `provenance` records the
/// model, requested date, declared market dependencies, scenario adjustment and,
/// when metrics are requested, the finite-difference bump sizes.
/// @throws Error - Throws with kind `invalid_type` if `metrics` is not a string array or an argument has the wrong JS type, kind `validation` if an instrument, market, `extras` (including unknown keys), `asOf`, `model`, or metric identifier is invalid, kind `not_found` if required market data is missing, kind `computation` if pricing or a metric fails, or kind `internal` if serialization fails.
#[wasm_bindgen(js_name = priceInstrument, unchecked_return_type = "ValuationResult")]
pub fn price_instrument(
    #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "JsonInput")] instrument_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] model: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string[] | null")] metrics: Option<JsValue>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.valuations.PriceExtras | string | null"
    )]
    extras: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let instrument_json = json_text(&instrument_json, "instrumentJson")?;
    let request = PriceRequest::from_js(&as_of, model.as_ref(), metrics.as_ref(), extras.as_ref())?;
    // Parse the instrument before the market so instrument errors surface first.
    let instrument = request.instrument(&instrument_json)?;
    request.price(&instrument, &load_market(&market_json, "marketJson")?)
}

/// Compute the standard option Greeks available from the selected pricing model.
/// @param instrumentJson - Canonical v1 option envelope as a plain object or JSON text.
/// @param marketJson - Canonical market snapshot supplying curves, quotes, volatilities and FX rates.
/// @param asOf - ISO-8601 valuation date used to resolve market inputs and option state.
/// @param model - Registered model key; omit or pass "default" to use the instrument's default.
/// @param extras - Optional pricing overrides and configuration in the same units as priceInstrument. Scalar Greek requests reject capture.
/// @returns Applicable Greek values in native metric units and in STANDARD_OPTION_GREEKS order.
/// @throws TypeError - An input has an incompatible JavaScript type.
/// @throws Error - An input or model is invalid, required market data is missing, pricing fails, or a Greek is non-finite.
/// @example
/// ```typescript
/// import init, { core, valuations } from "finstack-quant-wasm";
/// await init();
/// const option = valuations.instruments.EquityOption.example();
/// const market = new core.MarketContext();
/// market.insert(core.DiscountCurve.flat("USD-OIS", "2024-01-01", 0.04, "act_365f"));
/// market.insertPrice("EQUITY-SPOT", 4600, "USD");
/// market.insertPrice("EQUITY-DIVYIELD", 0.01);
/// const expiryClock = new core.VolatilityClock(core.createDate(2024, 1, 15), "act_365f");
/// market.insert(new core.VolSurface("EQUITY-VOL", [0.25, 1, 2], [4000, 4500, 5000],
///   Array(9).fill(0.2), { secondaryAxis: "strike", quoteType: "black_lognormal", interpolationMode: "vol", expiryClock }));
/// const greeks = valuations.instruments.standardOptionGreeks(option.toJson(), market.toJson(), "2024-01-15");
/// console.log((greeks.delta ?? 0) > 0); // true
/// ```
#[wasm_bindgen(js_name = standardOptionGreeks, unchecked_return_type = "Record<string, number>")]
pub fn standard_option_greeks(
    #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "JsonInput")] instrument_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] model: Option<JsValue>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "Omit<generated.valuations.PriceExtras, 'capture'> | string | null"
    )]
    extras: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let instrument_json = json_text(&instrument_json, "instrumentJson")?;
    let request = PriceRequest::from_js(&as_of, model.as_ref(), None, extras.as_ref())?;
    let instrument = request.instrument(&instrument_json)?;
    let market = load_market(&market_json, "marketJson")?;
    let pairs = finstack_quant_valuations::pricer::standard_option_greeks(
        &instrument,
        &market,
        &request.as_of,
        request.model.as_deref().unwrap_or("default"),
        request
            .extras
            .into_pricing_options(finstack_quant_calibration::recalibration::pricing_options()),
    )
    .map_err(to_js_err)?;
    let ordered: indexmap::IndexMap<&'static str, f64> = pairs.into_iter().collect();
    to_js_value(&ordered)
}

enum LadderError {
    Core(finstack_quant_core::Error),
    Callback(JsValue),
}

impl From<finstack_quant_core::Error> for LadderError {
    fn from(error: finstack_quant_core::Error) -> Self {
        Self::Core(error)
    }
}

/// Reprice a position across a shock grid and estimate local delta and gamma at each point.
/// @param reprice - Synchronous function of a signed shock from the base market. Return a ValuationResult for the same instrument, date and currency on each call. The engine also requests zero and both neighbours of each shock and reuses identical marks.
/// @param spot - Positive finite base spot for percentage shocks (5 means +5%). Omit or pass null for basis-point shocks (5 means +5 bp).
/// @param shocks - Nonempty list of distinct finite shifts in percentage points or bp. Defaults to [-50, -25, -10, -5, 0, 5, 10, 25, 50].
/// @param step - Positive finite central difference half-width in shock units. Defaults to 0.1 percentage point or 1 bp.
/// @returns A RiskLadder with instrument_id, ISO date as_of, currency, shock_unit ("percent" or "bp") and step. The shock, shifted spot (nulls for bp), pv, pnl, delta and gamma arrays follow ascending shocks. P&L is relative to zero shock. Signed delta and gamma are currency per spot unit and squared spot unit, or per bp and squared bp.
/// @throws TypeError - A parameter has the wrong type, the callback is asynchronous or a generator, or its return value is not a plain object.
/// @throws Error - Invalid grid, nonpositive stressed spot, indistinguishable bumps, malformed or inconsistent valuations, or nonfinite results. Exceptions thrown by reprice propagate unchanged.
/// @example
/// ```typescript
/// import init, { core, valuations } from "finstack-quant-wasm";
/// await init();
/// const equity = valuations.instruments.Equity.example();
/// const market = new core.MarketContext();
/// const spot = 200;
/// const ladder = valuations.instruments.riskLadder(shock => {
///   market.insertPrice("AAPL-SPOT", spot * (1 + shock / 100), "USD");
///   return equity.price(market.toJson(), "2025-01-02");
/// }, spot, [-5, 0, 5]);
/// console.log(ladder.pnl);
/// const table = valuations.instruments.riskLadderTable(ladder);
/// ```
#[wasm_bindgen(js_name = riskLadder, unchecked_return_type = "generated.valuations.RiskLadder")]
pub fn risk_ladder(
    #[wasm_bindgen(unchecked_param_type = "(shock: number) => ValuationResult")] reprice: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")] spot: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "NumericArray | null")] shocks: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")] step: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let reprice = reprice
        .dyn_into::<js_sys::Function>()
        .map_err(|_| invalid_type("reprice", "expected a synchronous function"))?;
    let spot = js_opt_f64(spot.as_ref(), "spot")?;
    let shocks = js_opt_f64_seq(shocks.as_ref(), "shocks")?;
    let step = js_opt_f64(step.as_ref(), "step")?;
    let evaluate = |shock: f64| {
        let result = call_sync(&reprice, "reprice", Some(&JsValue::from_f64(shock)))
            .map_err(LadderError::Callback)?;
        if !is_plain_object(&result) {
            return Err(LadderError::Callback(invalid_type(
                "reprice",
                "expected a ValuationResult object",
            )));
        }
        from_js_json(&result, "reprice result").map_err(LadderError::Callback)
    };
    let ladder =
        finstack_quant_valuations::pricer::risk_ladder(evaluate, spot, shocks.as_deref(), step)
            .map_err(|error| match error {
                LadderError::Core(error) => to_js_err(error),
                LadderError::Callback(error) => error,
            })?;
    to_js_value(&ladder)
}

/// Export the native risk ladder as one row per shock without repricing.
/// @param ladder - Ordered position values and sensitivities returned by riskLadder.
/// @returns TableEnvelope with instrument_id, ISO as_of, currency, shock_unit, shock, step, shifted spot (null for bp), pv, pnl, delta and gamma in the original ladder units.
/// @throws Error - Invalid ladder fields, inconsistent lengths, invalid shock coordinates or units.
#[wasm_bindgen(js_name = riskLadderTable, unchecked_return_type = "TableEnvelope")]
pub fn risk_ladder_table(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.RiskLadder")] ladder: JsValue,
) -> Result<JsValue, JsValue> {
    let ladder: finstack_quant_valuations::pricer::RiskLadder = from_js_json(&ladder, "ladder")?;
    to_js_table_numeric(&ladder.to_table().map_err(to_js_err)?)
}

/// The converted arguments shared by `priceInstrument` and the typed
/// instrument classes' `price` methods.
pub(crate) struct PriceRequest {
    /// ISO-8601 valuation date.
    pub(super) as_of: String,
    /// Pricing-model identifier; `None` selects the instrument default.
    pub(super) model: Option<String>,
    /// Canonical metric identifiers to compute.
    pub(super) metrics: Vec<String>,
    /// Optional request configuration, market history, and override patches.
    pub(super) extras: PriceExtras,
}

impl PriceRequest {
    /// Convert the JavaScript pricing arguments, rejecting wrong types.
    ///
    /// `extras` is read once as `PriceExtras`: its override patch is kept for
    /// instrument parsing, its history and `explain` flag for the price call.
    pub(crate) fn from_js(
        as_of: &JsValue,
        model: Option<&JsValue>,
        metrics: Option<&JsValue>,
        extras: Option<&JsValue>,
    ) -> Result<Self, JsValue> {
        let as_of = js_string(as_of, "asOf")?;
        let model = js_opt_string(model, "model")?;
        let metrics = js_opt_string_seq(metrics, "metrics")?.unwrap_or_default();
        let extras: PriceExtras = opt_from_js_json(extras, "extras")?.unwrap_or_default();
        Ok(Self {
            as_of,
            model,
            metrics,
            extras,
        })
    }

    /// Parse `instrument_json` with this request's metric-pricing overrides.
    pub(crate) fn instrument(
        &self,
        instrument_json: &str,
    ) -> Result<finstack_quant_valuations::pricer::ParsedInstrument, JsValue> {
        parse_boxed_instrument_from_json(
            instrument_json,
            self.extras.metric_pricing_overrides.as_ref(),
            self.extras.instrument_pricing_overrides.as_ref(),
        )
        .map_err(to_js_err)
    }

    /// Prepare a native Rust instrument with this request's metric-pricing overrides.
    pub(crate) fn typed_instrument(
        &self,
        instrument: Box<dyn finstack_quant_valuations::instruments::Instrument>,
    ) -> Result<finstack_quant_valuations::pricer::ParsedInstrument, JsValue> {
        finstack_quant_valuations::pricer::ParsedInstrument::from_instrument(
            instrument,
            self.extras.metric_pricing_overrides.as_ref(),
            self.extras.instrument_pricing_overrides.as_ref(),
        )
        .map_err(to_js_err)
    }

    /// Price a prepared instrument against `market`.
    pub(crate) fn price(
        self,
        instrument: &finstack_quant_valuations::pricer::ParsedInstrument,
        market: &MarketContext,
    ) -> Result<JsValue, JsValue> {
        let result = price_result_with_context(
            instrument,
            market,
            &self.as_of,
            self.model.as_deref().unwrap_or("default"),
            self.metrics,
            self.extras,
        )
        .map_err(to_js_err)?;
        valuation_result_value(&result)
    }
}
