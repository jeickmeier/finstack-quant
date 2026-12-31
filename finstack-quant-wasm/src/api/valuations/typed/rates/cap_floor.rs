//! Typed `CapFloor` and `CapFloorBuilder` WASM bindings.

use crate::api::core::dates::{JsDayCount, JsTenor};
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed wrapper for the Rust `CapFloor` instrument (interest-rate cap, floor, caplet or floorlet).
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const capFloor = valuations.instruments.CapFloor.example();
    /// console.log(capFloor.id, capFloor.toDict());
    /// capFloor.free();
    /// ```
    JsCapFloor,
    "CapFloor",
    finstack_quant_valuations::instruments::rates::cap_floor::CapFloor
);

instrument_surface!(
    JsCapFloor,
    "CapFloor",
    JsCapFloorBuilder,
    "generated.valuations.CapFloor"
);

getters!(JsCapFloor, "CapFloor", |i| {
        /// Option type of the cap/floor.
        /// @returns `"cap"`, `"floor"`, `"caplet"` or `"floorlet"`.
        rate_option_type as rateOptionType: "generated.valuations.CapFloor['rate_option_type']" => json(i.rate_option_type),
        /// Notional amount.
        /// @returns Currency-tagged notional.
        notional as notional: "Money" => money(i.notional),
        /// Strike as a decimal rate.
        /// @returns `0.03` for 3%.
        strike as strike: "number" => dec(i.strike),
        /// Contractual margin added to the index, in basis points.
        /// @returns `0.0` when unset.
        spread_bp as spreadBp: "number" => dec(i.spread_bp),
        /// Start date of the underlying period.
        /// @returns The start date.
        start_date as startDate: "string" => date(i.start_date),
        /// End date of the underlying period.
        /// @returns The maturity date.
        maturity as maturity: "string" => date(i.maturity),
        /// Payment frequency.
        /// @returns The payment tenor.
        frequency as frequency: "Tenor" => tenor(i.frequency),
        /// Accrual day-count convention.
        /// @returns The day count.
        day_count as dayCount: "DayCount" => day_count(i.day_count),
        /// Stub-period handling rule for the schedule.
        /// @returns Stub rule serde name (`"none"`, `"short_front"`, ...).
        stub as stub: "NonNullable<generated.valuations.CapFloor['stub']>" => json(i.stub),
        /// Business day convention (serde string).
        /// @returns `"modified_following"` unless overridden.
        business_day_convention as businessDayConvention: "NonNullable< generated.valuations.CapFloor['business_day_convention'] >" => json(i.business_day_convention),
        /// Holiday calendar identifier.
        /// @returns Calendar id, or `null`.
        calendar_id as calendarId: "string | null" => opt_text(i.calendar_id),
        /// Discount curve identifier.
        /// @returns Curve id used for discounting.
        discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
        /// Forward curve identifier.
        /// @returns Curve id used to project the index.
        forward_curve_id as forwardCurveId: "string" => text(i.forward_curve_id),
        /// Get the contractual rate index for Hull-White calibration lookup.
        /// @returns The explicit index, or null to use the projection curve identifier.
        index_id as indexId: "string | null" => opt_text(i.index_id),
        /// Volatility surface identifier.
        /// @returns Surface id looked up in the market context.
        vol_surface_id as volSurfaceId: "string" => text(i.vol_surface_id),
        /// Volatility convention.
        /// @returns `"lognormal"`, `"shifted_lognormal"` or `"normal"`.
        vol_type as volType: "NonNullable<generated.valuations.CapFloor['vol_type']>" => json(i.vol_type),
        /// Displacement shift for shifted-lognormal pricing.
        /// @returns Non-negative shift; `0.0` when unset.
        vol_shift as volShift: "NonNullable<generated.valuations.CapFloor['vol_shift']>" => json(i.vol_shift),
        /// Overnight (RFR) coupon convention in serde form.
        /// @returns The convention plain object, or `null`.
        overnight_coupon as overnightCoupon: "NonNullable<generated.valuations.CapFloor['overnight_coupon']> | null" => json(i.overnight_coupon),
        /// Dated premium paid by the holder.
        /// @returns `(payment_date, amount)` or `null`.
        premium as premium: "[string, Money] | null" => dated_money(i.premium),
        /// Canonical model key used when `model="default"` is passed to `price`.
        /// @returns Registered model key such as `"discounting"` or `"black76"`.
        default_model as defaultModel: "string" => text(Instrument::default_model(i)),
        /// Expiry date exposed by the Rust `Instrument` trait.
        /// @returns The expiry/maturity date, or `null` when the instrument type reports none.
        expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
});

