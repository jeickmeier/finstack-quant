//! WASM handle for `finstack_quant_core::market_data::context::MarketContext`.
//!
//! Parse a market context once with `MarketContext.fromJson`, then pass the
//! handle to every `*WithMarket` entry point instead of re-parsing the same
//! JSON on each pricing or sensitivity call.

use crate::api::core::currency::JsCurrency;
use crate::api::core::market_curves::{
    JsBaseCorrelationCurve, JsCreditIndexData, JsInflationCurve, JsPriceCurve,
};
use crate::api::core::market_discount::JsDiscountCurve;
use crate::api::core::market_forward::JsForwardCurve;
use crate::api::core::market_fx::{JsFxConversionPolicy, JsFxMatrix, JsFxRateResult};
use crate::api::core::market_hazard::JsHazardCurve;
use crate::api::core::market_scalars::{JsInflationIndex, JsScalarTimeSeries};
use crate::api::core::money::JsMoney;
use crate::api::core::surfaces::{JsFxDeltaVolSurface, JsVolCube, JsVolSurface};
use crate::utils::input::{
    from_js_json, js_f64, js_opt_currency, js_string, js_string_seq, json_text, opt_json_text,
};
use crate::utils::wire::js_date;
use crate::utils::{contract_to_js_err, to_js_err, to_js_value};
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::market_data::context::{ConvertedMoney, MarketContext};
use finstack_quant_core::market_data::scalars::MarketScalar;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

/// Read discount factors from a calibrated discount source using its own clock.
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// const market = new core.MarketContext();
/// market.insert(core.DiscountCurve.flat("USD-OIS", "2026-01-02", 0.04, "act_365f"));
/// market.getDiscounting("USD-OIS").dfOnDate("2026-01-02"); // 1
/// ```
#[wasm_bindgen(js_name = Discounting)]
pub struct JsDiscounting {
    inner: Arc<dyn finstack_quant_core::market_data::traits::Discounting>,
}

#[wasm_bindgen(js_class = Discounting)]
impl JsDiscounting {
    /// Discount one unit of currency from a curve time to its base date.
    /// @param t - Finite year fraction measured on the curve clock.
    /// @returns The positive discount factor.
    /// @throws `TypeError` for a nonnumeric time or `FinstackError` for a coordinate outside the source domain.
    pub fn df(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner.df(js_f64(&t, "t")?).map_err(to_js_err)
    }

    /// Discount one unit of currency from a dated payment to the curve base date.
    /// @param date - ISO payment date, evaluated using the source day count and calendar.
    /// @returns The positive discount factor.
    /// @throws FinstackError for invalid dates or coordinates outside the source domain.
    #[wasm_bindgen(js_name = dfOnDate)]
    pub fn df_on_date(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] date: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .df_on_date(js_date(&date, "date")?)
            .map_err(to_js_err)
    }
}

/// Strictly load canonical market state from a JavaScript object or JSON text.
pub(crate) fn load_market(value: &JsValue, label: &str) -> Result<MarketContext, JsValue> {
    load_market_text(&json_text(value, label)?)
}

