//! A non-deliverable FX forward with an explicit fixing regime.

use crate::api::core::currency::JsCurrency;
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fx::ndf::{Ndf, NdfBuilder, NdfTradeDateParams};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_class = Ndf)]
impl JsNdf {
    /// Build a non-deliverable forward from a trade date and a tenor.
    ///
    /// Mirrors Rust `Ndf::from_trade_date`: spot is `trade_date` plus
    /// `settlement_days` business days on the joint calendar, the maturity is
    /// `tenor` after spot with the stated business-day convention and
    /// business-EOM choice, and the fixing date is `fixing_offset_days` joint
    /// business days before the maturity, adjusted Preceding.
    /// @param params - `NdfTradeDateParams` (plain object or JSON text), every key required: `id`; `base_currency` - restricted (non-deliverable) ISO code, the numerator and notional currency; `settlement_currency` - convertible settlement ISO code (typically USD); `trade_date` - ISO-8601 date; `tenor` - tenor object from spot to maturity (e.g. `{ count: 3, unit: "months" }`); `notional` - Money wire object `{ amount: "10000000", currency: "CNY" }` (decimal string amount) in `base_currency`; `contract_rate` - contract forward rate in `quote_convention` units; `quote_convention` - explicit quote orientation (`"base_per_settlement"` or `"settlement_per_base"`); `domestic_discount_curve_id` - settlement-currency curve; `base_calendar_id` / `settlement_calendar_id` - calendar ids whose joint calendar counts the spot lag and the fixing offset and rolls the maturity; `settlement_days` - spot lag in business days; `fixing_offset_days` - joint business days from fixing to maturity (typically 2); `business_day_convention` - serde name of the maturity roll; `preserve_business_eom` - keep a business month-end spot on the business month-end of the maturity month (month and year tenors only).
    /// @returns The validated forward with its fixing date, maturity, contract rate and both calendars set.
    /// @throws Error - Throws with kind `validation` if `params` is malformed, the currencies coincide, the contract rate is not positive, or the notional currency differs from `base_currency`; kind `not_found` if a calendar identifier is unknown; kind `invalid_type` if `params` is not an object or JSON text.
    #[wasm_bindgen(js_name = fromTradeDate)]
    pub fn from_trade_date(
        #[wasm_bindgen(
            unchecked_param_type = "generated.valuations.NdfTradeDateParams | JsonInput"
        )]
        params: JsValue,
    ) -> Result<JsNdf, JsValue> {
        let params: NdfTradeDateParams = crate::utils::input::from_js_json(&params, "params")?;
        Ndf::from_trade_date(params)
            .map(|inner| JsNdf { inner })
            .map_err(crate::utils::to_js_err)
    }
}