common_getters!(JsCapFloor, "CapFloor");
to_builder_method!(
    /// Seed an independent builder from the complete cap/floor contract.
    /// @returns Builder carrying strikes, schedule conventions, curves and overrides.
    JsCapFloor,
    "CapFloor",
    JsCapFloorBuilder
);

factories!(JsCapFloor, "CapFloor", finstack_quant_valuations::instruments::rates::cap_floor::CapFloor, {
        /// Canonical 5-year USD 3% cap (mirrors Rust `CapFloor::example`): quarterly ACT/360 on `USD-SOFR-3M` discounted on `USD-OIS` with vol surface `USD-CAPFLOOR-VOL`.
        /// @returns The example cap.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example as example,
});

builder_class!(
    /// Fluent builder for `CapFloor`; one setter per Rust `FinancialBuilder` setter.
    ///
    /// Every setter returns the builder, so calls chain; `build()` validates
    /// and consumes it.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const builder = valuations.instruments.CapFloor.builder();
    /// console.log(typeof builder.build);
    /// builder.free();
    /// ```
    JsCapFloorBuilder,
    "CapFloorBuilder",
    finstack_quant_valuations::instruments::rates::cap_floor::CapFloorBuilder,
    JsCapFloor,
    |b| b.build()
);

setters!(JsCapFloorBuilder, "CapFloorBuilder", {
        /// Set the instrument identifier.
        /// @param value - Instrument identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        id as id: "string" => id,
        /// Set the option type.
        /// @param value - Option type (serde string). `"cap"`/`"floor"` price a series of caplets/floorlets, `"caplet"`/`"floorlet"` a single period.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        rate_option_type as rateOptionType: "generated.valuations.CapFloor['rate_option_type']" => js_wire,
        /// Set the strike rate of every caplet/floorlet.
        /// @param value - Strike rate as a decimal (`0.05` = 5%).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        strike as strike: "number" => dec,
        /// Set the contractual margin added to the referenced rate.
        /// @param value - Margin in basis points (`10` = 10bp), added after projecting the index.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        spread_bp as spreadBp: "number" => dec,
        /// Set the start date of the underlying period.
        /// @param value - Start date of the underlying period as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        start_date as startDate: "string" => js_date,
        /// Set the end date of the underlying period.
        /// @param value - End date of the underlying period as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        maturity as maturity: "string" => js_date,
        /// Set the stub rule.
        /// @param value - Stub rule (serde string). Default `"short_front"`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        stub as stub: "NonNullable<generated.valuations.CapFloor['stub']>" => js_wire,
        /// Set the business day convention.
        /// @param value - Business day convention (serde string). Default `"modified_following"`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        business_day_convention as businessDayConvention: "NonNullable<generated.valuations.CapFloor['business_day_convention']>" => js_wire,
        /// Set the holiday calendar identifier for schedule and roll conventions.
        /// @param value - Holiday calendar identifier for schedule and roll conventions.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        calendar_id as calendarId: "string" => id,
        /// Set the discount curve identifier.
        /// @param value - Discount curve identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        discount_curve_id as discountCurveId: "string" => id,
        /// Set the forward curve identifier.
        /// @param value - Forward curve identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        forward_curve_id as forwardCurveId: "string" => id,
        /// Set the contractual rate index for Hull-White calibration lookup.
        /// @param value - Rate index identifier, for example EUR-EURIBOR-6M.
        /// @returns This builder for chaining.
        /// @throws Error for an invalid field or consumed builder.
        index_id as indexId: "string" => id,
        /// Set the volatility surface identifier.
        /// @param value - Volatility surface identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        vol_surface_id as volSurfaceId: "string" => id,
        /// Set the volatility type convention.
        /// @param value - Volatility type convention (serde string). Must match the configured surface; `"auto"` (the default when unset) follows source convention and displacement metadata. Normal quotes use decimal rate units; Black quotes use dimensionless annual volatility. Incompatible model/source conventions throw `FinstackError` (kind `validation`).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        vol_type as volType: "NonNullable<generated.valuations.CapFloor['vol_type']>" => js_wire,
        /// Set the displacement shift used for shifted-lognormal pricing.
        /// @param value - Displacement added to forward and strike; must be non-negative.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        vol_shift as volShift: "number" => js_f64,
        /// Set the overnight (RFR) coupon convention for compounded caplets.
        /// @param value - Rust `OvernightCouponConvention` in serde form (plain object or JSON string), e.g. `{"compounding": {"compounded_in_arrears": {"lookback_days": 0}}, "payment_lag_days": 2}`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        overnight_coupon as overnightCoupon: "NonNullable<generated.valuations.CapFloor['overnight_coupon']>" => from_js_json,
});

