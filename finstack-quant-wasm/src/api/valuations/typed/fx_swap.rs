//! A matched exchange of two currencies on distinct near and far settlement dates.

use crate::api::core::currency::JsCurrency;
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fx::fx_swap::{
    FxSwap, FxSwapBuilder, FxSwapTradeDateParams,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_class = FxSwap)]
impl JsFxSwap {
    /// Build an FX swap from a trade date and a far-leg tenor.
    ///
    /// Mirrors Rust `FxSwap::from_trade_date`: the near date is `trade_date`
    /// plus `settlement_days` business days on the joint calendar, and the
    /// far date is `far_tenor` after the near date with the stated
    /// business-day convention and business-EOM choice.
    /// @param params - `FxSwapTradeDateParams` (plain object or JSON text), every key required: `id`; `base_currency` - base (foreign) ISO code, the notional currency; `quote_currency` - quote (domestic) ISO code; `trade_date` - ISO-8601 date; `far_tenor` - tenor object from the near date to the far date (e.g. `{ count: 6, unit: "months" }`); `notional` - Money wire object `{ amount: "1000000", currency: "EUR" }` (decimal string amount) in `base_currency`, exchanged on both legs; `domestic_discount_curve_id` / `foreign_discount_curve_id` - quote- and base-currency curves; `base_calendar_id` / `quote_calendar_id` - calendar ids whose joint calendar counts the spot lag and rolls the far date (a composite such as `"target2+usny"` adds a USD gate); `settlement_days` - spot lag in business days; `business_day_convention` - serde name of the far-date roll; `preserve_business_eom` - keep a business month-end near date on the business month-end of the far month (month and year tenors only).
    /// @returns The validated swap with its near and far dates and both calendars set, and no contract rates.
    /// @throws Error - Throws with kind `validation` if `params` is malformed, the currencies coincide, or the notional currency differs from `base_currency`; kind `not_found` if a calendar identifier is unknown; kind `invalid_type` if `params` is not an object or JSON text.
    #[wasm_bindgen(js_name = fromTradeDate)]
    pub fn from_trade_date(
        #[wasm_bindgen(
            unchecked_param_type = "generated.valuations.FxSwapTradeDateParams | JsonInput"
        )]
        params: JsValue,
    ) -> Result<JsFxSwap, JsValue> {
        let params: FxSwapTradeDateParams = crate::utils::input::from_js_json(&params, "params")?;
        FxSwap::from_trade_date(params)
            .map(|inner| JsFxSwap { inner })
            .map_err(crate::utils::to_js_err)
    }
}

instrument_class!(
    /// Typed WASM wrapper for the Rust FX instrument FxSwap.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations, type JsonInput } from "finstack-quant-wasm";
    /// await init();
    /// // The canonical `fx_swap` envelope published with the instrument schema.
    /// const [envelope] = valuations.schema.get("fx_swap.schema.json").examples as JsonInput[];
    /// const swap = valuations.instruments.FxSwap.fromJson(envelope);
    /// console.log(swap.id);
    /// swap.free();
    /// ```
    JsFxSwap,
    "FxSwap",
    FxSwap
);
instrument_surface!(
    JsFxSwap,
    "FxSwap",
    JsFxSwapBuilder,
    "generated.valuations.FxSwap"
);
factories!(JsFxSwap, "FxSwap", FxSwap, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsFxSwap, "FxSwap", |i| {
    /// Effective expiry of the contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's base currency.
    /// @returns Base currency (foreign)
    base_currency as baseCurrency: "Currency" => currency(i.base_currency),
    /// Read the contract's quote currency.
    /// @returns Quote currency (domestic)
    quote_currency as quoteCurrency: "Currency" => currency(i.quote_currency),
    /// Read the contract's near date.
    /// @returns Near leg settlement date (spot leg)
    near_date as nearDate: "string" => date(i.near_date),
    /// Read the contract's far date.
    /// @returns Far leg settlement date (forward leg)
    far_date as farDate: "string" => date(i.far_date),
    /// Read the contract's notional.
    /// @returns Notional amount in base currency (exchanged on near, reversed on far)
    notional as notional: "Money" => money(i.notional),
    /// Read the contract's domestic discount curve id.
    /// @returns Domestic discount curve id (quote currency)
    domestic_discount_curve_id as domesticDiscountCurveId: "string" => json(i.domestic_discount_curve_id),
    /// Read the contract's foreign discount curve id.
    /// @returns Foreign discount curve id (base currency)
    foreign_discount_curve_id as foreignDiscountCurveId: "string" => json(i.foreign_discount_curve_id),
    /// Read the contract's near rate.
    /// @returns Booked near leg FX rate (quote per base, strictly positive finite).
    near_rate as nearRate: "number" => json(i.near_rate),
    /// Read the contract's far rate.
    /// @returns Booked far leg FX rate (quote per base, strictly positive finite).
    far_rate as farRate: "number" => json(i.far_rate),
    /// Read the explicitly rounded booked quote-currency leg magnitude on the near leg.
    /// @returns Optional positive booked near quote-currency leg magnitude, or null.
    near_quote_amount as nearQuoteAmount: "generated.core.Money | null" => json(i.near_quote_amount),
    /// Read the explicitly rounded booked quote-currency leg magnitude on the far leg.
    /// @returns Optional positive booked far quote-currency leg magnitude, or null.
    far_quote_amount as farQuoteAmount: "generated.core.Money | null" => json(i.far_quote_amount),
    /// Read the contract's position direction.
    /// @returns Holder side (`long` receives base on near / pays base on far).
    position as position: "generated.valuations.Position" => json(i.position),
    /// Read the contract's spot value-date basis.
    /// @returns Value-date basis of the active FX spot quote (`cash` or `spot`).
    spot_basis as spotBasis: "generated.valuations.FxSpotBasis" => json(i.spot_basis),
    /// Read the near leg payment status.
    /// @returns Explicit settlement disposition on or after `near_date`, or null.
    near_payment_status as nearPaymentStatus: "generated.valuations.PaymentDisposition | null" => json(i.near_payment_status),
    /// Read the far leg payment status.
    /// @returns Explicit settlement disposition on or after `far_date`, or null.
    far_payment_status as farPaymentStatus: "generated.valuations.PaymentDisposition | null" => json(i.far_payment_status),
    /// Read the contract's base calendar id.
    /// @returns Optional base currency calendar for spot/settlement adjustment metadata.
    base_calendar_id as baseCalendarId: "string | null" => json(i.base_calendar_id),
    /// Read the contract's quote calendar id.
    /// @returns Optional quote currency calendar for spot/settlement adjustment metadata.
    quote_calendar_id as quoteCalendarId: "string | null" => json(i.quote_calendar_id),
});
common_getters!(JsFxSwap, "FxSwap");

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.FxSwap.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsFxSwapBuilder,
    "FxSwapBuilder",
    FxSwapBuilder,
    JsFxSwap,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsFxSwap,
    "FxSwap",
    JsFxSwapBuilder
);

