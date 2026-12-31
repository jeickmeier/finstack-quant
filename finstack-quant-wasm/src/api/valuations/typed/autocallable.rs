//! An autocallable equity-linked claim with explicit trigger and settlement terms.

use crate::api::core::dates::JsDayCount;
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::autocallable::{
    Autocallable, AutocallableBuilder,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// An autocallable equity-linked claim with explicit trigger and settlement terms.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.Autocallable.example();
    /// console.log(future.id);
    /// future.free();
    /// ```
    JsAutocallable,
    "Autocallable",
    Autocallable
);
instrument_surface!(
    JsAutocallable,
    "Autocallable",
    JsAutocallableBuilder,
    "generated.valuations.Autocallable"
);
factories!(JsAutocallable, "Autocallable", Autocallable, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsAutocallable, "Autocallable", |i| {
    /// Read settlement evidence for the called or maturity principal.
    /// @returns Use pending for money owed today or discharged for a settled claim. Omit only before the due date.
    principal_status as principalStatus: "NonNullable<generated.valuations.Autocallable['principal_status']> | null" => json(i.principal_status),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's underlying ticker.
    /// @returns Underlying asset ticker symbol
    underlying_ticker as underlyingTicker: "string" => text(i.underlying_ticker),
    /// Read the discrete schedule of observation and payment dates.
    /// @returns Ordered fixing rows with optional decimal call ratio, coupon threshold and signed fraction, and settlement evidence.
    observations as observations: "generated.valuations.Autocallable['observations']" => json(i.observations),
    /// Read the contractual strike-setting date.
    /// @returns ISO date preceding every fixing, or null for an already fixed level.
    strike_setting_date as strikeSettingDate: "string | null" => opt_date(i.strike_setting_date),
    /// Read the contract's expiry.
    /// @returns Explicit terminal expiry date for the structure.
    expiry as expiry: "string" => date(i.expiry),
    /// Read the contract's memory coupons.
    /// @returns Memory ("Phoenix") coupon feature. When enabled, a coupon whose coupon barrier is missed accrues until a later observation meets its coupon barrier. The current and all accrued coupons are then paid on that observation's payment date. Coupon eligibility remains independent of autocall eligibility.
    memory_coupons as memoryCoupons: "boolean" => json(i.memory_coupons),
    /// Read the contract's final payoff type.
    /// @returns Capital protection or participation with a performance cap, or a knock-in put with a decimal barrier. Thresholds use their exact shortest decimal representation, so 0.7 on a 100 reference includes a touch at 70.
    final_payoff_type as finalPayoffType: "generated.valuations.Autocallable['final_payoff_type']" => json(i.final_payoff_type),
    /// Read the contract's notional.
    /// @returns Notional amount
    notional as notional: "Money" => money(i.notional),
    /// Read the contract's day count.
    /// @returns Day count convention for interest calculations
    day_count as dayCount: "DayCount" => day_count(i.day_count),
    /// Read the contract's discount curve id.
    /// @returns Discount curve ID for present value calculations
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
    /// Read the contract's spot id.
    /// @returns Spot price identifier for underlying asset
    spot_id as spotId: "string" => text(i.spot_id),
    /// Read the contract's vol surface id.
    /// @returns Volatility surface ID for option pricing
    vol_surface_id as volSurfaceId: "string" => text(i.vol_surface_id),
    /// Read the contract's div yield id.
    /// @returns Optional dividend-yield scalar ID. Some(id): lookup MUST succeed (a missing or non-unitless scalar returns an error). None: no implicit default; treated as zero continuous dividend yield. Set explicitly for index underlyings.
    div_yield_id as divYieldId: "string | null" => opt_text(i.div_yield_id),
    /// Read the contract's initial level.
    /// @returns Positive contractual reference level. Omit only on the explicit strike-setting date to use that day's spot.
    initial_level as initialLevel: "number | null" => json(i.initial_level),
    /// Read the contract's past fixings.
    /// @returns Observed underlying fixings for seasoned trades (date, level pairs). For a mid-life autocallable, each observation on or before valuation through the first call requires a matching fixing; pricing errors otherwise. Past fixings are evaluated deterministically (autocall, missed memory coupons, discrete knock-in monitoring) and only the remaining future observation dates are simulated.
    past_fixings as pastFixings: "generated.valuations.Autocallable['past_fixings']" => dated_nums(i.past_fixings),
});
common_getters!(JsAutocallable, "Autocallable");

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.Autocallable.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsAutocallableBuilder,
    "AutocallableBuilder",
    AutocallableBuilder,
    JsAutocallable,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsAutocallable,
    "Autocallable",
    JsAutocallableBuilder
);

