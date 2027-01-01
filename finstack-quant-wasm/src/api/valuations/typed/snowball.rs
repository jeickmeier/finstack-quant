//! A structured note whose future coupons depend on prior coupon states.

use crate::api::core::dates::JsDayCount;
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::exotics::snowball::{Snowball, SnowballBuilder};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// A structured note whose future coupons depend on prior coupon states.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.Snowball.example();
    /// console.log(future.id);
    /// future.free();
    /// ```
    JsSnowball,
    "Snowball",
    Snowball
);
instrument_surface!(
    JsSnowball,
    "Snowball",
    JsSnowballBuilder,
    "generated.valuations.Snowball"
);
factories!(JsSnowball, "Snowball", Snowball, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsSnowball, "Snowball", |i| {
    /// Effective expiry of the contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's position direction.
    /// @returns Holder position direction (`long` receives coupons and par; `short` pays).
    position as position: "generated.valuations.Position" => json(i.position),
    /// Read the contract's variant.
    /// @returns Snowball (with `initial_coupon`) or inverse floater (with `gearing`) variant.
    variant as variant: "SnowballVariantSpec" => json(i.variant),
    /// Read the contract's fixed rate.
    /// @returns Fixed rate component as a decimal annual rate (0.05 = 5%).
    fixed_rate as fixedRate: "string" => text(i.fixed_rate),
    /// Read the contract's coupon floor.
    /// @returns Non-negative floor on each period annual coupon rate as exact decimal string.
    coupon_floor as couponFloor: "string" => text(i.coupon_floor),
    /// Read the contract's coupon cap.
    /// @returns Optional cap on each period annual coupon rate as exact decimal string, or null.
    coupon_cap as couponCap: "string | null" => opt_exact_decimal(i.coupon_cap),
    /// Read the contract's explicit per-period schedule.
    /// @returns Optional explicit per-period schedule, or null.
    periods as periods: "RateNotePeriod[] | null" => json(i.periods),
    /// Read the authorized historical seasoned state.
    /// @returns Fixing prefix or validated snapshot for seasoned notes, or null.
    seasoned_state as seasonedState: "SnowballState | null" => json(i.seasoned_state),
    /// Read the recorded settlement disposition of maturity principal.
    /// @returns Explicit payment status, or null.
    principal_status as principalStatus: "generated.valuations.PaymentDisposition | null" => json(i.principal_status),
    /// Read the contract's notional.
    /// @returns Notional amount.
    notional as notional: "Money" => money(i.notional),
    /// Read the contract's start date.
    /// @returns Accrual start of the first coupon period; also the first in-advance fixing date.
    start_date as startDate: "string" => date(i.start_date),
    /// Read the contract's payment dates.
    /// @returns Coupon payment dates, one per period, strictly ascending and after start_date. Period i accrues from the previous payment date (or start_date) to payment_dates[i] and fixes in advance at its start.
    payment_dates as paymentDates: "generated.valuations.Snowball['payment_dates']" => dates(i.payment_dates),
    /// Read the contract's forward curve id.
    /// @returns Rates forward curve that projects the floating index (also the fixing-series key).
    forward_curve_id as forwardCurveId: "string" => text(i.forward_curve_id),
    /// Read the contract's index tenor.
    /// @returns Contractual tenor of the observed floating index (must match the forward curve tenor).
    index_tenor as indexTenor: "generated.valuations.Snowball['index_tenor']" => json(i.index_tenor),
    /// Read the contract's discount curve id.
    /// @returns Discount curve ID.
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
    /// Read the contract's day count.
    /// @returns Day count convention.
    day_count as dayCount: "DayCount" => day_count(i.day_count),
});
common_getters!(JsSnowball, "Snowball");

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.Snowball.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsSnowballBuilder,
    "SnowballBuilder",
    SnowballBuilder,
    JsSnowball,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsSnowball,
    "Snowball",
    JsSnowballBuilder
);

setters!(JsSnowballBuilder, "SnowballBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's position direction.
    /// @param value - Holder position direction (`long` or `short`).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    position as position: "generated.valuations.Position" => js_wire,
    /// Set the contract's variant.
    /// @param value - Snowball (with `initial_coupon`) or inverse floater (with `gearing`) variant.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    variant as variant: "SnowballVariantSpec" => js_wire,
    /// Set the contract's fixed rate.
    /// @param value - Fixed rate component as an exact decimal string (`"0.05"` = 5%).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    fixed_rate as fixedRate: "string" => exact_decimal,
    /// Set the contract's coupon floor.
    /// @param value - Non-negative floor on each period annual coupon rate as an exact decimal string.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    coupon_floor as couponFloor: "string" => exact_decimal,
    /// Set the contract's coupon cap.
    /// @param value - Optional cap on each period annual coupon rate as an exact decimal string, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    coupon_cap as couponCap: "string | null" => opt_exact_decimal via coupon_cap_opt,
    /// Set the contract's explicit per-period schedule.
    /// @param value - Optional explicit per-period schedule, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    periods as periods: "RateNotePeriod[] | null" => opt_wire via periods_opt,
    /// Set the authorized historical seasoned state.
    /// @param value - Fixing prefix or validated snapshot for seasoned notes, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    seasoned_state as seasonedState: "SnowballState | null" => opt_wire via seasoned_state_opt,
    /// Set the recorded settlement disposition of maturity principal.
    /// @param value - Explicit payment status, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    principal_status as principalStatus: "generated.valuations.PaymentDisposition | null" => opt_wire via principal_status_opt,
    /// Set the contract's start date.
    /// @param value - Accrual start of the first coupon period; also the first in-advance fixing date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    start_date as startDate: "string" => js_date,
    /// Set the contract's payment dates.
    /// @param value - Coupon payment dates, one per period, strictly ascending and after start_date. Period i accrues from the previous payment date (or start_date) to payment_dates[i] and fixes in advance at its start.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_dates as paymentDates: "generated.valuations.Snowball['payment_dates']" => js_wire,
    /// Set the contract's forward curve id.
    /// @param value - Rates forward curve that projects the floating index (also the fixing-series key).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    forward_curve_id as forwardCurveId: "string" => id,
    /// Set the contract's index tenor.
    /// @param value - Contractual tenor of the observed floating index (must match the forward curve tenor).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    index_tenor as indexTenor: "generated.valuations.Snowball['index_tenor']" => js_wire,
    /// Set the contract's discount curve id.
    /// @param value - Discount curve ID.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    discount_curve_id as discountCurveId: "string" => id,
});
common_setters!(JsSnowballBuilder, "SnowballBuilder");

handle_setters!(JsSnowballBuilder, "SnowballBuilder", {
    /// Set the contract's notional.
    /// @param value - Notional amount.
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    notional as notional => JsMoney,
    /// Set the contract's day count.
    /// @param value - Day count convention.
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    day_count as dayCount => JsDayCount,
});
