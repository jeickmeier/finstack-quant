//! An equity holding with a quoted or market-observed share price.

use crate::api::core::market_context::load_market;
use crate::api::core::money::JsMoney;
use crate::utils::to_js_err;
use crate::utils::wire::js_date;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::spot::{Equity, EquityBuilder};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_class = Equity)]
impl JsEquity {
    /// Calculate the dated forward price per share to `deliveryDate` (mirrors Rust `Equity::forward_price_per_share`).
    /// @param marketJson - Canonical market-context JSON supplying spot, discount curve, and optional dividend yield.
    /// @param asOf - ISO-8601 valuation date.
    /// @param deliveryDate - Contractual forward delivery date as an ISO-8601 string (`deliveryDate >= asOf`).
    /// @returns Forward price per share as a `Money` handle in the equity's currency.
    /// @throws Error - Throws with kind `not_found` if spot or discount curve is missing, and kind `validation` if `deliveryDate` precedes `asOf`, an input is malformed, or the prepaid spot after discrete dividends is negative.
    #[wasm_bindgen(js_name = forwardPricePerShare)]
    pub fn forward_price_per_share(
        &self,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(js_name = "deliveryDate", unchecked_param_type = "string")]
        delivery_date: JsValue,
    ) -> Result<JsMoney, JsValue> {
        let market = load_market(&market_json, "marketJson")?;
        let as_of = js_date(&as_of, "asOf")?;
        let delivery_date = js_date(&delivery_date, "deliveryDate")?;
        self.inner
            .forward_price_per_share(&market, as_of, delivery_date)
            .map(|inner| JsMoney { inner })
            .map_err(to_js_err)
    }
}

instrument_class!(
    /// An equity holding with a quoted or market-observed share price.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.Equity.example();
    /// console.log(future.currency);
    /// future.free();
    /// ```
    JsEquity,
    "Equity",
    Equity
);
instrument_surface!(
    JsEquity,
    "Equity",
    JsEquityBuilder,
    "generated.valuations.Equity"
);
factories!(JsEquity, "Equity", Equity, {
    /// Construct the native example for this equity holding.
    /// @returns Validated equity position with its market quote identifiers.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsEquity, "Equity", |i| {
    /// Effective expiry of the equity holding.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Market or holding input for ticker.
    /// @returns Ticker identifying the underlying issuer or index.
    ticker as ticker: "string" => text(i.ticker),
    /// Market or holding input for currency.
    /// @returns ISO currency of the quoted price per share.
    currency as currency: "string" => text(i.currency),
    /// Market or holding input for quantity.
    /// @returns Finite signed number of shares held (fractional shares and 0 are permitted; negative for short positions).
    quantity as quantity: "number" => json(i.quantity),
    /// Market or holding input for quoted spot.
    /// @returns Nonnegative price per share in the quote currency. This price takes precedence over the spot quote identifier.
    quoted_spot as quotedSpot: "number | null" => json(i.quoted_spot),
    /// Market or holding input for spot id.
    /// @returns Market quote identifier for the price per share.
    spot_id as spotId: "string | null" => opt_text(i.spot_id),
    /// Market or holding input for div yield id.
    /// @returns Market quote identifier for the continuously compounded decimal dividend yield.
    div_yield_id as divYieldId: "string | null" => opt_text(i.div_yield_id),
    /// Market or holding input for discrete dividends.
    /// @returns Canonical `DividendEvent` entries for cash dividends on the equity.
    discrete_dividends as discreteDividends: "generated.valuations.Equity['discrete_dividends']" => json(i.discrete_dividends),
    /// Market or holding input for discount curve id.
    /// @returns Identifier of the curve used to discount equity cash flows in the quote currency.
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
});
common_getters!(JsEquity, "Equity");

builder_class!(
    /// Builder for an equity holding.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.Equity.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("EQUITY-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsEquityBuilder,
    "EquityBuilder",
    EquityBuilder,
    JsEquity,
    |b| b.build()
);

to_builder_method!(
    /// Seed an independent builder from the complete equity holding.
    /// @returns Builder carrying the share count, pricing inputs and market identifiers.
    JsEquity,
    "Equity",
    JsEquityBuilder
);

setters!(JsEquityBuilder, "EquityBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the equity holding's ticker.
    /// @param value - Ticker identifying the underlying issuer or index.
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    ticker as ticker: "string" => js_string,
    /// Set the equity holding's currency.
    /// @param value - ISO currency of the quoted price per share.
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    currency as currency: "string" => js_currency,
    /// Set the equity holding's quantity.
    /// @param value - Finite signed number of shares held (fractional shares and 0 are permitted; negative for short positions).
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    quantity as quantity: "number" => js_f64,
    /// Set the equity holding's quoted spot.
    /// @param value - Nonnegative price per share in the quote currency. This price takes precedence over the spot quote identifier.
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    quoted_spot as quotedSpot: "number | null" => opt_f64 via quoted_spot_opt,
    /// Set the equity holding's spot id.
    /// @param value - Market quote identifier for the price per share.
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    spot_id as spotId: "string | null" => optional_id via spot_id_opt,
    /// Set the equity holding's div yield id.
    /// @param value - Market quote identifier for the continuously compounded decimal dividend yield.
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    div_yield_id as divYieldId: "string | null" => optional_id via div_yield_id_opt,
    /// Set the equity holding's discrete dividends.
    /// @param value - Canonical `DividendEvent` entries for cash dividends on the equity.
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    discrete_dividends as discreteDividends: "generated.valuations.Equity['discrete_dividends']" => js_wire,
    /// Set the equity holding's discount curve id.
    /// @param value - Identifier of the curve used to discount equity cash flows in the quote currency.
    /// @returns The active builder.
    /// @throws FinstackError if the input cannot be converted or the builder has been consumed.
    discount_curve_id as discountCurveId: "string" => id,
});
common_setters!(JsEquityBuilder, "EquityBuilder");
