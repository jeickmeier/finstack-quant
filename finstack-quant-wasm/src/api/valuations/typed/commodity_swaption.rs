//! An option to enter a commodity swap.

use crate::api::core::dates::JsDayCount;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::commodity::commodity_swaption::{
    CommoditySwaption, CommoditySwaptionBuilder,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// An option to enter a commodity swap.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.CommoditySwaption.example();
    /// console.log(future.id);
    /// future.free();
    /// ```
    JsCommoditySwaption,
    "CommoditySwaption",
    CommoditySwaption
);
instrument_surface!(
    JsCommoditySwaption,
    "CommoditySwaption",
    JsCommoditySwaptionBuilder,
    "generated.valuations.CommoditySwaption"
);
factories!(JsCommoditySwaption, "CommoditySwaption", CommoditySwaption, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsCommoditySwaption, "CommoditySwaption", |i| {
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's underlying.
    /// @returns Commodity underlying parameters (commodity_type, underlying_ticker, unit, currency).
    underlying as underlying: "Pick<generated.valuations.CommodityForward, 'commodity_type' | 'underlying_ticker' | 'unit' | 'currency'>" => json(i.underlying),
    /// Read the contract's option type.
    /// @returns Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).
    option_type as optionType: "generated.valuations.CommoditySwaption['option_type']" => json(i.option_type),
    /// Read the contract's expiry.
    /// @returns Option expiry date.
    expiry as expiry: "string" => date(i.expiry),
    /// Read the contract's underlying start date.
    /// @returns Underlying swap start date.
    underlying_start_date as underlyingStartDate: "string" => date(i.underlying_start_date),
    /// Read the contract's underlying maturity.
    /// @returns Underlying swap end date.
    underlying_maturity as underlyingMaturity: "string" => date(i.underlying_maturity),
    /// Read the contract's swap frequency.
    /// @returns Underlying swap payment frequency.
    swap_frequency as swapFrequency: "generated.valuations.CommoditySwaption['swap_frequency']" => json(i.swap_frequency),
    /// Read the contract's fixed price.
    /// @returns Fixed price (strike) of the underlying swap.
    fixed_price as fixedPrice: "number" => json(i.fixed_price),
    /// Read the contract's quantity.
    /// @returns Notional quantity per period.
    quantity as quantity: "number" => json(i.quantity),
    /// Read the contract's forward curve id.
    /// @returns Forward/futures curve ID for commodity price interpolation.
    forward_curve_id as forwardCurveId: "string" => text(i.forward_curve_id),
    /// Read the contract's discount curve id.
    /// @returns Discount curve ID for present value.
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
    /// Read the contract's vol surface id.
    /// @returns Volatility surface ID for implied vol.
    vol_surface_id as volSurfaceId: "string" => text(i.vol_surface_id),
    /// Read the contract's calendar id.
    /// @returns Optional calendar ID for date adjustments.
    calendar_id as calendarId: "string | null" => opt_text(i.calendar_id),
    /// Read the contract's business day convention.
    /// @returns Business day convention for date adjustments.
    business_day_convention as businessDayConvention: "generated.valuations.CommoditySwaption['business_day_convention']" => json(i.business_day_convention),
    /// Read the contract's day count.
    /// @returns Day count convention for time to expiry.
    day_count as dayCount: "DayCount" => day_count(i.day_count),
    /// Read the contract's position side.
    /// @returns `"long"` or `"short"`.
    position as position: "generated.valuations.Position" => json(i.position),
    /// Read the contract's settlement type (`"cash"` or `"physical"`).
    /// @returns Settlement convention wire string.
    settlement as settlement: "generated.valuations.CommoditySwaption['settlement']" => json(i.settlement),
    /// Read the optional settlement payment date override.
    /// @returns ISO-8601 payment date, or null.
    payment_date as paymentDate: "string | null" => opt_date(i.payment_date),
    /// Read the recorded exercise, assignment, or lapse outcome.
    /// @returns `CommoditySwaptionExercise` plain object, or null.
    observed_exercise as observedExercise: "CommoditySwaptionExercise | null" => json(i.observed_exercise),
    /// Read the post-payment settlement disposition.
    /// @returns `"pending"`, `"discharged"`, or null.
    payment_status as paymentStatus: "generated.valuations.PaymentDisposition | null" => json(i.payment_status),
    /// Read the underlying swap schedule stub rule.
    /// @returns Stub convention wire string.
    stub as stub: "generated.core.StubKind" => json(i.stub),
    /// Read the optional per-period commodity quantities for the underlying swap.
    /// @returns Array of per-period quantities, or null.
    period_quantities as periodQuantities: "number[] | null" => json(i.period_quantities),
    /// Read the optional holiday calendar used for daily pricing observations.
    /// @returns Calendar identifier, or null.
    observation_calendar_id as observationCalendarId: "string | null" => opt_text(i.observation_calendar_id),
    /// Read the payment lag in business days after each underlying period end.
    /// @returns Non-negative payment lag in business days.
    payment_lag_days as paymentLagDays: "number" => json(i.payment_lag_days),
    /// Read the optional index lag in calendar days.
    /// @returns Index lag in calendar days, or null.
    index_lag_days as indexLagDays: "number | null" => json(i.index_lag_days),
    /// Read whether the period end date is included in the daily averaging window.
    /// @returns `true` if the period end date is included.
    include_end as includeEnd: "boolean" => json(i.include_end),
});
common_getters!(JsCommoditySwaption, "CommoditySwaption");

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.CommoditySwaption.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsCommoditySwaptionBuilder,
    "CommoditySwaptionBuilder",
    CommoditySwaptionBuilder,
    JsCommoditySwaption,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsCommoditySwaption,
    "CommoditySwaption",
    JsCommoditySwaptionBuilder
);