/// Strictly load optional market state, accepting a missing or null argument.
pub(crate) fn load_optional_market(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<MarketContext>, JsValue> {
    opt_json_text(value, label)?
        .as_deref()
        .map(load_market_text)
        .transpose()
}

/// Strictly load canonical market state already held as JSON text.
pub(crate) fn load_market_text(json: &str) -> Result<MarketContext, JsValue> {
    MarketContext::from_state_slice(json.as_bytes(), &LoadLimits::default())
        .map(|(market, _)| market)
        .map_err(contract_to_js_err)
}

/// Market data container: curves, surfaces, prices, series and FX for one
/// valuation date.
///
/// Build one with `new MarketContext()` plus the `insert*` methods, or parse
/// a persisted snapshot with `MarketContext.fromJson`; then pass the handle
/// to `ParsedInstrument.price` or `ParsedInstrument.cashflows` to reuse the
/// parsed market across pricing calls. The `insert*` methods
/// change the context in place and return nothing.
///
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// const market = new core.MarketContext();
/// market.insert(core.DiscountCurve.flat("USD-OIS", "2025-01-02", 0.04, "act_365f"));
/// market.insertPrice("SPX", 5900.0);
/// market.curveIds(); // ["USD-OIS"]
/// market.getDiscount("USD-OIS").df(1.0); // exp(-0.04)
/// const copy = core.MarketContext.fromJson(market.toJson());
/// copy.contains("USD-OIS"); // true
/// ```
#[wasm_bindgen(js_name = MarketContext)]
#[derive(Clone, Default)]
pub struct JsMarketContext {
    inner: Arc<MarketContext>,
}

impl JsMarketContext {
    /// Access the inner MarketContext (crate-internal).
    pub(crate) fn inner(&self) -> &MarketContext {
        self.inner.as_ref()
    }

    /// Mutable access; copies the context first if a pricing call still shares it.
    fn context_mut(&mut self) -> &mut MarketContext {
        Arc::make_mut(&mut self.inner)
    }
}

wasm_getters!(JsMarketContext, MarketContext |s| {
    /// The attached FX matrix, or `undefined` when none is attached.
    fx -> Option<JsFxMatrix> = s.inner.fx().map(|fx| JsFxMatrix {
        inner: Arc::clone(fx),
    });
    /// Tags attached to this market's curves, surfaces and prices
    /// (Rust `MarketContext::hierarchy`).
    ///
    /// @returns A new plain object in the form `setHierarchy` accepts, or `undefined` when no hierarchy is attached. Changing the object does not change the market; pass it back to `setHierarchy`.
    hierarchy returns "MarketDataHierarchy | undefined" -> Result<JsValue, JsValue> = match s.inner.hierarchy() {
        Some(hierarchy) => to_js_value(hierarchy),
        None => Ok(JsValue::UNDEFINED),
    };
});

#[wasm_bindgen(js_class = MarketContext)]
impl JsMarketContext {
    /// Create an empty market context.
    ///
    /// @returns A `MarketContext` with no curves, surfaces, prices, series or FX.
    #[wasm_bindgen(constructor)]
    pub fn new() -> JsMarketContext {
        Self::default()
    }

    /// Strictly load a persisted market context from its canonical state JSON.
    ///
    /// Uses the Rust `MarketContext::from_state_slice` contract loader with
    /// the default `LoadLimits`: the input is bounded to 64 MiB and 96 nested
    /// JSON containers and must carry `schema_version: 1`.
    ///
    /// @returns A `MarketContext` handle that can be reused across pricing calls; release it with free().
    /// @throws Error - Throws a `ContractValidationError` with kind `validation` when the JSON is malformed, exceeds the canonical byte or depth limits (`code` `limit_exceeded`), has a missing or unsupported schema version, or has invalid market objects, duplicate ids or unresolved curve references (`code` `report`, with the diagnostics on `error.report`), and a `TypeError` when `json` is neither a string nor a plain object.
    /// @param json - Canonical MarketContext JSON (string or plain object), the same payload accepted by pricing `marketJson` arguments, with the required `schema_version: 1`. Unknown fields are rejected.
    #[wasm_bindgen(js_name = fromJson)]
    pub fn from_json(
        #[wasm_bindgen(unchecked_param_type = "JsonInput")] json: JsValue,
    ) -> Result<JsMarketContext, JsValue> {
        load_market(&json, "json").map(Self::from_inner)
    }

    /// Serialize the wrapped MarketContext back to canonical JSON.
    ///
    /// @returns Canonical MarketContext JSON accepted by `MarketContext.fromJson` and every `marketJson` argument.
    /// @throws Error - Throws if the market context cannot be serialized to JSON.
    #[wasm_bindgen(js_name = toJson)]
    pub fn to_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.inner).map_err(to_js_err)
    }

    /// Store a discount curve under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `DiscountCurve` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertDiscountCurve)]
    pub fn insert_discount_curve(&mut self, curve: &JsDiscountCurve) -> Result<(), JsValue> {
        self.context_mut()
            .insert_mut(Arc::clone(&curve.inner))
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a discount curve and set or clear its overnight projection
    /// (Rust `MarketContext::insert_discount_with_projection`).
    ///
    /// `insert` keeps a discount curve's existing overnight projection when the
    /// new curve carries no calibration recipe; this method chooses the
    /// projection explicitly, including removing it.
    ///
    /// @param curve - Discount curve stored under its own id, replacing any discount curve with that id.
    /// @param projection - `{ index_id, projection_curve_id }`: the exact overnight fixing benchmark (for example `"USD-SOFR-OIS"`, without the `FIXING:` prefix) and the forward-curve id under which the projection derived from `curve` is published; `null` removes the curve's projection and its derived forward curve. Unknown keys are rejected.
    /// @returns This context, updated in place, so calls can be chained.
    /// @throws `TypeError` (kind `invalid_type`) if projection is omitted or is neither null, a plain object nor a JSON string; `FinstackError` (kind `validation`) if `projection` is malformed, its `index_id` is empty or carries the `FIXING:` prefix, its `projection_curve_id` names another existing curve, it disagrees with the overnight role in `curve`'s calibration recipe, or the insert invalidates a bound credit index. The context is unchanged on error.
    /// @example
    /// ```typescript
    /// import init, { core } from "finstack-quant-wasm";
    /// await init();
    /// const curve = core.DiscountCurve.flat("OIS", "2025-01-01", 0.04, "act_365f");
    /// const market = new core.MarketContext();
    /// market.insertDiscountWithProjection(curve, { index_id: "USD-SOFR-OIS", projection_curve_id: "SOFR" });
    /// console.log(market.curveIds()); // ["OIS", "SOFR"]
    /// market.insertDiscountWithProjection(curve, null);
    /// console.log(market.curveIds()); // ["OIS"]
    /// ```
    #[wasm_bindgen(js_name = insertDiscountWithProjection)]
    pub fn insert_discount_with_projection(
        &mut self,
        curve: &JsDiscountCurve,
        #[wasm_bindgen(unchecked_param_type = "OvernightProjection | string | null")]
        projection: JsValue,
    ) -> Result<(), JsValue> {
        let projection = if projection.is_null() {
            None
        } else {
            Some(from_js_json(&projection, "projection")?)
        };
        self.context_mut()
            .insert_discount_with_projection(Arc::clone(&curve.inner), projection)
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a forward curve under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `ForwardCurve` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertForwardCurve)]
    pub fn insert_forward_curve(&mut self, curve: &JsForwardCurve) -> Result<(), JsValue> {
        self.context_mut()
            .insert_mut(Arc::clone(&curve.inner))
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a hazard curve under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `HazardCurve` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertHazardCurve)]
    pub fn insert_hazard_curve(&mut self, curve: &JsHazardCurve) -> Result<(), JsValue> {
        self.context_mut()
            .insert_mut(Arc::clone(&curve.inner))
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a inflation curve under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `InflationCurve` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertInflationCurve)]
    pub fn insert_inflation_curve(&mut self, curve: &JsInflationCurve) -> Result<(), JsValue> {
        self.context_mut()
            .insert_mut(Arc::clone(&curve.inner))
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a price or volatility-index curve under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `PriceCurve` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertPriceCurve)]
    pub fn insert_price_curve(&mut self, curve: &JsPriceCurve) -> Result<(), JsValue> {
        self.context_mut()
            .insert_mut(Arc::clone(&curve.inner))
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a base-correlation curve under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `BaseCorrelationCurve` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertBaseCorrelationCurve)]
    pub fn insert_base_correlation_curve(
        &mut self,
        curve: &JsBaseCorrelationCurve,
    ) -> Result<(), JsValue> {
        self.context_mut()
            .insert_mut(Arc::clone(&curve.inner))
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a volatility surface under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `VolSurface` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertVolSurface)]
    pub fn insert_vol_surface(&mut self, curve: &JsVolSurface) {
        self.context_mut()
            .insert_surface_mut(Arc::clone(&curve.inner));
    }

    /// Store a FX delta-quoted volatility surface under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `FxDeltaVolSurface` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertFxDeltaVolSurface)]
    pub fn insert_fx_delta_vol_surface(&mut self, curve: &JsFxDeltaVolSurface) {
        self.context_mut()
            .insert_fx_delta_vol_surface_mut(Arc::clone(&curve.inner));
    }

    /// Store a SABR volatility cube under its own id; `insert` dispatches here.
    ///
    /// # Arguments
    ///
    /// * `curve` - The `VolCube` to store; an item with the same id is replaced.
    #[wasm_bindgen(skip_typescript, js_name = insertVolCube)]
    pub fn insert_vol_cube(&mut self, curve: &JsVolCube) {
        self.context_mut()
            .insert_vol_cube_mut(Arc::clone(&curve.inner));
    }

    /// Attach the FX matrix used for currency conversion (Rust `MarketContext::insert_fx_mut`).
    ///
    /// @returns This context, updated in place, so calls can be chained.
    /// @param fx - FX matrix to attach; it replaces any matrix already attached and is shared, so later `setQuotes` calls on it are visible here.
    #[wasm_bindgen(js_name = insertFx)]
    pub fn insert_fx(&mut self, fx: &JsFxMatrix) {
        self.context_mut().insert_fx_mut(Arc::clone(&fx.inner));
    }

    /// Store a numeric equity spot with its per-share currency basis.
    ///
    /// @param id - Exact security, listing and share-class key replacing any prior scalar.
    /// @param value - Finite nonnegative spot per share in major currency units, retained as binary64.
    /// @param currency - ISO 4217 quotation currency for one share.
    /// @returns This context, updated in place, so calls can be chained.
    /// @throws TypeError for mismatched argument types or FinstackError for invalid keys, currencies or spots.
    #[wasm_bindgen(js_name = insertEquityQuote)]
    pub fn insert_equity_quote(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] value: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    ) -> Result<(), JsValue> {
        self.context_mut()
            .insert_equity_quote(
                &js_string(&id, "id")?,
                js_f64(&value, "value")?,
                crate::utils::input::js_currency(&currency, "currency")?,
            )
            .map(|_| ())
            .map_err(to_js_err)
    }

    /// Store a `Money` scalar under `id` (raw helper for the `insertPrice` facade).
    #[wasm_bindgen(skip_typescript, js_name = insertPriceMoney)]
    pub fn insert_price_money(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        value: &JsMoney,
        #[wasm_bindgen(unchecked_optional_param_type = "string | null")] currency: Option<JsValue>,
    ) -> Result<(), JsValue> {
        let id = js_string(&id, "id")?;
        if let Some(ccy) = js_opt_currency(currency.as_ref(), "currency")?
            && ccy != value.inner.currency()
        {
            return Err(to_js_err(finstack_quant_core::Error::Validation(format!(
                "currency argument ({ccy}) does not match Money currency ({})",
                value.inner.currency()
            ))));
        }
        self.context_mut()
            .insert_price_mut(id, MarketScalar::price(value.inner));
        Ok(())
    }

    /// Store a numeric or decimal-string market scalar under `id` (raw helper
    /// for the `insertPrice` facade).
    #[wasm_bindgen(skip_typescript, js_name = insertPriceScalar)]
    pub fn insert_price_scalar(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] value: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string | null")] currency: Option<JsValue>,
    ) -> Result<(), JsValue> {
        let id = js_string(&id, "id")?;
        let currency = js_opt_currency(currency.as_ref(), "currency")?;
        let scalar = if let Some(text) = value.as_string() {
            let Some(ccy) = currency else {
                return Err(crate::utils::input::invalid_type(
                    "value",
                    "decimal string requires a currency code; unitless scalars must be numbers",
                ));
            };
            finstack_quant_core::money::Money::from_decimal_str(&text, ccy)
                .map(MarketScalar::price)
                .map_err(to_js_err)?
        } else {
            MarketScalar::from_parts(js_f64(&value, "value")?, currency).map_err(to_js_err)?
        };
        self.context_mut().insert_price_mut(id, scalar);
        Ok(())
    }

    /// Resolve the named or homogeneous pool and its curves before replacing the stored index.
    ///
    /// @param state - Credit index ID, curve IDs and composition. Named members supply fractional recoveries and weights.
    /// @returns The updated context for chaining.
    /// @throws FinstackError for invalid composition, missing or mismatched curve references, or conflicting correlation bindings.
    #[wasm_bindgen(js_name = insertCreditIndexState)]
    pub fn insert_credit_index_state(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.core.CreditIndexState")] state: JsValue,
    ) -> Result<(), JsValue> {
        let state = from_js_json(&state, "state")?;
        self.context_mut()
            .insert_credit_index_state(&state)
            .map_err(to_js_err)
    }

    /// Store credit-index market data (Rust `MarketContext::insert_credit_index_mut`).
    ///
    /// @returns This context, updated in place, so calls can be chained.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `validation`) if the constituent count, recovery or issuer coverage is
    /// invalid, or a curve the index needs is absent or of the wrong type.
    /// @param id - Identifier of the index, such as `"CDX-IG-43"`.
    /// @param data - Constituent count, recovery, index hazard curve and base-correlation curve of the index.
    #[wasm_bindgen(js_name = insertCreditIndex)]
    pub fn insert_credit_index(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        data: &JsCreditIndexData,
    ) -> Result<(), JsValue> {
        let id = js_string(&id, "id")?;
        self.context_mut()
            .insert_credit_index_mut(id, (*data.inner).clone())
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Store a scalar time series under its own id (Rust `MarketContext::insert_series_mut`).
    ///
    /// @returns This context, updated in place, so calls can be chained.
    /// @param series - Series to store; one with the same id is replaced.
    #[wasm_bindgen(js_name = insertSeries)]
    pub fn insert_series(&mut self, series: &JsScalarTimeSeries) {
        self.context_mut().insert_series_mut(series.inner.clone());
    }

    /// Store historical observations under a contractual fixing identifier.
    ///
    /// @param indexId - Trimmed contractual index name without the FIXING prefix.
    /// @param series - Dated observations. Rate fixings are decimal rates. A copy
    ///   is stored under the derived key, replacing any existing series there.
    /// @throws Error with kind `validation` for an empty, untrimmed, or prefixed index name.
    /// @returns The same MarketContext with the input stored, for chaining in the public facade.
    #[wasm_bindgen(js_name = insertFixing)]
    pub fn insert_fixing(
        &mut self,
        #[wasm_bindgen(js_name = "indexId", unchecked_param_type = "string")] index_id: JsValue,
        series: &JsScalarTimeSeries,
    ) -> Result<(), JsValue> {
        let index_id = js_string(&index_id, "indexId")?;
        self.context_mut()
            .insert_fixing(&index_id, series.inner.clone())
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Return a market snapshot with the specified benchmarks marked as published on the valuation date.
    ///
    /// @param asOf - Calendar release date as an ISO YYYY-MM-DD string.
    /// @param indexIds - Exact contractual benchmark IDs without a FIXING: prefix. The list replaces the snapshot's publication markers. An empty list selects the pre-release cutoff.
    /// @returns A new market snapshot with same-day releases marked. Supply the observed values separately through insertFixing.
    /// @throws If asOf is invalid or an index ID is empty, untrimmed or prefixed with FIXING: (kind validation), or an argument has the wrong type (kind invalid_type).
    #[wasm_bindgen(js_name = withPublishedFixings)]
    pub fn with_published_fixings(
        &self,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(js_name = "indexIds", unchecked_param_type = "readonly string[]")] index_ids: JsValue,
    ) -> Result<Self, JsValue> {
        self.inner()
            .clone()
            .with_published_fixings(
                js_date(&as_of, "asOf")?,
                js_string_seq(&index_ids, "indexIds")?,
            )
            .map(Self::from_inner)
            .map_err(to_js_err)
    }

    /// Check whether the specified benchmark release was marked as published on the valuation date.
    ///
    /// @param indexId - Exact contractual benchmark identifier, such as USD-SOFR.
    /// @param asOf - Calendar release date as an ISO YYYY-MM-DD string.
    /// @returns True when the snapshot marks the benchmark as published on that date, independently of whether the corresponding observation is present.
    /// @throws If asOf is invalid (kind validation) or an argument is not a string (kind invalid_type).
    #[wasm_bindgen(js_name = getFixingPublished)]
    pub fn get_fixing_published(
        &self,
        #[wasm_bindgen(js_name = "indexId", unchecked_param_type = "string")] index_id: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<bool, JsValue> {
        Ok(self
            .inner
            .get_fixing_published(&js_string(&index_id, "indexId")?, js_date(&as_of, "asOf")?))
    }

    /// Store an inflation index under its own id (Rust
    /// `MarketContext::insert_inflation_index_mut`).
    ///
    /// @returns This context, updated in place, so calls can be chained.
    /// @param index - Inflation index to store; one with the same id is replaced.
    #[wasm_bindgen(js_name = insertInflationIndex)]
    pub fn insert_inflation_index(&mut self, index: &JsInflationIndex) {
        self.context_mut()
            .insert_inflation_index_mut(Arc::clone(&index.inner));
    }

    /// Attach a tagged tree of market data, so scenarios can select by tag
    /// (Rust `MarketContext::set_hierarchy`).
    ///
    /// A scenario operation with a hierarchy target finds its curves, surfaces
    /// or prices in this tree instead of naming them, for example every curve
    /// tagged `currency = "USD"`. The market data itself does not change, and
    /// inserting or replacing a curve later keeps the tags.
    ///
    /// @param hierarchy - `{ roots: [{ name, node }] }`, replacing any hierarchy already attached. Each node may hold `tags` (names and text values, matched exactly), `children` (further `{ name, node }` entries) and `targets` (`{ kind, id }` with a `kind` such as `"discount_curve"`, `"forward_curve"`, `"hazard_curve"` or `"vol_surface"`). Target ids are not checked against this market here; a scenario that selects an absent id fails when applied.
    /// @returns This context, updated in place, so calls can be chained.
    /// @throws `TypeError` (kind `invalid_type`) if `hierarchy` is neither a plain object nor a JSON string; `FinstackError` (kind `validation`) if the tree has an unknown key or target `kind`, a blank node name or one containing `/`, a repeated sibling name, a blank tag name, or a target listed more than once. The context is unchanged on error.
    /// @example
    /// ```typescript
    /// import init, { core } from "finstack-quant-wasm";
    /// await init();
    /// const market = new core.MarketContext();
    /// market.insert(core.DiscountCurve.flat("USD-OIS", "2025-01-02", 0.04, "act_365f"));
    /// market.setHierarchy({
    ///   roots: [
    ///     {
    ///       name: "Rates",
    ///       node: {
    ///         tags: { currency: "USD" },
    ///         targets: [{ kind: "discount_curve", id: "USD-OIS" }],
    ///       },
    ///     },
    ///   ],
    /// });
    /// console.log(market.hierarchy?.roots[0].node.tags); // { currency: "USD" }
    /// ```
    #[wasm_bindgen(js_name = setHierarchy)]
    pub fn set_hierarchy(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "MarketDataHierarchy | string")] hierarchy: JsValue,
    ) -> Result<(), JsValue> {
        let hierarchy = from_js_json(&hierarchy, "hierarchy")?;
        self.context_mut().set_hierarchy(hierarchy);
        Ok(())
    }

    /// Look up a discount curve by id (Rust `MarketContext::get_discount`).
    ///
    /// @returns The stored `DiscountCurve`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getDiscount)]
    pub fn get_discount(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsDiscountCurve, JsValue> {
        self.inner
            .get_discount(js_string(&id, "id")?)
            .map(|inner| JsDiscountCurve { inner })
            .map_err(to_js_err)
    }

    /// Resolve the source that discounts cash flows under the supplied ID.
    /// @param id - Identifier of a stored discount curve or parametric yield curve.
    /// @returns A discounting handle sharing the calibrated market source.
    /// @throws FinstackError for a missing source or a curve with the wrong role.
    #[wasm_bindgen(js_name = getDiscounting)]
    pub fn get_discounting(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsDiscounting, JsValue> {
        self.inner
            .get_discounting(js_string(&id, "id")?)
            .map(|inner| JsDiscounting { inner })
            .map_err(to_js_err)
    }

    /// Look up a forward curve by id (Rust `MarketContext::get_forward`).
    ///
    /// @returns The stored `ForwardCurve`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getForward)]
    pub fn get_forward(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsForwardCurve, JsValue> {
        self.inner
            .get_forward(js_string(&id, "id")?)
            .map(|inner| JsForwardCurve { inner })
            .map_err(to_js_err)
    }

    /// Look up a hazard curve by id (Rust `MarketContext::get_hazard`).
    ///
    /// @returns The stored `HazardCurve`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getHazard)]
    pub fn get_hazard(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsHazardCurve, JsValue> {
        self.inner
            .get_hazard(js_string(&id, "id")?)
            .map(|inner| JsHazardCurve { inner })
            .map_err(to_js_err)
    }

    /// Look up a base-correlation curve by id (Rust `MarketContext::get_base_correlation`).
    ///
    /// @returns The stored `BaseCorrelationCurve`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getBaseCorrelation)]
    pub fn get_base_correlation(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsBaseCorrelationCurve, JsValue> {
        self.inner
            .get_base_correlation(js_string(&id, "id")?)
            .map(JsBaseCorrelationCurve::from_inner)
            .map_err(to_js_err)
    }

    /// Look up a inflation curve by id (Rust `MarketContext::get_inflation_curve`).
    ///
    /// @returns The stored `InflationCurve`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getInflationCurve)]
    pub fn get_inflation_curve(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsInflationCurve, JsValue> {
        self.inner
            .get_inflation_curve(js_string(&id, "id")?)
            .map(JsInflationCurve::from_inner)
            .map_err(to_js_err)
    }

    /// Look up a price curve (kind `"price"`) by id (Rust `MarketContext::get_price_curve`).
    ///
    /// @returns The stored `PriceCurve`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getPriceCurve)]
    pub fn get_price_curve(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsPriceCurve, JsValue> {
        self.inner
            .get_price_curve(js_string(&id, "id")?)
            .map(JsPriceCurve::from_inner)
            .map_err(to_js_err)
    }

    /// Look up a volatility-index curve (a `PriceCurve` of kind `"vol_index"`) by id (Rust `MarketContext::get_vol_index_curve`).
    ///
    /// @returns The stored `PriceCurve`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getVolIndexCurve)]
    pub fn get_vol_index_curve(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsPriceCurve, JsValue> {
        self.inner
            .get_vol_index_curve(js_string(&id, "id")?)
            .map(JsPriceCurve::from_inner)
            .map_err(to_js_err)
    }

    /// Look up a inflation index by id (Rust `MarketContext::get_inflation_index`).
    ///
    /// @returns The stored `InflationIndex`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getInflationIndex)]
    pub fn get_inflation_index(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsInflationIndex, JsValue> {
        self.inner
            .get_inflation_index(js_string(&id, "id")?)
            .map(JsInflationIndex::from_inner)
            .map_err(to_js_err)
    }

    /// Look up a volatility surface by id (Rust `MarketContext::get_surface`).
    ///
    /// @returns The stored `VolSurface`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getSurface)]
    pub fn get_surface(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsVolSurface, JsValue> {
        self.inner
            .get_surface(js_string(&id, "id")?)
            .map(JsVolSurface::from_inner)
            .map_err(to_js_err)
    }

    /// Look up a FX delta-quoted volatility surface by id (Rust `MarketContext::get_fx_delta_vol_surface`).
    ///
    /// @returns The stored `FxDeltaVolSurface`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getFxDeltaVolSurface)]
    pub fn get_fx_delta_vol_surface(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsFxDeltaVolSurface, JsValue> {
        self.inner
            .get_fx_delta_vol_surface(js_string(&id, "id")?)
            .map(|inner| JsFxDeltaVolSurface { inner })
            .map_err(to_js_err)
    }

    /// Look up a SABR volatility cube by id (Rust `MarketContext::get_vol_cube`).
    ///
    /// @returns The stored `VolCube`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getVolCube)]
    pub fn get_vol_cube(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsVolCube, JsValue> {
        self.inner
            .get_vol_cube(js_string(&id, "id")?)
            .map(|inner| JsVolCube { inner })
            .map_err(to_js_err)
    }

    /// Look up a credit-index data by id (Rust `MarketContext::get_credit_index`).
    ///
    /// @returns The stored `CreditIndexData`; it shares the context's data.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no such item is stored under `id`.
    /// @param id - Identifier the item was inserted under.
    #[wasm_bindgen(js_name = getCreditIndex)]
    pub fn get_credit_index(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsCreditIndexData, JsValue> {
        self.inner
            .get_credit_index(js_string(&id, "id")?)
            .map(JsCreditIndexData::from_inner)
            .map_err(to_js_err)
    }

    /// Look up a market scalar by id (Rust `MarketContext::get_price`).
    ///
    /// @returns A plain `MarketScalar` object. Generic levels use `{ unitless: number }`,
    /// native equity spots use `{ equity_quote: { value, currency } }` and
    /// monetary prices use `{ price: { amount, currency } }`.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no scalar is stored under `id`.
    /// @param id - Identifier the scalar was inserted under.
    #[wasm_bindgen(js_name = getPrice, unchecked_return_type = "MarketScalar")]
    pub fn get_price(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsValue, JsValue> {
        let scalar = self
            .inner
            .get_price(js_string(&id, "id")?)
            .map_err(to_js_err)?;
        to_js_value(scalar)
    }

    /// Copy the market context for independent mutation.
    ///
    /// @returns A separate handle with the same market state and an independent
    /// snapshot of any attached FX matrix. Quote updates affect only their own context.
    /// @throws `FinstackError` if the FX provider cannot supply a coherent quote snapshot.
    pub fn copy(&self) -> Result<Self, JsValue> {
        self.inner.copy().map(Self::from_inner).map_err(to_js_err)
    }

    /// Return stored scalar inputs keyed by their market lookup identifiers.
    ///
    /// @returns A record of monetary prices, qualified numeric equity quotes and unitless scalars in wire form.
    /// @throws Error if the scalar values cannot be converted to JavaScript.
    #[wasm_bindgen(unchecked_return_type = "Record<string, MarketScalar>")]
    pub fn prices(&self) -> Result<JsValue, JsValue> {
        let values: std::collections::BTreeMap<_, _> = self
            .inner
            .prices()
            .map(|(id, scalar)| (id.as_str(), scalar))
            .collect();
        to_js_value(&values)
    }

    /// Look up a scalar time series by id (Rust `MarketContext::get_series`).
    ///
    /// @returns A copy of the stored `ScalarTimeSeries`.
    /// @throws `TypeError` if `id` is not a string; `FinstackError` (kind
    /// `not_found`) if no series is stored under `id`.
    /// @param id - Identifier the series was inserted under.
    #[wasm_bindgen(js_name = getSeries)]
    pub fn get_series(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsScalarTimeSeries, JsValue> {
        self.inner
            .get_series(js_string(&id, "id")?)
            .map(|series| JsScalarTimeSeries {
                inner: series.clone(),
            })
            .map_err(to_js_err)
    }

    /// The attached FX matrix, required (Rust `MarketContext::fx_required`).
    ///
    /// @returns The attached `FxMatrix`; it shares the context's quotes.
    /// @throws `FinstackError` (kind `not_found`) if no FX matrix is attached.
    #[wasm_bindgen(js_name = fxRequired)]
    pub fn fx_required(&self) -> Result<JsFxMatrix, JsValue> {
        self.inner
            .fx_required()
            .map(|fx| JsFxMatrix {
                inner: Arc::clone(fx),
            })
            .map_err(to_js_err)
    }

    /// Convert an amount into another currency with the attached FX matrix
    /// (Rust `MarketContext::convert_money`).
    ///
    /// @returns A `ConvertedMoney` holding the converted `amount` in
    /// `targetCurrency` and the applied FX `rate` lookup (`undefined` for a
    /// same-currency input), whose `triangulated` flag records a pivot-derived
    /// rate.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
    /// `not_found`) if no FX matrix is attached or the pair has no rate, or
    /// kind `validation` for a malformed date.
    /// @param amount - Monetary amount to convert.
    /// @param targetCurrency - Destination `Currency` object; an amount already in it is returned unchanged.
    /// @param asOf - ISO-8601 date of the FX rate lookup.
    /// @param policy - Required FX conversion policy handle.
    #[wasm_bindgen(js_name = convertMoney)]
    pub fn convert_money(
        &self,
        amount: &JsMoney,
        #[wasm_bindgen(js_name = "targetCurrency")] target_currency: &JsCurrency,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        policy: &JsFxConversionPolicy,
    ) -> Result<JsConvertedMoney, JsValue> {
        let as_of = js_date(&as_of, "asOf")?;
        self.inner
            .convert_money(amount.inner, target_currency.inner, as_of, policy.inner)
            .map(|inner| JsConvertedMoney { inner })
            .map_err(to_js_err)
    }

    /// Whether any market data is stored under an id (Rust `MarketContext::contains`).
    ///
    /// @returns `true` when a curve, surface, price, series, index, dividend
    /// schedule is registered under `id`.
    /// @throws `TypeError` if `id` is not a string.
    /// @param id - Identifier to look for.
    #[wasm_bindgen(js_name = contains)]
    pub fn contains(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<bool, JsValue> {
        Ok(self.inner.contains(js_string(&id, "id")?))
    }

    /// Identifiers of every stored curve.
    ///
    /// @returns Curve ids in sorted order; surfaces, prices and series are not listed.
    #[wasm_bindgen(js_name = curveIds)]
    pub fn curve_ids(&self) -> Vec<String> {
        self.inner
            .curve_ids()
            .into_iter()
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    /// Whether the context holds no market data at all (`len() === 0`).
    ///
    /// @returns `true` for a context with nothing inserted (no curves,
    /// surfaces, scalars, series, indices, dividends or FX).
    #[wasm_bindgen(js_name = isEmpty)]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Number of stored market-data objects (Rust `MarketContext::len`).
    ///
    /// @returns The count of curves, surfaces, cubes, scalars, series,
    /// inflation and credit indices, dividend schedules, FX delta-vol surfaces, plus one for an attached FX matrix.
    #[wasm_bindgen(js_name = len)]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Counts of the stored market data (Rust `MarketContext::stats`).
    ///
    /// @returns A plain object with `curve_counts` (count per curve type),
    /// `total_curves`, `has_fx`, `surface_count`, `vol_cube_count`,
    /// `price_count`, `series_count`, `inflation_index_count`,
    /// `credit_index_count`, `dividend_schedule_count` and
    /// `fx_delta_vol_surface_count`.
    /// @throws If the counts cannot be converted (not expected).
    #[wasm_bindgen(js_name = stats, unchecked_return_type = "ContextStats")]
    pub fn stats(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.stats())
    }

    /// A copy of the context with term structures conditioned to
    /// `referenceDate` (Rust `MarketContext::condition`).
    ///
    /// Re-anchors discount, forward, hazard and parametric curves onto
    /// `referenceDate` while keeping frozen inflation/price/basis/correlation
    /// curves, FX matrices, surfaces, scalars, series and indices intact.
    ///
    /// @returns A new `MarketContext`; this context is unchanged.
    /// @throws `TypeError` if `referenceDate` is not a string; `FinstackError`
    /// (kind `validation`) for a malformed date, if a curve rejects the anchor
    /// or cannot normalize under its extrapolation policy, or a bound credit
    /// index fails to rebind.
    /// @param referenceDate - ISO-8601 valuation anchor date for conditioned curves.
    #[wasm_bindgen(js_name = condition)]
    pub fn condition(
        &self,
        #[wasm_bindgen(js_name = "referenceDate", unchecked_param_type = "string")]
        reference_date: JsValue,
    ) -> Result<JsMarketContext, JsValue> {
        let reference_date = js_date(&reference_date, "referenceDate")?;
        self.inner
            .condition(reference_date)
            .map(|context| JsMarketContext {
                inner: Arc::new(context),
            })
            .map_err(to_js_err)
    }

    /// Insert or replace a complete stochastic-volatility parameter block (mirrors Rust `MarketContext::insert_stochastic_vol_model_mut`).
    /// @param model - Complete `StochasticVolModel` object or JSON string (`heston`, `rough_heston`, or `rough_bergomi` with underlying, origin date, and model clock).
    /// @returns This context, updated in place, so calls can be chained.
    /// @throws Error - Throws with kind `validation` if `model` is malformed, its underlying is blank, or parameters lie outside the admissible domain.
    #[wasm_bindgen(js_name = insertStochasticVolModel)]
    pub fn insert_stochastic_vol_model(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.core.StochasticVolModel | string")]
        model: JsValue,
    ) -> Result<(), JsValue> {
        let model: finstack_quant_core::market_data::context::StochasticVolModel =
            from_js_json(&model, "model")?;
        self.context_mut()
            .insert_stochastic_vol_model_mut(model)
            .map_err(to_js_err)
    }

    /// Retrieve a stored stochastic-volatility parameter block by model family and underlying (mirrors Rust `MarketContext::get_stochastic_vol_model`).
    /// @param model - Stochastic-volatility model family (`"heston"`, `"rough_heston"`, or `"rough_bergomi"`).
    /// @param underlying - Underlying identifier scoping the parameter block (e.g. `"SPX"`).
    /// @returns The matching `StochasticVolModel` plain object.
    /// @throws Error - Throws with kind `not_found` when no block is installed for `(model, underlying)`, kind `validation` for an unknown model kind, and kind `invalid_type` for a non-string argument.
    #[wasm_bindgen(js_name = getStochasticVolModel, unchecked_return_type = "generated.core.StochasticVolModel")]
    pub fn get_stochastic_vol_model(
        &self,
        #[wasm_bindgen(unchecked_param_type = "'heston' | 'rough_heston' | 'rough_bergomi'")]
        model: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] underlying: JsValue,
    ) -> Result<JsValue, JsValue> {
        let kind: finstack_quant_core::market_data::context::StochasticVolModelKind =
            crate::utils::wire::js_wire(&model, "model")?;
        let underlying = js_string(&underlying, "underlying")?;
        let stored = self
            .inner
            .get_stochastic_vol_model(kind, &underlying)
            .map_err(to_js_err)?;
        to_js_value(stored)
    }
}

impl JsMarketContext {
    /// Wrap a Rust `MarketContext` produced by a binding (crate-internal).
    pub(crate) fn from_inner(inner: MarketContext) -> Self {
        Self {
            inner: Arc::new(inner),
        }
    }
}

/// Result of `MarketContext.convertMoney` (Rust `ConvertedMoney`): the
/// converted amount and the FX rate lookup it used.
///
/// `rate` is `undefined` when the input was already in the target currency;
/// otherwise its `triangulated` flag records whether the rate was derived
/// through a pivot currency. Instances come from `MarketContext.convertMoney`
/// or `ConvertedMoney.fromJson`.
///
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// const fx = new core.FxMatrix(null); // no pivot: direct quotes only
/// fx.setQuotes([["EUR", "USD", 1.1]]);
/// const market = new core.MarketContext();
/// market.insertFx(fx);
/// const usd = new core.Currency("USD");
/// const converted = market.convertMoney(new core.Money(100, new core.Currency("EUR")), usd, "2025-01-02", core.FxConversionPolicy.cashflowDate());
/// converted.rate?.triangulated; // false
/// ```
///
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// const fx = new core.FxMatrix(null); // no pivot: direct quotes only
/// fx.setQuotes([["EUR", "USD", 1.1]]);
/// const market = new core.MarketContext();
/// market.insertFx(fx);
/// const usd = new core.Currency("USD");
/// const converted = market.convertMoney(new core.Money(100, new core.Currency("EUR")), usd, "2025-01-02", core.FxConversionPolicy.cashflowDate());
/// console.log(converted.amount.amount, converted.rate?.triangulated);
/// ```
#[wasm_bindgen(js_name = ConvertedMoney)]
pub struct JsConvertedMoney {
    inner: ConvertedMoney,
}

wasm_getters!(JsConvertedMoney, ConvertedMoney |s| {
    /// The amount in the target currency.
    ///
    /// @returns The converted `Money`.
    amount -> JsMoney = JsMoney {
        inner: s.inner.amount,
    };
    /// The FX rate lookup behind the conversion.
    ///
    /// @returns The applied `FxRateResult`, or `undefined` for a same-currency input.
    rate -> Option<JsFxRateResult> = s.inner
        .rate
        .clone()
        .map(|inner| JsFxRateResult { inner });
});

json_round_trip!(JsConvertedMoney, ConvertedMoney);
