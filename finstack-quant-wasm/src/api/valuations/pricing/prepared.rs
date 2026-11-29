//! Reusable instrument preparation for the WASM valuation worker.

use super::engine::{
    PriceRequest, cashflows_prepared, metric_pricing_patch, parse_pricing_instrument_json,
};
use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::{invalid_type, js_set_object_prop, js_string, json_text};
use crate::utils::to_js_err;
use finstack_quant_valuations::pricer::{ParsedInstrument, price_metric_values};
use js_sys::{Array, Object};
use wasm_bindgen::prelude::*;

/// Validated instrument handle for pricing, metric rows, and cashflow export.
///
/// Hold the handle while using the prepared instrument and release it with
/// `free()` when it is no longer needed.
/// @example
/// ```typescript
/// import init, { valuations } from "finstack-quant-wasm";
/// await init();
/// const bond = valuations.instruments.Bond.example();
/// const prepared = new valuations.instruments.ParsedInstrument(bond.toJson());
/// prepared.free();
/// bond.free();
/// ```
#[wasm_bindgen(js_name = ParsedInstrument)]
pub struct JsParsedInstrument {
    inner: ParsedInstrument,
}

#[wasm_bindgen(js_class = ParsedInstrument)]
impl JsParsedInstrument {
    /// Parse an instrument envelope and apply a metric override patch once.
    ///
    /// @param instrumentJson - Canonical instrument v1 envelope as an object or JSON text.
    /// @param metricPricingOverrides - Sparse metric overrides in native pricing units. Only supplied fields replace stored values, nested bump fields merge, and explicit null clears optional fields. Omit to use stored settings.
    /// @throws Error - Invalid envelope or pricing overrides, or failed instrument validation.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "JsonInput")]
        instrument_json: JsValue,
        #[wasm_bindgen(
            js_name = "metricPricingOverrides",
            unchecked_optional_param_type = "generated.valuations.MetricPricingOverridesPatch | null"
        )]
        metric_pricing_overrides: Option<JsValue>,
    ) -> Result<Self, JsValue> {
        let json = json_text(&instrument_json, "json")?;
        let patch = metric_pricing_patch(metric_pricing_overrides)?;
        parse_pricing_instrument_json(&json, patch.as_ref()).map(|inner| Self { inner })
    }

    /// Price the prepared instrument.
    ///
    /// @param market - Validated market handle supplying curves, quotes, fixings, and FX.
    /// @param asOf - ISO-8601 valuation date.
    /// @param model - Registered model key. Omit to use the instrument's default.
    /// @param metrics - Exact native metric IDs. Omit to return the valuation without additional requested metrics.
    /// @param extras - Optional pricing configuration, history and explanation request. Apply instrument overrides when preparing the handle.
    /// @returns Valuation result with native money and metric units.
    /// @throws Error - Invalid arguments, missing market inputs, or failed instrument or metric pricing.
    #[wasm_bindgen(unchecked_return_type = "ValuationResult")]
    pub fn price(
        &self,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string | null")] model: Option<JsValue>,
        #[wasm_bindgen(unchecked_optional_param_type = "string[] | null")] metrics: Option<JsValue>,
        #[wasm_bindgen(
            unchecked_optional_param_type = "Pick<generated.valuations.PriceExtras, 'config' | 'market_history' | 'explain'> | null"
        )]
        extras: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        prepared_request(&as_of, model.as_ref(), metrics.as_ref(), extras.as_ref())?
            .price(&self.inner, market.inner())
    }

    /// Price each requested metric independently using one common base valuation.
    ///
    /// @param market - Validated market handle supplying curves, quotes, fixings, and FX.
    /// @param asOf - ISO-8601 valuation date.
    /// @param metrics - Exact native metric IDs in output order, including duplicates.
    /// @param model - Registered model key. Omit to use the instrument's default.
    /// @param extras - Optional pricing configuration, history and explanation request. Apply instrument overrides when preparing the handle.
    /// @returns One value in native units, or its own native error, for each input ID. A missing exact measure is undefined.
    /// @throws Error - Invalid request arguments, including the valuation date, model, or history shape.
    #[wasm_bindgen(
        js_name = metricValues,
        unchecked_return_type = "{ metric: string; value: { ok: true; value: number | undefined } | { ok: false; error: unknown } }[]"
    )]
    pub fn metric_values(
        &self,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string[]")] metrics: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string | null")] model: Option<JsValue>,
        #[wasm_bindgen(
            unchecked_optional_param_type = "Pick<generated.valuations.PriceExtras, 'config' | 'market_history' | 'explain'> | null"
        )]
        extras: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let request = prepared_request(&as_of, model.as_ref(), Some(&metrics), extras.as_ref())?;
        let rows = price_metric_values(
            &self.inner,
            market.inner(),
            &request.as_of,
            request.model.as_deref().unwrap_or("default"),
            &request.metrics,
            request
                .extras
                .pricing_options(finstack_quant_calibration::recalibration::pricing_options()),
        )
        .map_err(to_js_err)?;
        let result = Array::new();
        for (metric, row) in request.metrics.into_iter().zip(rows) {
            let envelope = Object::new();
            let (ok, key, value) = match row {
                Ok(value) => (
                    true,
                    "value",
                    value.map_or(JsValue::UNDEFINED, JsValue::from_f64),
                ),
                Err(error) => (false, "error", to_js_err(error)),
            };
            js_set_object_prop(&envelope, "ok", &JsValue::from_bool(ok))?;
            js_set_object_prop(&envelope, key, &value)?;
            let row = Object::new();
            js_set_object_prop(&row, "metric", &JsValue::from(metric.as_str()))?;
            js_set_object_prop(&row, "value", &envelope)?;
            result.push(&row);
        }
        Ok(result.into())
    }

    /// Export each contractual cashflow and its present value.
    ///
    /// @param market - Validated market handle supplying curves, quotes, fixings, and FX.
    /// @param asOf - ISO-8601 valuation date used to resolve date-dependent market data.
    /// @param model - Use discounting or hazard_rate, according to the instrument.
    /// @returns Cashflow envelope containing individual flows and total present value in their native currency.
    /// @throws Error - Invalid date or unsupported model, missing market inputs, or a failed cashflow calculation.
    #[wasm_bindgen(unchecked_return_type = "generated.valuations.InstrumentCashflowEnvelope")]
    pub fn cashflows(
        &self,
        market: &JsMarketContext,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] model: JsValue,
    ) -> Result<JsValue, JsValue> {
        let as_of = js_string(&as_of, "asOf")?;
        let model = js_string(&model, "model")?;
        cashflows_prepared(&self.inner, market.inner(), &as_of, &model)
    }
}

fn prepared_request(
    as_of: &JsValue,
    model: Option<&JsValue>,
    metrics: Option<&JsValue>,
    extras: Option<&JsValue>,
) -> Result<PriceRequest, JsValue> {
    let request = PriceRequest::from_js(as_of, model, metrics, extras)?;
    if request.extras.metric_pricing_overrides.is_some()
        || request.extras.instrument_pricing_overrides.is_some()
    {
        return Err(invalid_type(
            "extras",
            "pricing overrides belong to instrument preparation",
        ));
    }
    Ok(request)
}