common_setters!(JsCapFloorBuilder, "CapFloorBuilder");

handle_setters!(JsCapFloorBuilder, "CapFloorBuilder", {
        /// Set the notional amount.
        /// @param value - Notional amount, as a `Money` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        notional as notional => JsMoney,
        /// Set the payment frequency.
        /// @param value - Payment frequency, as a `Tenor` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        frequency as frequency => JsTenor,
        /// Set the day count convention.
        /// @param value - Day count convention, as a `DayCount` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        day_count as dayCount => JsDayCount,
});

dated_money_setter!(
    JsCapFloorBuilder,
    "CapFloorBuilder",
    /// Set the option premium paid on a given date.
    /// @param paymentDate - Premium payment date as an ISO-8601 string.
    /// @param amount - Premium amount; its currency must match the notional currency.
    /// @returns The builder, for chaining.
    /// @throws Error - Throws with kind `validation` if `paymentDate` is malformed or the builder was already consumed by `build()`, and kind `invalid_type` if `paymentDate` is not a string.
    premium
);

#[wasm_bindgen(js_class = CapFloor)]
impl JsCapFloor {
    /// Solve for the implied volatility reproducing a single-period caplet or floorlet premium.
    ///
    /// Mirrors Rust `CapFloor::implied_vol`. Only single-period `caplet`/`floorlet` instruments are supported; multi-period caps/floors reject with a validation error.
    /// @param marketJson - Canonical market-context JSON (string or plain object) supplying discount and forward curves.
    /// @param asOf - ISO-8601 valuation date strictly before the option expiry.
    /// @param targetPrice - Observed option premium as a `Money` handle in the caplet/floorlet currency.
    /// @param controls - `IvControls` object or JSON text controlling bracket, tolerances and iteration cap.
    /// @returns Annualized decimal implied volatility under the instrument's `volType` convention (lognormal/shifted-lognormal or normal).
    /// @throws Error - Throws with kind `not_found` if required curves are missing, kind `validation` if the instrument is multi-period or an input is malformed, and kind `computation` if the root search fails.
    #[wasm_bindgen(js_name = impliedVol)]
    pub fn implied_vol(
        &self,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(js_name = "targetPrice")] target_price: &JsMoney,
        #[wasm_bindgen(unchecked_param_type = "IvControls | string")] controls: JsValue,
    ) -> Result<f64, JsValue> {
        let market = crate::api::core::market_context::load_market(&market_json, "marketJson")?;
        let as_of = crate::utils::wire::js_date(&as_of, "asOf")?;
        let controls: finstack_quant_models::closed_form::IvControls =
            crate::utils::input::from_js_json(&controls, "controls")?;
        self.inner
            .implied_vol(&market, as_of, target_price.inner, &controls)
            .map_err(crate::utils::to_js_err)
    }
}