setters!(JsCommoditySwaptionBuilder, "CommoditySwaptionBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's underlying.
    /// @param value - Commodity underlying parameters (commodity_type, underlying_ticker, unit, currency).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    underlying as underlying: "Pick<generated.valuations.CommodityForward, 'commodity_type' | 'underlying_ticker' | 'unit' | 'currency'>" => js_wire,
    /// Set the contract's option type.
    /// @param value - Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    option_type as optionType: "generated.valuations.CommoditySwaption['option_type']" => js_wire,
    /// Set the contract's expiry.
    /// @param value - Option expiry date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    expiry as expiry: "string" => js_date,
    /// Set the contract's underlying start date.
    /// @param value - Underlying swap start date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    underlying_start_date as underlyingStartDate: "string" => js_date,
    /// Set the contract's underlying maturity.
    /// @param value - Underlying swap end date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    underlying_maturity as underlyingMaturity: "string" => js_date,
    /// Set the contract's swap frequency.
    /// @param value - Underlying swap payment frequency.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    swap_frequency as swapFrequency: "generated.valuations.CommoditySwaption['swap_frequency']" => js_wire,
    /// Set the contract's fixed price.
    /// @param value - Fixed price (strike) of the underlying swap.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    fixed_price as fixedPrice: "number" => js_f64,
    /// Set the contract's quantity.
    /// @param value - Notional quantity per period.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    quantity as quantity: "number" => js_f64,
    /// Set the contract's forward curve id.
    /// @param value - Forward/futures curve ID for commodity price interpolation.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    forward_curve_id as forwardCurveId: "string" => id,
    /// Set the contract's discount curve id.
    /// @param value - Discount curve ID for present value.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    discount_curve_id as discountCurveId: "string" => id,
    /// Set the contract's vol surface id.
    /// @param value - Volatility surface ID for implied vol.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    vol_surface_id as volSurfaceId: "string" => id,
    /// Set the contract's calendar id.
    /// @param value - Optional calendar ID for date adjustments.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    calendar_id as calendarId: "string | null" => optional_id via calendar_id_opt,
    /// Set the contract's business day convention.
    /// @param value - Business day convention for date adjustments.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    business_day_convention as businessDayConvention: "generated.valuations.CommoditySwaption['business_day_convention']" => js_wire,
    /// Set the contract's position side.
    /// @param value - `"long"` or `"short"`.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    position as position: "generated.valuations.Position" => js_wire,
    /// Set the optional settlement payment date override.
    /// @param value - ISO-8601 payment date, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_date as paymentDate: "string | null" => opt_date via payment_date_opt,
    /// Set the recorded exercise, assignment, or lapse outcome.
    /// @param value - `CommoditySwaptionExercise` plain object, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    observed_exercise as observedExercise: "CommoditySwaptionExercise | null" => opt_wire via observed_exercise_opt,
    /// Set the post-payment settlement disposition.
    /// @param value - `"pending"`, `"discharged"`, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_status as paymentStatus: "generated.valuations.PaymentDisposition | null" => opt_wire via payment_status_opt,
    /// Set the underlying swap schedule stub rule.
    /// @param value - Stub convention wire string.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    stub as stub: "generated.core.StubKind" => js_wire,
    /// Set the optional per-period commodity quantities for the underlying swap.
    /// @param value - Array of per-period quantities, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    period_quantities as periodQuantities: "number[] | null" => opt_wire via period_quantities_opt,
    /// Set the optional holiday calendar used for daily pricing observations.
    /// @param value - Calendar identifier, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    observation_calendar_id as observationCalendarId: "string | null" => optional_id via observation_calendar_id_opt,
    /// Set the payment lag in business days after each underlying period end.
    /// @param value - Non-negative payment lag in business days.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_lag_days as paymentLagDays: "number" => js_uint,
    /// Set the optional index lag in calendar days.
    /// @param value - Index lag in calendar days, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    index_lag_days as indexLagDays: "number | null" => opt_int via index_lag_days_opt,
    /// Set whether the period end date is included in the daily averaging window.
    /// @param value - `true` to include the period end date in the averaging window.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    include_end as includeEnd: "boolean" => js_bool,
    /// Set the contract's settlement type (`"cash"` or `"physical"`).
    /// @param value - Settlement convention wire string.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    settlement as settlement: "generated.valuations.CommoditySwaption['settlement']" => js_wire,
});
common_setters!(JsCommoditySwaptionBuilder, "CommoditySwaptionBuilder");

handle_setters!(JsCommoditySwaptionBuilder, "CommoditySwaptionBuilder", {
    /// Set the contract's day count.
    /// @param value - Day count convention for time to expiry.
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    day_count as dayCount => JsDayCount,
});
