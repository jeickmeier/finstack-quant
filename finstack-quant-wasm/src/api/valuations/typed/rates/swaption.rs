//! Typed `Swaption` and `SwaptionBuilder` WASM bindings.

use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed wrapper for the Rust `Swaption` instrument (European option on a swap).
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const swaption = valuations.instruments.Swaption.example();
    /// console.log(swaption.id, swaption.toDict());
    /// swaption.free();
    /// ```
    JsSwaption,
    "Swaption",
    finstack_quant_valuations::instruments::rates::swaption::Swaption
);

instrument_surface!(
    JsSwaption,
    "Swaption",
    JsSwaptionBuilder,
    "generated.valuations.Swaption"
);

getters!(JsSwaption, "Swaption", |i| {
        /// Option type of the swaption.
        /// @returns `"call"` (payer) or `"put"` (receiver).
        option_type as optionType: "generated.valuations.Swaption['option_type']" => json(i.option_type),
        /// Notional of the underlying swap.
        /// @returns Currency-tagged notional.
        notional as notional: "Money" => money(i.notional),
        /// Option expiry date.
        /// @returns The expiry date.
        expiry as expiry: "string" => date(i.expiry),
        /// Settlement method.
        /// @returns `"physical"` or `"cash"`.
        settlement as settlement: "generated.valuations.Swaption['settlement']" => json(i.settlement),
        /// Cash settlement annuity method (serde string).
        /// @returns `"collateralized_cash_price"` or `"par_yield"`.
        cash_settlement_method as cashSettlementMethod: "generated.valuations.Swaption['cash_settlement_method']" => json(i.cash_settlement_method),
        /// Volatility model.
        /// @returns `"black"` (unshifted), `"shifted_black"` or `"normal"`.
        vol_model as volModel: "generated.valuations.Swaption['vol_model']" => json(i.vol_model),
        /// Volatility surface identifier.
        /// @returns Surface id looked up in the market context.
        vol_surface_id as volSurfaceId: "string" => text(i.vol_surface_id),
        /// Fixed leg of the underlying swap.
        /// @returns The fixed leg.
        underlying_fixed_leg as underlyingFixedLeg: "generated.valuations.Swaption['underlying_fixed_leg']" => json(i.underlying_fixed_leg),
        /// Floating leg of the underlying swap.
        /// @returns The floating leg.
        underlying_float_leg as underlyingFloatLeg: "generated.valuations.Swaption['underlying_float_leg']" => json(i.underlying_float_leg),
        /// SABR parameters (`alpha`, `beta`, `nu`, `rho`, `shift`).
        /// @returns The parameter plain object, or `null`.
        sabr_params as sabrParams: "NonNullable<generated.valuations.Swaption['sabr_params']> | null" => json(i.sabr_params),
        /// Canonical model key used when `model="default"` is passed to `price`.
        /// @returns Registered model key such as `"discounting"` or `"black76"`.
        default_model as defaultModel: "string" => text(Instrument::default_model(i)),
});

common_getters!(JsSwaption, "Swaption");
to_builder_method!(
    /// Seed an independent builder from the complete swaption contract.
    /// @returns Builder carrying option exercise, underlying swap legs, vol inputs and overrides.
    JsSwaption,
    "Swaption",
    JsSwaptionBuilder
);

accessors!(JsSwaption, "Swaption", |i| {
        /// Fixed strike of the underlying swap (mirrors Rust `get_strike`).
        /// @returns Strike as a decimal rate.
        get_strike as getStrike: "number" => dec(i.get_strike()),
        /// Effective date of the underlying swap (mirrors Rust `get_underlying_start_date`).
        /// @returns The underlying start date.
        get_underlying_start_date as getUnderlyingStartDate: "string" => date(i.get_underlying_start_date()),
        /// Maturity of the underlying swap (mirrors Rust `get_underlying_maturity`).
        /// @returns The underlying end date.
        get_underlying_maturity as getUnderlyingMaturity: "string" => date(i.get_underlying_maturity()),
});

factories!(JsSwaption, "Swaption", finstack_quant_valuations::instruments::rates::swaption::Swaption, {
        /// Canonical European 1Yx5Y USD payer swaption (mirrors Rust `Swaption::example`): cash-settled, Black vol, 3% strike on a 5-year swap, vol surface `USD-SWPNVOL`.
        /// @returns The example swaption.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example as example,
});

market_metrics!(JsSwaption, "Swaption", {
        /// Forward swap rate of the underlying (mirrors Rust `Swaption::forward_swap_rate`).
        /// @param marketJson - Canonical market-context JSON (string or plain object) supplying the curves and quotes this instrument needs.
        /// @param asOf - ISO-8601 valuation date.
        /// @returns Par swap rate of the underlying as a decimal.
        /// @throws Error - Throws with kind `not_found` if required market data is missing, kind `validation` if the market JSON or `asOf` is malformed, and kind `computation` if the calculation fails.
        forward_swap_rate as forwardSwapRate,
});

