//! An equity option with contractually specified foreign-exchange conversion.

use crate::api::core::currency::JsCurrency;
use crate::api::core::dates::JsDayCount;
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fx::quanto_option::{
    QuantoOption, QuantoOptionBuilder,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed WASM wrapper for the Rust FX instrument QuantoOption.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations, type JsonInput } from "finstack-quant-wasm";
    /// await init();
    /// // The canonical `quanto_option` envelope published with the instrument schema.
    /// const [envelope] = valuations.schema.get("quanto_option.schema.json").examples as JsonInput[];
    /// const option = valuations.instruments.QuantoOption.fromJson(envelope);
    /// console.log(option.id);
    /// option.free();
    /// ```
    JsQuantoOption,
    "QuantoOption",
    QuantoOption
);
instrument_surface!(
    JsQuantoOption,
    "QuantoOption",
    JsQuantoOptionBuilder,
    "generated.valuations.QuantoOption"
);
factories!(JsQuantoOption, "QuantoOption", QuantoOption, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsQuantoOption, "QuantoOption", |i| {
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's underlying ticker.
    /// @returns Underlying equity ticker symbol
    underlying_ticker as underlyingTicker: "string" => text(i.underlying_ticker),
    /// Read the contract's strike.
    /// @returns Per-unit strike of the equity underlying, in base_currency price units.
    strike as strike: "number" => json(i.strike),
    /// Read the contract's option type.
    /// @returns Option type (call or put)
    option_type as optionType: "generated.valuations.QuantoOption['option_type']" => json(i.option_type),
    /// Read the contract's expiry.
    /// @returns Option expiry date
    expiry as expiry: "string" => date(i.expiry),
    /// Read the contract's position direction.
    /// @returns Holder direction (`long` or `short`).
    position as position: "generated.valuations.Position" => json(i.position),
    /// Read the contract's spot value-date basis.
    /// @returns Value-date basis of the active FX spot quote.
    spot_basis as spotBasis: "generated.valuations.FxSpotBasis" => json(i.spot_basis),
    /// Read the contract's contractual settlement date.
    /// @returns Contractual payout currency payment date.
    payment_date as paymentDate: "string" => date(i.payment_date),
    /// Read the optional FX forward value date.
    /// @returns Optional FX forward value date for FX vol lookup, or null.
    fx_value_date as fxValueDate: "string | null" => opt_date(i.fx_value_date),
    /// Read the authorized underlying fixing.
    /// @returns Authorized underlying fixing in base_currency establishing post-expiry entitlement, or null.
    observed_fixing as observedFixing: "number | null" => json(i.observed_fixing),
    /// Read the explicit settlement disposition on and after payment_date.
    /// @returns Explicit payment status, or null.
    payment_status as paymentStatus: "generated.valuations.PaymentDisposition | null" => json(i.payment_status),
    /// Read the contract's notional.
    /// @returns Strike-equivalent domestic reference notional (`quantity * payoff_fx_rate * strike`).
    notional as notional: "Money" => money(i.notional),
    /// Read the contract's quantity.
    /// @returns Positive number of underlying units covered by the option payoff.
    quantity as quantity: "number" => json(i.quantity),
    /// Read the contract's payoff fx rate.
    /// @returns Positive fixed payoff FX conversion rate from base-currency payoff into quote currency.
    payoff_fx_rate as payoffFxRate: "number" => json(i.payoff_fx_rate),
    /// Read the contract's base currency.
    /// @returns Base currency (equity denomination)
    base_currency as baseCurrency: "Currency" => currency(i.base_currency),
    /// Read the contract's quote currency.
    /// @returns Quote currency (payment/settlement currency)
    quote_currency as quoteCurrency: "Currency" => currency(i.quote_currency),
    /// Read the contract's correlation.
    /// @returns Correlation between equity price and FX rate
    correlation as correlation: "generated.valuations.QuantoOption['correlation']" => json(i.correlation),
    /// Read the contract's day count.
    /// @returns Day count convention (defaults to ACT/365F).
    day_count as dayCount: "DayCount" => day_count(i.day_count),
    /// Read the contract's domestic discount curve id.
    /// @returns Discount curve ID (domestic currency)
    domestic_discount_curve_id as domesticDiscountCurveId: "string" => text(i.domestic_discount_curve_id),
    /// Read the contract's foreign discount curve id.
    /// @returns Discount curve ID (foreign currency)
    foreign_discount_curve_id as foreignDiscountCurveId: "string" => text(i.foreign_discount_curve_id),
    /// Read the contract's spot id.
    /// @returns Equity spot price identifier
    spot_id as spotId: "string" => text(i.spot_id),
    /// Read the contract's vol surface id.
    /// @returns Equity volatility surface ID
    vol_surface_id as volSurfaceId: "string" => text(i.vol_surface_id),
    /// Read the contract's div yield id.
    /// @returns Optional dividend-yield scalar ID
    div_yield_id as divYieldId: "string | null" => opt_text(i.div_yield_id),
    /// Read the contract's fx spot id.
    /// @returns Optional FX rate identifier. The referenced scalar must be quoted as **quote currency per unit of base currency** (e.g. for base JPY / quote USD, USD-per-JPY ≈ 0.0071, conventionally named JPYUSD). The pricer compounds it with exp((r_quote − r_base)·t) to obtain the ATM forward for the FX vol lookup, so an inverted quote (JPY-per-USD) silently mislocates the smile. validate() rejects ids whose embedded pair name contradicts this direction.
    fx_spot_id as fxSpotId: "string | null" => opt_text(i.fx_spot_id),
    /// Read the contract's fx vol surface id.
    /// @returns Optional FX volatility surface ID. Must be calibrated in the same **quote-per-base** direction as fx_spot_id so absolute-strike lookups at the CIRP forward land on the correct smile. validate() rejects ids whose embedded pair name contradicts this direction.
    fx_vol_surface_id as fxVolSurfaceId: "string | null" => opt_text(i.fx_vol_surface_id),
});
common_getters!(JsQuantoOption, "QuantoOption");

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.QuantoOption.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsQuantoOptionBuilder,
    "QuantoOptionBuilder",
    QuantoOptionBuilder,
    JsQuantoOption,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsQuantoOption,
    "QuantoOption",
    JsQuantoOptionBuilder
);

