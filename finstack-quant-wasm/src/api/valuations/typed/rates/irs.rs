//! Typed `InterestRateSwap` and `InterestRateSwapBuilder` WASM bindings.

use crate::api::core::money::JsMoney;
use crate::utils::to_js_err;
use finstack_quant_valuations::instruments::Instrument;
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed wrapper for the Rust `InterestRateSwap` instrument (fixed-for-floating swap).
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const interestRateSwap = valuations.instruments.InterestRateSwap.example();
    /// console.log(interestRateSwap.id, interestRateSwap.toDict());
    /// interestRateSwap.free();
    /// ```
    JsInterestRateSwap,
    "InterestRateSwap",
    finstack_quant_valuations::instruments::rates::irs::InterestRateSwap
);

instrument_surface!(
    JsInterestRateSwap,
    "InterestRateSwap",
    JsInterestRateSwapBuilder,
    "generated.valuations.InterestRateSwap"
);

getters!(JsInterestRateSwap, "InterestRateSwap", |i| {
        /// Notional shared by both legs.
        /// @returns Currency-tagged notional.
        notional as notional: "Money" => money(i.notional),
        /// Swap direction for the fixed leg.
        /// @returns `"pay"` or `"receive"`.
        side as side: "generated.valuations.InterestRateSwap['side']" => json(i.side),
        /// Fixed leg specification.
        /// @returns The fixed leg.
        fixed_leg as fixedLeg: "generated.valuations.InterestRateSwap['fixed_leg']" => json(i.fixed_leg),
        /// Floating leg specification.
        /// @returns The floating leg.
        float_leg as floatLeg: "generated.valuations.InterestRateSwap['float_leg']" => json(i.float_leg),
        /// Whether fixed accrual boundaries use the leg's calendar and business-day convention.
        /// @returns True for adjusted accrual dates; false for contractual unadjusted dates (default).
        adjust_fixed_accrual_dates as adjustFixedAccrualDates: "boolean" => json(i.adjust_fixed_accrual_dates),
        /// Whether floating accrual boundaries use the leg's calendar and business-day convention.
        /// @returns True for adjusted accrual dates; false for contractual unadjusted dates (default).
        adjust_float_accrual_dates as adjustFloatAccrualDates: "boolean" => json(i.adjust_float_accrual_dates),
        /// OTC margin (CSA / initial-margin) specification in serde form.
        /// @returns The spec plain object, or `null`.
        margin_spec as marginSpec: "NonNullable<generated.valuations.InterestRateSwap['margin_spec']> | null" => json(i.margin_spec),
        /// Canonical model key used when `model="default"` is passed to `price`.
        /// @returns Registered model key such as `"discounting"` or `"black76"`.
        default_model as defaultModel: "string" => text(Instrument::default_model(i)),
        /// Expiry date exposed by the Rust `Instrument` trait.
        /// @returns The expiry/maturity date, or `null` when the instrument type reports none.
        expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
});

common_getters!(JsInterestRateSwap, "InterestRateSwap");
to_builder_method!(
    /// Seed an independent builder from the complete swap contract.
    /// @returns Builder carrying notional, swap legs, margin spec and overrides.
    JsInterestRateSwap,
    "InterestRateSwap",
    JsInterestRateSwapBuilder
);

factories!(JsInterestRateSwap, "InterestRateSwap", finstack_quant_valuations::instruments::rates::irs::InterestRateSwap, {
        /// Canonical 5-year USD pay-fixed swap (mirrors Rust `InterestRateSwap::example`): semi-annual 30/360 fixed vs quarterly ACT/360 `USD-SOFR-3M`, T-2 reset lag, `usny` calendar.
        /// @returns The example swap.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example as example,
});

builder_class!(
    /// Fluent builder for `InterestRateSwap`; one setter per Rust `FinancialBuilder` setter.
    ///
    /// Every setter returns the builder, so calls chain; `build()` validates
    /// and consumes it.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const builder = valuations.instruments.InterestRateSwap.builder();
    /// console.log(typeof builder.build);
    /// builder.free();
    /// ```
    JsInterestRateSwapBuilder,
    "InterestRateSwapBuilder",
    finstack_quant_valuations::instruments::rates::irs::InterestRateSwapBuilder,
    JsInterestRateSwap,
    |b| b.build()
);