instrument_class!(
    /// Typed WASM wrapper for the Rust FX instrument Ndf.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations, type JsonInput } from "finstack-quant-wasm";
    /// await init();
    /// // The canonical `ndf` envelope published with the instrument schema.
    /// const [envelope] = valuations.schema.get("ndf.schema.json").examples as JsonInput[];
    /// const ndf = valuations.instruments.Ndf.fromJson(envelope);
    /// console.log(ndf.id);
    /// ndf.free();
    /// ```
    JsNdf,
    "Ndf",
    Ndf
);
instrument_surface!(JsNdf, "Ndf", JsNdfBuilder, "generated.valuations.Ndf");
factories!(JsNdf, "Ndf", Ndf, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsNdf, "Ndf", |i| {
    /// Effective expiry of the contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's base currency.
    /// @returns Base currency (restricted/non-deliverable currency, numerator).
    base_currency as baseCurrency: "Currency" => currency(i.base_currency),
    /// Read the contract's settlement currency.
    /// @returns Settlement currency (freely convertible, typically USD, denominator and PV currency).
    settlement_currency as settlementCurrency: "Currency" => currency(i.settlement_currency),
    /// Read the contract's fixing date.
    /// @returns Fixing date (rate observation date, typically T-2 before maturity).
    fixing_date as fixingDate: "string" => date(i.fixing_date),
    /// Read the contract's maturity.
    /// @returns Maturity/settlement date.
    maturity as maturity: "string" => date(i.maturity),
    /// Read the contract's notional.
    /// @returns Notional amount in base currency.
    notional as notional: "Money" => money(i.notional),
    /// Read the contract's position direction.
    /// @returns Holder direction (`long` buys base / sells settlement; `short` sells base / buys settlement).
    position as position: "generated.valuations.Position" => json(i.position),
    /// Read the contract's contract rate.
    /// @returns Booked contract forward rate (strictly positive finite) in `quote_convention` units.
    contract_rate as contractRate: "number" => json(i.contract_rate),
    /// Read the contract's spot value-date basis.
    /// @returns Value-date basis of the selected spot quote for pre-fixing CIP projection.
    spot_basis as spotBasis: "generated.valuations.FxSpotBasis" => json(i.spot_basis),
    /// Read the optional benchmark reference value date.
    /// @returns Optional benchmark value date for pre-fixing CIP projection, or null.
    benchmark_value_date as benchmarkValueDate: "string | null" => opt_date(i.benchmark_value_date),
    /// Read the explicit settlement disposition on or after maturity.
    /// @returns Explicit payment status, or null.
    payment_status as paymentStatus: "generated.valuations.PaymentDisposition | null" => json(i.payment_status),
    /// Read the contract's domestic discount curve id.
    /// @returns Settlement currency discount curve ID.
    domestic_discount_curve_id as domesticDiscountCurveId: "string" => json(i.domestic_discount_curve_id),
    /// Read the contract's quote convention.
    /// @returns Quote convention for contract_rate and observed_fixing.
    quote_convention as quoteConvention: "generated.valuations.Ndf['quote_convention']" => json(i.quote_convention),
    /// Read the contract's foreign discount curve id.
    /// @returns Optional foreign (base) currency discount curve ID. Required for pre-fixing forward estimation unless quoted_forward is supplied.
    foreign_discount_curve_id as foreignDiscountCurveId: "string | null" => json(i.foreign_discount_curve_id),
    /// Read the contract's observed fixing.
    /// @returns Observed fixing rate. Interpretation depends on quote_convention. If Some, NDF is post-fixing.
    observed_fixing as observedFixing: "number | null" => json(i.observed_fixing),
    /// Read the contract's fixing source.
    /// @returns Official fixing source/benchmark enum for type-safe specification. Use this field for validated fixing sources. See NdfFixingSource for supported benchmarks and their typical currencies.
    fixing_source as fixingSource: "NonNullable<generated.valuations.Ndf['fixing_source']> | null" => json(i.fixing_source),
    /// Read the contract's quoted spot.
    /// @returns Optional spot rate override for forward rate calculation. Interpretation depends on quote_convention.
    quoted_spot as quotedSpot: "number | null" => json(i.quoted_spot),
    /// Read the contract's quoted forward.
    /// @returns Explicit pre-fixing forward rate in quote_convention units. Use this for NDF market quotes or basis-adjusted forwards when a base currency discount curve is unavailable.
    quoted_forward as quotedForward: "number | null" => json(i.quoted_forward),
    /// Read the contract's base calendar id.
    /// @returns Optional base currency calendar.
    base_calendar_id as baseCalendarId: "string | null" => json(i.base_calendar_id),
    /// Read the contract's settlement calendar id.
    /// @returns Optional settlement currency calendar.
    settlement_calendar_id as settlementCalendarId: "string | null" => json(i.settlement_calendar_id),
});
common_getters!(JsNdf, "Ndf");

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.Ndf.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsNdfBuilder,
    "NdfBuilder",
    NdfBuilder,
    JsNdf,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsNdf,
    "Ndf",
    JsNdfBuilder
);

