//! A range accrual paying coupons weighted by eligible observations.

use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::exotics::range_accrual::{
    RangeAccrual, RangeAccrualBuilder,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// A range accrual paying coupons weighted by eligible observations.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.RangeAccrual.example();
    /// console.log(future.id);
    /// future.free();
    /// ```
    JsRangeAccrual,
    "RangeAccrual",
    RangeAccrual
);
instrument_surface!(
    JsRangeAccrual,
    "RangeAccrual",
    JsRangeAccrualBuilder,
    "generated.valuations.RangeAccrual"
);
factories!(JsRangeAccrual, "RangeAccrual", RangeAccrual, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsRangeAccrual, "RangeAccrual", |i| {
    /// Read settlement evidence for the range coupon.
    /// @returns Use pending for money owed today or discharged for a settled claim. Omit only before the due date.
    payment_status as paymentStatus: "NonNullable<generated.valuations.RangeAccrual['payment_status']> | null" => json(i.payment_status),
    /// Effective expiry of the contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's terms.
    /// @returns Contract terms of the range accrual, serialized flat at this level.
    terms as terms: "generated.valuations.RangeAccrualTerms" => json(i.terms),
    /// Read the contract's position side.
    /// @returns `"long"` or `"short"`.
    position as position: "generated.valuations.Position" => json(i.position),
    /// Read the optional digital static-replication call-spread bandwidth.
    /// @returns Positive bandwidth in underlying quote units, or null.
    static_replication_bandwidth as staticReplicationBandwidth: "number | null" => json(i.static_replication_bandwidth),
    /// Read the observation series authority for realized fixings.
    /// @returns `SeriesAuthority` plain object, or null.
    observation_authority as observationAuthority: "generated.valuations.SeriesAuthority | null" => json(i.observation_authority),
});
common_getters!(JsRangeAccrual, "RangeAccrual");

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.RangeAccrual.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsRangeAccrualBuilder,
    "RangeAccrualBuilder",
    RangeAccrualBuilder,
    JsRangeAccrual,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsRangeAccrual,
    "RangeAccrual",
    JsRangeAccrualBuilder
);

setters!(JsRangeAccrualBuilder, "RangeAccrualBuilder", {
    /// Set settlement evidence for the range coupon.
    /// @param value - Use pending for money owed today or discharged for a settled claim. Omit only before the due date.
    /// @returns The active builder carrying the recorded status.
    /// @throws FinstackError for an unknown status or an inactive builder.
    payment_status as paymentStatus: "NonNullable<generated.valuations.RangeAccrual['payment_status']> | null" => opt_wire via payment_status_opt,
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's terms.
    /// @param value - Contract terms of the range accrual, serialized flat at this level.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    terms as terms: "generated.valuations.RangeAccrualTerms" => js_wire,
    /// Set the contract's position side.
    /// @param value - `"long"` or `"short"`.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    position as position: "generated.valuations.Position" => js_wire,
    /// Set the optional digital static-replication call-spread bandwidth.
    /// @param value - Positive bandwidth in underlying quote units, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    static_replication_bandwidth as staticReplicationBandwidth: "number | null" => opt_f64 via static_replication_bandwidth_opt,
    /// Set the observation series authority for realized fixings.
    /// @param value - `SeriesAuthority` plain object, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    observation_authority as observationAuthority: "generated.valuations.SeriesAuthority | null" => opt_wire via observation_authority_opt,
});
common_setters!(JsRangeAccrualBuilder, "RangeAccrualBuilder");
