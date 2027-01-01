//! Typed bond future construction and pricing.

use super::fixed_income::JsBond;
use crate::api::core::market_context::load_market;
use crate::utils::input::js_string;
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond_future::{
    self as rust, BondFuture, BondFutureBasis, BondFutureBuilder, UstContract,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Exchange-listed bond future valued on the cheapest bond of its deliverable basket, found at every valuation.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.BondFuture.example();
    /// console.log(future.terms.contracts);
    /// future.free();
    /// ```
    JsBondFuture,
    "BondFuture",
    BondFuture
);
instrument_surface!(
    JsBondFuture,
    "BondFuture",
    JsBondFutureBuilder,
    "generated.valuations.BondFuture"
);
factories!(JsBondFuture, "BondFuture", BondFuture, {
    /// Construct a representative US Treasury future.
    /// @returns Listed contract with two deliverable Treasury notes.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsBondFuture, "BondFuture", |i| {
    /// Effective expiry of the listed contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Return the contract's position and lifecycle terms.
    /// @returns Independent listed quantity, price units, marks and settlement terms.
    terms as terms: "generated.valuations.ListedFutureTerms" => json(i.terms),
    /// First eligible delivery date.
    /// @returns ISO-8601 delivery start date.
    delivery_start as deliveryStart: "string" => date(i.delivery_start),
    /// Money-market day count of the implied repo rate.
    /// @returns `"act_360"` or `"act_365f"`.
    repo_day_count as repoDayCount: "generated.valuations.BondFuture['repo_day_count']" => json(i.repo_day_count),
    /// Basket of eligible deliverable bonds with their conversion factors.
    /// @returns Ordered deliverable basket entries.
    deliverable_basket as deliverableBasket: "generated.valuations.DeliverableBond[]" => json(i.deliverable_basket),
    /// Financing and discount curve identifier.
    /// @returns Curve identifier used for carrying the deliverables when no repo curve is set.
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
    /// Optional repo financing curve identifier the deliverables are financed on.
    /// @returns Repo curve identifier, or `null`.
    repo_curve_id as repoCurveId: "string | null" => opt_text(i.repo_curve_id),
});
common_getters!(JsBondFuture, "BondFuture");
to_builder_method!(
    /// Seed an independent builder from the complete listed contract.
    /// @returns Builder carrying the terms, financing inputs and deliverable basket.
    JsBondFuture,
    "BondFuture",
    JsBondFutureBuilder
);

builder_class!(
    /// Builder for a listed bond future.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.BondFuture.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("TY-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsBondFutureBuilder,
    "BondFutureBuilder",
    BondFutureBuilder,
    JsBondFuture,
    |b| b.build()
);

setters!(JsBondFutureBuilder, "BondFutureBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's terms.
    /// @param value - Listed quantity, multiplier, trade price, exchange marks and lifecycle dates.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    terms as terms: "generated.valuations.ListedFutureTerms" => js_wire,
    /// Set the contract's delivery start.
    /// @param value - First eligible delivery date as a date or ISO string.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    delivery_start as deliveryStart: "string" => js_date,
    /// Set the money-market day count of the implied repo rate.
    /// @param value - `"act_360"` for USD and EUR contracts or `"act_365f"` for GBP contracts.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    repo_day_count as repoDayCount: "generated.valuations.BondFuture['repo_day_count']" => js_wire,
    /// Set the contract's deliverable basket.
    /// @param value - Nonempty list of eligible bonds, each a bond spec with its positive conversion factor. A clean price quoted on a bond is its market price.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    deliverable_basket as deliverableBasket: "readonly generated.valuations.DeliverableBond[]" => js_wire,
    /// Set the contract's discount curve id.
    /// @param value - Funding curve identifier used for carrying the deliverables when no repo curve is supplied.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    discount_curve_id as discountCurveId: "string" => id,
    /// Set the contract's repo curve id.
    /// @param value - Optional financing curve the deliverables are financed on.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    repo_curve_id as repoCurveId: "string" => id,
});
common_setters!(JsBondFutureBuilder, "BondFutureBuilder");

/// Basis, carry and implied repo rate of every deliverable of a bond future, with the cheapest marked (mirrors Rust `bond_future_basis`).
///
/// The cheapest bond to deliver has the highest implied repo rate: the simple rate on the future's repo day count at which buying the bond at its dirty price on its settlement date and delivering it for the invoice price breaks even, coupons received before delivery reinvested at that rate.
/// @param future - Borrowed `BondFuture` handle; it is not consumed. Its quoted or official price is used when it has one, otherwise the model price.
/// @param marketJson - Canonical market-context JSON holding the curves of every deliverable bond and the financing curve.
/// @param asOf - ISO-8601 valuation date; each bond settles on its own convention.
/// @returns `BondFutureBasis` plain object: `futures_price`, `delivery_date`, `ctd_bond_id` and `rows` in basket order, each with `bond_id`, `conversion_factor`, `clean_price`, `dirty_price`, `invoice_price`, `gross_basis`, `carry` and `net_basis` in points per 100 face, `implied_repo` as a decimal (`null` when delivery is not after settlement) and `is_ctd`.
/// @throws Error - Throws with kind `not_found` if a curve is missing, and kind `validation` if the market JSON or `asOf` is malformed or the contract has stopped trading and has no settlement price.
#[wasm_bindgen(js_name = bondFutureBasis, unchecked_return_type = "generated.valuations.BondFutureBasis")]
pub fn bond_future_basis(
    future: &JsBondFuture,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<JsValue, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    to_js_value(&rust::bond_future_basis(&future.inner, &market, as_of).map_err(to_js_err)?)
}