setters!(JsAutocallableBuilder, "AutocallableBuilder", {
    /// Set settlement evidence for the called or maturity principal.
    /// @param value - Use pending for money owed today or discharged for a settled claim. Omit only before the due date.
    /// @returns The active builder carrying the recorded status.
    /// @throws FinstackError for an unknown status or an inactive builder.
    principal_status as principalStatus: "NonNullable<generated.valuations.Autocallable['principal_status']> | null" => opt_wire via principal_status_opt,
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's underlying ticker.
    /// @param value - Underlying asset ticker symbol
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    underlying_ticker as underlyingTicker: "string" => id,
    /// Set the discrete schedule of observation and payment dates.
    /// @param value - Ordered rows of ISO dates, optional decimal call ratio, coupon pair of threshold and signed fraction, and coupon payment evidence.
    /// @returns The active builder.
    /// @throws FinstackError for invalid rows or a consumed builder.
    observations as observations: "generated.valuations.Autocallable['observations']" => js_wire,
    /// Set the contractual strike-setting date.
    /// @param value - ISO date before every observation, or null for an already fixed level.
    /// @returns The active builder.
    /// @throws FinstackError for an invalid date or consumed builder.
    strike_setting_date as strikeSettingDate: "string | null" => opt_date via strike_setting_date_opt,
    /// Set the contract's expiry.
    /// @param value - Explicit terminal expiry date for the structure.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    expiry as expiry: "string" => js_date,
    /// Set the contract's memory coupons.
    /// @param value - Memory ("Phoenix") coupon feature. When enabled, a coupon whose coupon barrier is missed accrues until a later observation meets its coupon barrier. The current and all accrued coupons are then paid on that observation's payment date. Coupon eligibility remains independent of autocall eligibility.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    memory_coupons as memoryCoupons: "boolean" => js_bool,
    /// Set the contract's final payoff type.
    /// @param value - Capital protection or participation with a performance cap, or a knock-in put with a decimal barrier. Thresholds use their exact shortest decimal representation, so 0.7 on a 100 reference includes a touch at 70.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    final_payoff_type as finalPayoffType: "generated.valuations.Autocallable['final_payoff_type']" => js_wire,
    /// Set the contract's discount curve id.
    /// @param value - Discount curve ID for present value calculations
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    discount_curve_id as discountCurveId: "string" => id,
    /// Set the contract's spot id.
    /// @param value - Spot price identifier for underlying asset
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    spot_id as spotId: "string" => id,
    /// Set the contract's vol surface id.
    /// @param value - Volatility surface ID for option pricing
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    vol_surface_id as volSurfaceId: "string" => id,
    /// Set the contract's div yield id.
    /// @param value - Optional dividend-yield scalar ID. Some(id): lookup MUST succeed (a missing or non-unitless scalar returns an error). None: no implicit default; treated as zero continuous dividend yield. Set explicitly for index underlyings.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    div_yield_id as divYieldId: "string | null" => optional_id via div_yield_id_opt,
    /// Set the contract's initial level.
    /// @param value - Positive contractual reference level. Omit only on the explicit strike-setting date to use that day's spot.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    initial_level as initialLevel: "number | null" => opt_f64 via initial_level_opt,
    /// Set the contract's past fixings.
    /// @param value - Observed underlying fixings for seasoned trades (date, level pairs). For a mid-life autocallable, each observation on or before valuation through the first call requires a matching fixing; pricing errors otherwise. Past fixings are evaluated deterministically (autocall, missed memory coupons, discrete knock-in monitoring) and only the remaining future observation dates are simulated.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    past_fixings as pastFixings: "generated.valuations.Autocallable['past_fixings']" => js_wire,
});
common_setters!(JsAutocallableBuilder, "AutocallableBuilder");

handle_setters!(JsAutocallableBuilder, "AutocallableBuilder", {
    /// Set the contract's notional.
    /// @param value - Notional amount
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    notional as notional => JsMoney,
    /// Set the contract's day count.
    /// @param value - Day count convention for interest calculations
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    day_count as dayCount => JsDayCount,
});