setters!(JsQuantoOptionBuilder, "QuantoOptionBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's underlying ticker.
    /// @param value - Underlying equity ticker symbol
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    underlying_ticker as underlyingTicker: "string" => js_string,
    /// Set the contract's strike.
    /// @param value - Per-unit strike of the equity underlying, in base_currency price units.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    strike as strike: "number" => js_f64,
    /// Set the contract's option type.
    /// @param value - Option type (call or put)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    option_type as optionType: "generated.valuations.QuantoOption['option_type']" => js_wire,
    /// Set the contract's expiry.
    /// @param value - Option expiry date
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    expiry as expiry: "string" => js_date,
    /// Set the contract's position direction.
    /// @param value - Holder direction (`long` or `short`).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    position as position: "generated.valuations.Position" => js_wire,
    /// Set the contract's spot value-date basis.
    /// @param value - Value-date basis of the active FX spot quote.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    spot_basis as spotBasis: "generated.valuations.FxSpotBasis" => js_wire,
    /// Set the contract's contractual settlement date.
    /// @param value - Contractual payout currency payment date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_date as paymentDate: "string" => js_date,
    /// Set the optional FX forward value date.
    /// @param value - Optional FX forward value date for FX vol lookup, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    fx_value_date as fxValueDate: "string | null" => opt_date via fx_value_date_opt,
    /// Set the authorized underlying fixing.
    /// @param value - Authorized underlying fixing in base_currency, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    observed_fixing as observedFixing: "number | null" => opt_f64 via observed_fixing_opt,
    /// Set the explicit settlement disposition on and after payment_date.
    /// @param value - Explicit payment status, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_status as paymentStatus: "generated.valuations.PaymentDisposition | null" => opt_wire via payment_status_opt,
    /// Set the contract's quantity.
    /// @param value - Positive number of underlying units covered by the option payoff.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    quantity as quantity: "number" => js_f64,
    /// Set the contract's payoff fx rate.
    /// @param value - Positive fixed payoff FX conversion rate from base-currency payoff into quote currency.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payoff_fx_rate as payoffFxRate: "number" => js_f64,
    /// Set the contract's correlation.
    /// @param value - Correlation between equity price and FX rate
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    correlation as correlation: "generated.valuations.QuantoOption['correlation']" => js_f64,
    /// Set the contract's domestic discount curve id.
    /// @param value - Discount curve ID (domestic currency)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    domestic_discount_curve_id as domesticDiscountCurveId: "string" => id,
    /// Set the contract's foreign discount curve id.
    /// @param value - Discount curve ID (foreign currency)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    foreign_discount_curve_id as foreignDiscountCurveId: "string" => id,
    /// Set the contract's spot id.
    /// @param value - Equity spot price identifier
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    spot_id as spotId: "string" => id,
    /// Set the contract's vol surface id.
    /// @param value - Equity volatility surface ID
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    vol_surface_id as volSurfaceId: "string" => id,
    /// Set the contract's div yield id.
    /// @param value - Optional dividend-yield scalar ID
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    div_yield_id as divYieldId: "string | null" => optional_id via div_yield_id_opt,
    /// Set the contract's fx spot id.
    /// @param value - Optional FX rate identifier. The referenced scalar must be quoted as **quote currency per unit of base currency** (e.g. for base JPY / quote USD, USD-per-JPY ≈ 0.0071, conventionally named JPYUSD). The pricer compounds it with exp((r_quote − r_base)·t) to obtain the ATM forward for the FX vol lookup, so an inverted quote (JPY-per-USD) silently mislocates the smile. validate() rejects ids whose embedded pair name contradicts this direction.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    fx_spot_id as fxSpotId: "string | null" => optional_id via fx_spot_id_opt,
    /// Set the contract's fx vol surface id.
    /// @param value - Optional FX volatility surface ID. Must be calibrated in the same **quote-per-base** direction as fx_spot_id so absolute-strike lookups at the CIRP forward land on the correct smile. validate() rejects ids whose embedded pair name contradicts this direction.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    fx_vol_surface_id as fxVolSurfaceId: "string | null" => optional_id via fx_vol_surface_id_opt,
});
common_setters!(JsQuantoOptionBuilder, "QuantoOptionBuilder");

handle_setters!(JsQuantoOptionBuilder, "QuantoOptionBuilder", {
    /// Set the contract's notional.
    /// @param value - Strike-equivalent domestic reference notional. When quantity and payoff_fx_rate are supplied, this must equal quantity * payoff_fx_rate * strike.
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    notional as notional => JsMoney,
    /// Set the contract's base currency.
    /// @param value - Base currency (equity denomination)
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    base_currency as baseCurrency => JsCurrency,
    /// Set the contract's quote currency.
    /// @param value - Quote currency (payment/settlement currency)
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    quote_currency as quoteCurrency => JsCurrency,
    /// Set the contract's day count.
    /// @param value - Day count convention (defaults to ACT/365F).
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    day_count as dayCount => JsDayCount,
});