/// One row per deliverable of a bond-future basis report (mirrors Rust `BondFutureBasis::to_table`).
///
/// Python reaches the same table through `BondFutureBasis.to_pandas`.
/// @param basis - `BondFutureBasis` plain object or JSON string, as `bondFutureBasis` returns it.
/// @returns `TableEnvelope` in basket order with columns `bond_id`, `clean_price`, `dirty_price`, `conversion_factor`, `invoice_price`, `gross_basis`, `carry`, `net_basis`, `implied_repo` (nullable decimal) and `is_ctd` (boolean).
/// @throws Error - Throws with kind `validation` if `basis` does not match the `BondFutureBasis` schema.
#[wasm_bindgen(js_name = bondFutureBasisTable, unchecked_return_type = "TableEnvelope")]
pub fn bond_future_basis_table(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.BondFutureBasis | string")]
    basis: JsValue,
) -> Result<JsValue, JsValue> {
    let basis: BondFutureBasis = crate::utils::input::from_js_json(&basis, "basis")?;
    crate::utils::to_js_table_numeric(&basis.to_table().map_err(to_js_err)?)
}

/// CME conversion factor of a U.S. Treasury security for one delivery month (mirrors Rust `ust_conversion_factor`).
///
/// The price per 1 of face at which the security yields 6% on the first day of the delivery month. For a listed contract the factor CME publishes is authoritative.
/// @param contract - Product code of the futures contract; it decides whether the time to maturity is rounded down to a month or a quarter.
/// @param bond - Borrowed `Bond` handle; it is not consumed. A level fixed coupon paid twice a year, not callable or puttable. Its eligibility for the contract is not checked.
/// @param deliveryMonth - ISO-8601 date anywhere in the delivery month.
/// @returns The conversion factor, a pure number with four decimals.
/// @throws Error - Throws with kind `validation` if the product code is unknown, the bond is not a level semiannual fixed-coupon bond without exercise rights, or it matures by the first day of the delivery month.
#[wasm_bindgen(js_name = ustConversionFactor)]
pub fn ust_conversion_factor(
    #[wasm_bindgen(
        unchecked_param_type = "'ZT' | 'Z3N' | 'ZF' | 'ZN' | 'TN' | 'TWE' | 'ZB' | 'UB'"
    )]
    contract: JsValue,
    bond: &JsBond,
    #[wasm_bindgen(js_name = "deliveryMonth", unchecked_param_type = "string")]
    delivery_month: JsValue,
) -> Result<f64, JsValue> {
    let contract: UstContract = js_string(&contract, "contract")?
        .parse()
        .map_err(to_js_err)?;
    let delivery_month = js_date(&delivery_month, "deliveryMonth")?;
    rust::ust_conversion_factor(contract, &bond.inner, delivery_month).map_err(to_js_err)
}

/// Compute the delivery invoice for an assigned deliverable bond on a delivery date (mirrors Rust `delivery_invoice`).
/// @param future - Borrowed `BondFuture` handle governing the delivery window and basket.
/// @param bondId - Identifier of the assigned eligible bond in the basket.
/// @param invoiceMark - Official settlement price in points per 100 face (finite, positive).
/// @param deliveredFace - Face amount delivered (finite, positive).
/// @param deliveryDate - Actual ISO-8601 delivery date within `[delivery_start, terms.settlement_date]`.
/// @param marketJson - Canonical market-context JSON used to resolve the bond's schedule and delivery accrued interest.
/// @param asOf - ISO-8601 valuation/information date for schedule resolution.
/// @returns `BondFutureDeliveryInvoice` plain object with clean invoice, accrued interest, and total dirty invoice.
/// @throws Error - Throws with kind `validation` if `bondId` is not in the basket, `deliveryDate` is outside the delivery window, or numeric inputs are non-positive, and kind `not_found` if required market data is missing.
#[wasm_bindgen(js_name = deliveryInvoice, unchecked_return_type = "BondFutureDeliveryInvoice")]
pub fn delivery_invoice(
    future: &JsBondFuture,
    #[wasm_bindgen(js_name = "bondId", unchecked_param_type = "string")] bond_id: JsValue,
    #[wasm_bindgen(js_name = "invoiceMark", unchecked_param_type = "number")] invoice_mark: JsValue,
    #[wasm_bindgen(js_name = "deliveredFace", unchecked_param_type = "number")]
    delivered_face: JsValue,
    #[wasm_bindgen(js_name = "deliveryDate", unchecked_param_type = "string")]
    delivery_date: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<JsValue, JsValue> {
    let bond_id = js_string(&bond_id, "bondId")?;
    let invoice_mark = crate::utils::input::js_f64(&invoice_mark, "invoiceMark")?;
    let delivered_face = crate::utils::input::js_f64(&delivered_face, "deliveredFace")?;
    let delivery_date = js_date(&delivery_date, "deliveryDate")?;
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    to_js_value(
        &rust::delivery_invoice(
            &future.inner,
            &bond_id,
            invoice_mark,
            delivered_face,
            delivery_date,
            &market,
            as_of,
        )
        .map_err(to_js_err)?,
    )
}