setters!(JsInterestRateSwapBuilder, "InterestRateSwapBuilder", {
        /// Set the instrument identifier.
        /// @param value - Instrument identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        id as id: "string" => id,
        /// Set the swap direction for the fixed leg.
        /// @param value - Swap direction for the fixed leg (serde string). `"pay"` pays fixed / receives floating.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        side as side: "generated.valuations.InterestRateSwap['side']" => js_wire,
        /// Set the fixed leg specification.
        /// @param value - Fixed leg specification.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        fixed_leg as fixedLeg: "generated.valuations.InterestRateSwap['fixed_leg']" => from_js_json,
        /// Set the floating leg specification.
        /// @param value - Floating leg specification.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        float_leg as floatLeg: "generated.valuations.InterestRateSwap['float_leg']" => from_js_json,
        /// Select fixed accrual-date adjustment independently of payment dates.
        /// @param value - True applies the fixed leg's calendar and business-day convention; false (default) retains contractual accrual boundaries.
        /// @returns The builder for chaining.
        /// @throws Error - Throws for a non-boolean value or an already consumed builder.
        adjust_fixed_accrual_dates as adjustFixedAccrualDates: "boolean" => js_bool,
        /// Select floating accrual-date adjustment independently of payment dates.
        /// @param value - True applies the floating leg's calendar and business-day convention; false (default) retains contractual accrual boundaries.
        /// @returns The builder for chaining.
        /// @throws Error - Throws for a non-boolean value or an already consumed builder.
        adjust_float_accrual_dates as adjustFloatAccrualDates: "boolean" => js_bool,
        /// Set the OTC margin (CSA / initial-margin) specification.
        /// @param value - Rust `OtcMarginSpec` in serde form (plain object or JSON string), e.g. the `margin_spec` value of a margined swap's `toDict()`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        margin_spec as marginSpec: "NonNullable<generated.valuations.InterestRateSwap['margin_spec']>" => from_js_json,
});

common_setters!(JsInterestRateSwapBuilder, "InterestRateSwapBuilder");

handle_setters!(JsInterestRateSwapBuilder, "InterestRateSwapBuilder", {
        /// Set the notional shared by both legs.
        /// @param value - Notional shared by both legs, as a `Money` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        notional as notional => JsMoney,
});

#[wasm_bindgen(js_class = InterestRateSwap)]
impl JsInterestRateSwap {
    /// Create a swap from the conventions registered for a rate index. Each leg adjusts
    /// coupon accrual boundaries and payment dates with its business-day convention.
    ///
    /// Mirrors Rust `InterestRateSwap::from_conventions`: payment frequency,
    /// day counts, calendar, business-day convention, reset and payment lags
    /// all come from the rate-index convention registry. Coupons roll at month end when the
    /// index sets `swap_end_of_month`, `start_date` is the last business day of its month and
    /// `maturity` is a calendar month end.
    /// @param params - `ConventionSwapParams` (plain object or JSON text), every key required: `id`; `notional` - Money wire object `{ amount: "1000000", currency: "USD" }` (decimal string amount) shared by both legs; `side` - fixed-leg direction, `"pay"` (pay fixed) or `"receive"`; `fixed_rate` - decimal coupon (`0.035` = 3.5%); `start_date` / `maturity` - ISO-8601 dates; `index_id` - rate index whose conventions apply (e.g. `"USD-SOFR"`); `discount_curve_id` - both legs; `forward_curve_id` - floating-leg projection.
    /// @returns The validated swap.
    /// @throws Error - Throws with kind `not_found` if `index_id` has no registered conventions, kind `validation` if `params` is malformed or the swap fails validation, and kind `invalid_type` if `params` is not an object or JSON text.
    #[wasm_bindgen(js_name = fromConventions)]
    pub fn from_conventions(
        #[wasm_bindgen(
            unchecked_param_type = "generated.valuations.ConventionSwapParams | JsonInput"
        )]
        params: JsValue,
    ) -> Result<JsInterestRateSwap, JsValue> {
        let params: finstack_quant_valuations::instruments::rates::irs::ConventionSwapParams =
            crate::utils::input::from_js_json(&params, "params")?;
        finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::from_conventions(
            params,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }
}