builder_class!(
    /// Fluent builder for `Swaption`; one setter per Rust `FinancialBuilder` setter.
    ///
    /// Every setter returns the builder, so calls chain; `build()` validates
    /// and consumes it.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const builder = valuations.instruments.Swaption.builder();
    /// console.log(typeof builder.build);
    /// builder.free();
    /// ```
    JsSwaptionBuilder,
    "SwaptionBuilder",
    finstack_quant_valuations::instruments::rates::swaption::SwaptionBuilder,
    JsSwaption,
    |b| b.build()
);

setters!(JsSwaptionBuilder, "SwaptionBuilder", {
        /// Set the instrument identifier.
        /// @param value - Instrument identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        id as id: "string" => id,
        /// Set the option type.
        /// @param value - Option type (serde string). `"call"` is a payer, `"put"` a receiver swaption.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        option_type as optionType: "generated.valuations.Swaption['option_type']" => js_wire,
        /// Set the option expiry date.
        /// @param value - Option expiry date as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        expiry as expiry: "string" => js_date,
        /// Set the settlement method.
        /// @param value - Settlement method (serde string).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        settlement as settlement: "generated.valuations.Swaption['settlement']" => js_wire,
        /// Set the cash settlement annuity method (only used when `settlement` is `"cash"`).
        /// @param value - Cash settlement annuity method (only used when `settlement` is `"cash"`) (serde string). `"collateralized_cash_price"` discounts the physical fixed-leg annuity.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        cash_settlement_method as cashSettlementMethod: "generated.valuations.Swaption['cash_settlement_method']" => js_wire,
        /// Set the volatility model used for pricing.
        /// @param value - Unshifted or shifted relative Black volatility or absolute normal volatility. Shifted Black uses the signed source displacement. A shifted scalar requires a displacement in the authored SABR parameters.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        vol_model as volModel: "generated.valuations.Swaption['vol_model']" => js_wire,
        /// Set the volatility surface identifier.
        /// @param value - Volatility surface identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        vol_surface_id as volSurfaceId: "string" => id,
        /// Set the complete fixed leg of the underlying swap.
        /// @param value - Fixed leg of the underlying swap.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        underlying_fixed_leg as underlyingFixedLeg: "generated.valuations.Swaption['underlying_fixed_leg']" => from_js_json,
        /// Set the complete floating leg of the underlying swap.
        /// @param value - Floating leg of the underlying swap.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        underlying_float_leg as underlyingFloatLeg: "generated.valuations.Swaption['underlying_float_leg']" => from_js_json,
        /// Set the SABR volatility model parameters.
        /// @param value - Rust `SabrParameters` in serde form (plain object or JSON string), e.g. `{"alpha": 0.025, "beta": 0.5, "nu": 0.4, "rho": -0.3, "shift": null}`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        sabr_params as sabrParams: "NonNullable<generated.valuations.Swaption['sabr_params']>" => from_js_json,
});

common_setters!(JsSwaptionBuilder, "SwaptionBuilder");

handle_setters!(JsSwaptionBuilder, "SwaptionBuilder", {
        /// Set the notional of the underlying swap.
        /// @param value - Notional of the underlying swap, as a `Money` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        notional as notional => JsMoney,
});

#[wasm_bindgen(js_class = Swaption)]
impl JsSwaption {
    /// Solve for the implied volatility reproducing a European swaption premium.
    ///
    /// Mirrors Rust `Swaption::implied_vol`.
    /// @param marketJson - Canonical market-context JSON (string or plain object) supplying discount and forward curves.
    /// @param asOf - ISO-8601 valuation date strictly before the swaption expiry.
    /// @param targetPremium - Observed total swaption premium as a `Money` handle in the notional currency.
    /// @param controls - `IvControls` object or JSON text controlling bracket, tolerances and iteration cap.
    /// @returns Annualized decimal implied volatility under the swaption's `volModel` convention (Black, shifted Black or Normal).
    /// @throws Error - Throws with kind `not_found` if required curves are missing, kind `validation` if the swaption is expired or an input is malformed, and kind `computation` if the root search fails.
    #[wasm_bindgen(js_name = impliedVol)]
    pub fn implied_vol(
        &self,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(js_name = "targetPremium")] target_premium: &JsMoney,
        #[wasm_bindgen(unchecked_param_type = "IvControls | string")] controls: JsValue,
    ) -> Result<f64, JsValue> {
        let market = crate::api::core::market_context::load_market(&market_json, "marketJson")?;
        let as_of = crate::utils::wire::js_date(&as_of, "asOf")?;
        let controls: finstack_quant_models::closed_form::IvControls =
            crate::utils::input::from_js_json(&controls, "controls")?;
        self.inner
            .implied_vol(&market, as_of, target_premium.inner, &controls)
            .map_err(crate::utils::to_js_err)
    }
}