setters!(JsNdfBuilder, "NdfBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's fixing date.
    /// @param value - Fixing date (rate observation date, typically T-2 before maturity).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    fixing_date as fixingDate: "string" => js_date,
    /// Set the contract's maturity.
    /// @param value - Maturity/settlement date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    maturity as maturity: "string" => js_date,
    /// Set the contract's position direction.
    /// @param value - Holder direction (`long` or `short`).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    position as position: "generated.valuations.Position" => js_wire,
    /// Set the contract's contract rate.
    /// @param value - Booked contract forward rate (strictly positive finite) in `quote_convention` units.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    contract_rate as contractRate: "number" => js_f64,
    /// Set the contract's spot value-date basis.
    /// @param value - Value-date basis of the selected spot quote for pre-fixing CIP projection.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    spot_basis as spotBasis: "generated.valuations.FxSpotBasis" => js_wire,
    /// Set the optional benchmark reference value date.
    /// @param value - Optional benchmark value date for pre-fixing CIP projection, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    benchmark_value_date as benchmarkValueDate: "string | null" => opt_date via benchmark_value_date_opt,
    /// Set the explicit settlement disposition on or after maturity.
    /// @param value - Explicit payment status, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_status as paymentStatus: "generated.valuations.PaymentDisposition | null" => opt_wire via payment_status_opt,
    /// Set the contract's domestic discount curve id.
    /// @param value - Settlement currency discount curve ID.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    domestic_discount_curve_id as domesticDiscountCurveId: "string" => id,
    /// Set the contract's quote convention.
    /// @param value - Quote convention for contract_rate and observed_fixing.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    quote_convention as quoteConvention: "generated.valuations.Ndf['quote_convention']" => js_wire,
    /// Set the contract's foreign discount curve id.
    /// @param value - Optional foreign (base) currency discount curve ID. Required for pre-fixing forward estimation unless quoted_forward is supplied.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    foreign_discount_curve_id as foreignDiscountCurveId: "string | null" => optional_id via foreign_discount_curve_id_opt,
    /// Set the contract's observed fixing.
    /// @param value - Observed fixing rate. Interpretation depends on quote_convention. If Some, NDF is post-fixing.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    observed_fixing as observedFixing: "number | null" => opt_f64 via observed_fixing_opt,
    /// Set the contract's fixing source.
    /// @param value - Official fixing source/benchmark enum for type-safe specification. Use this field for validated fixing sources. See NdfFixingSource for supported benchmarks and their typical currencies.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    fixing_source as fixingSource: "NonNullable<generated.valuations.Ndf['fixing_source']> | null" => opt_wire via fixing_source_opt,
    /// Set the contract's quoted spot.
    /// @param value - Optional spot rate override for forward rate calculation. Interpretation depends on quote_convention.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    quoted_spot as quotedSpot: "number | null" => opt_f64 via quoted_spot_opt,
    /// Set the contract's quoted forward.
    /// @param value - Explicit pre-fixing forward rate in quote_convention units. Use this for NDF market quotes or basis-adjusted forwards when a base currency discount curve is unavailable.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    quoted_forward as quotedForward: "number | null" => opt_f64 via quoted_forward_opt,
    /// Set the contract's base calendar id.
    /// @param value - Optional base currency calendar.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    base_calendar_id as baseCalendarId: "string | null" => optional_id via base_calendar_id_opt,
    /// Set the contract's settlement calendar id.
    /// @param value - Optional settlement currency calendar.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    settlement_calendar_id as settlementCalendarId: "string | null" => optional_id via settlement_calendar_id_opt,
});
common_setters!(JsNdfBuilder, "NdfBuilder");

handle_setters!(JsNdfBuilder, "NdfBuilder", {
    /// Set the contract's notional.
    /// @param value - Notional amount in base currency.
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    notional as notional => JsMoney,
    /// Set the contract's base currency.
    /// @param value - Base currency (restricted/non-deliverable currency, numerator).
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    base_currency as baseCurrency => JsCurrency,
    /// Set the contract's settlement currency.
    /// @param value - Settlement currency (freely convertible, typically USD, denominator and PV currency).
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    settlement_currency as settlementCurrency => JsCurrency,
});