setters!(JsFxSwapBuilder, "FxSwapBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's near date.
    /// @param value - Near leg settlement date (spot leg)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    near_date as nearDate: "string" => js_date,
    /// Set the contract's far date.
    /// @param value - Far leg settlement date (forward leg)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    far_date as farDate: "string" => js_date,
    /// Set the contract's domestic discount curve id.
    /// @param value - Domestic discount curve id (quote currency)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    domestic_discount_curve_id as domesticDiscountCurveId: "string" => id,
    /// Set the contract's foreign discount curve id.
    /// @param value - Foreign discount curve id (base currency)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    foreign_discount_curve_id as foreignDiscountCurveId: "string" => id,
    /// Set the contract's near rate.
    /// @param value - Booked near leg FX rate (quote per base, strictly positive finite).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    near_rate as nearRate: "number" => js_f64,
    /// Set the contract's far rate.
    /// @param value - Booked far leg FX rate (quote per base, strictly positive finite).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    far_rate as farRate: "number" => js_f64,
    /// Set the explicitly rounded booked quote-currency leg magnitude on the near leg.
    /// @param value - Positive `Money` wire object in `quote_currency`, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    near_quote_amount as nearQuoteAmount: "generated.core.Money | null" => opt_wire via near_quote_amount_opt,
    /// Set the explicitly rounded booked quote-currency leg magnitude on the far leg.
    /// @param value - Positive `Money` wire object in `quote_currency`, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    far_quote_amount as farQuoteAmount: "generated.core.Money | null" => opt_wire via far_quote_amount_opt,
    /// Set the contract's position direction.
    /// @param value - Holder side (`long` or `short`).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    position as position: "generated.valuations.Position" => js_wire,
    /// Set the contract's spot value-date basis.
    /// @param value - Value-date basis of the active FX spot quote (`cash` or `spot`).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    spot_basis as spotBasis: "generated.valuations.FxSpotBasis" => js_wire,
    /// Set the near leg payment status.
    /// @param value - Explicit settlement disposition on or after `near_date`, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    near_payment_status as nearPaymentStatus: "generated.valuations.PaymentDisposition | null" => opt_wire via near_payment_status_opt,
    /// Set the far leg payment status.
    /// @param value - Explicit settlement disposition on or after `far_date`, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    far_payment_status as farPaymentStatus: "generated.valuations.PaymentDisposition | null" => opt_wire via far_payment_status_opt,
    /// Set the contract's base calendar id.
    /// @param value - Optional base currency calendar for spot/settlement adjustment metadata.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    base_calendar_id as baseCalendarId: "string | null" => optional_id via base_calendar_id_opt,
    /// Set the contract's quote calendar id.
    /// @param value - Optional quote currency calendar for spot/settlement adjustment metadata.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    quote_calendar_id as quoteCalendarId: "string | null" => optional_id via quote_calendar_id_opt,
});
common_setters!(JsFxSwapBuilder, "FxSwapBuilder");

handle_setters!(JsFxSwapBuilder, "FxSwapBuilder", {
    /// Set the contract's notional.
    /// @param value - Notional amount in base currency (exchanged on near, reversed on far)
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    notional as notional => JsMoney,
    /// Set the contract's base currency.
    /// @param value - Base currency (foreign)
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    base_currency as baseCurrency => JsCurrency,
    /// Set the contract's quote currency.
    /// @param value - Quote currency (domestic)
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    quote_currency as quoteCurrency => JsCurrency,
});
