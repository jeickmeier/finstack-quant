//! A paired purchase and sale of agency TBA contracts on distinct value dates.

use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::dollar_roll::{
    DollarRoll, DollarRollBuilder,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// A paired purchase and sale of agency TBA contracts on distinct value dates.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.DollarRoll.example();
    /// console.log(future.id);
    /// future.free();
    /// ```
    JsDollarRoll,
    "DollarRoll",
    DollarRoll
);
instrument_surface!(
    JsDollarRoll,
    "DollarRoll",
    JsDollarRollBuilder,
    "generated.valuations.DollarRoll"
);
factories!(JsDollarRoll, "DollarRoll", DollarRoll, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsDollarRoll, "DollarRoll", |i| {
    /// Effective expiry of the contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's agency.
    /// @returns Agency program.
    agency as agency: "generated.valuations.DollarRoll['agency']" => json(i.agency),
    /// Read the contract's coupon.
    /// @returns Pass-through coupon rate.
    coupon as coupon: "number" => json(i.coupon),
    /// Read the contract's term.
    /// @returns Original loan term.
    term as term: "generated.valuations.DollarRoll['term']" => json(i.term),
    /// Read the contract's notional.
    /// @returns Trade notional (par amount).
    notional as notional: "Money" => money(i.notional),
    /// Read the contract's front settlement year.
    /// @returns Front-month settlement year.
    front_settlement_year as frontSettlementYear: "number" => json(i.front_settlement_year),
    /// Read the contract's front settlement month.
    /// @returns Front-month settlement month (1-12).
    front_settlement_month as frontSettlementMonth: "number" => json(i.front_settlement_month),
    /// Read the contract's back settlement year.
    /// @returns Back-month settlement year.
    back_settlement_year as backSettlementYear: "number" => json(i.back_settlement_year),
    /// Read the contract's back settlement month.
    /// @returns Back-month settlement month (1-12).
    back_settlement_month as backSettlementMonth: "number" => json(i.back_settlement_month),
    /// Read the contract's settlement class.
    /// @returns SIFMA settlement class of the deliverable pools (A/B/C/D), used for both legs. Required: never inferred from agency or term.
    settlement_class as settlementClass: "generated.valuations.DollarRoll['settlement_class']" => json(i.settlement_class),
    /// Read the contract's front settlement date.
    /// @returns Explicit front-month settlement date override. When set, bypasses the SIFMA calendar lookup for the front leg.
    front_settlement_date as frontSettlementDate: "string | null" => opt_date(i.front_settlement_date),
    /// Read the contract's back settlement date.
    /// @returns Explicit back-month settlement date override. When set, bypasses the SIFMA calendar lookup for the back leg.
    back_settlement_date as backSettlementDate: "string | null" => opt_date(i.back_settlement_date),
    /// Read the contract's front price.
    /// @returns Front-month price (sell price).
    front_price as frontPrice: "number" => json(i.front_price),
    /// Read the contract's back price.
    /// @returns Back-month price (buy price).
    back_price as backPrice: "number" => json(i.back_price),
    /// Read the contract's trade date.
    /// @returns Trade date.
    trade_date as tradeDate: "string | null" => opt_date(i.trade_date),
    /// Read the contract's front assumed pool.
    /// @returns Optional explicit assumed pool for the front TBA leg, or null.
    front_assumed_pool as frontAssumedPool: "NonNullable<generated.valuations.AgencyTba['assumed_pool']> | null" => json(i.front_assumed_pool),
    /// Read the contract's back assumed pool.
    /// @returns Optional explicit assumed pool for the back TBA leg, or null.
    back_assumed_pool as backAssumedPool: "NonNullable<generated.valuations.AgencyTba['assumed_pool']> | null" => json(i.back_assumed_pool),
    /// Read the contract's front generic assumptions.
    /// @returns Expressly authored generic collateral assumptions for the front TBA leg, or null.
    front_generic_assumptions as frontGenericAssumptions: "GenericPoolAssumptions | null" => json(i.front_generic_assumptions),
    /// Read the contract's back generic assumptions.
    /// @returns Expressly authored generic collateral assumptions for the back TBA leg, or null.
    back_generic_assumptions as backGenericAssumptions: "GenericPoolAssumptions | null" => json(i.back_generic_assumptions),
    /// Read the contract's front delivery state.
    /// @returns Delivery lifecycle state of the front TBA leg.
    front_delivery_state as frontDeliveryState: "TbaDeliveryState" => json(i.front_delivery_state),
    /// Read the contract's back delivery state.
    /// @returns Delivery lifecycle state of the back TBA leg.
    back_delivery_state as backDeliveryState: "TbaDeliveryState" => json(i.back_delivery_state),
    /// Read the contract's discount curve id.
    /// @returns Discount curve identifier.
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
    /// Read the contract's carry curve id.
    /// @returns Optional explicit carry curve identifier for transporting foregone P&I to back settlement in surviving-face financing, or null.
    carry_curve_id as carryCurveId: "string | null" => opt_text(i.carry_curve_id),
    /// Read the contract's repo curve id.
    /// @returns Optional repo/financing curve identifier (carry-only). Discount curve used by roll specialness to calculate the simple financing rate (DF(front)/DF(back) − 1)/τ over the front/back settlement interval, with τ on ACT/360. The implied financing rate itself is determined by prices and carry. See the carry calculations (see crate::dollar_roll::carry module). Does **not** affect the mark-to-market PV, which always discounts both legs at discount_curve_id. When None, the discount curve rate is used as the reference financing rate for carry analytics.
    repo_curve_id as repoCurveId: "string | null" => opt_text(i.repo_curve_id),
});
common_getters!(JsDollarRoll, "DollarRoll");
to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsDollarRoll,
    "DollarRoll",
    JsDollarRollBuilder
);

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.DollarRoll.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsDollarRollBuilder,
    "DollarRollBuilder",
    DollarRollBuilder,
    JsDollarRoll,
    |b| b.build()
);

setters!(JsDollarRollBuilder, "DollarRollBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's agency.
    /// @param value - Agency program.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    agency as agency: "generated.valuations.DollarRoll['agency']" => js_wire,
    /// Set the contract's coupon.
    /// @param value - Pass-through coupon rate.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    coupon as coupon: "number" => js_f64,
    /// Set the contract's term.
    /// @param value - Original loan term.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    term as term: "generated.valuations.DollarRoll['term']" => js_wire,
    /// Set the contract's front settlement year.
    /// @param value - Front-month settlement year.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    front_settlement_year as frontSettlementYear: "number" => js_int,
    /// Set the contract's front settlement month.
    /// @param value - Front-month settlement month (1-12).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    front_settlement_month as frontSettlementMonth: "number" => js_uint,
    /// Set the contract's back settlement year.
    /// @param value - Back-month settlement year.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    back_settlement_year as backSettlementYear: "number" => js_int,
    /// Set the contract's back settlement month.
    /// @param value - Back-month settlement month (1-12).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    back_settlement_month as backSettlementMonth: "number" => js_uint,
    /// Set the contract's settlement class.
    /// @param value - SIFMA settlement class of the deliverable pools (A/B/C/D), used for both legs. Required: never inferred from agency or term.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    settlement_class as settlementClass: "generated.valuations.DollarRoll['settlement_class']" => js_wire,
    /// Set the contract's front settlement date.
    /// @param value - Explicit front-month settlement date override. When set, bypasses the SIFMA calendar lookup for the front leg.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    front_settlement_date as frontSettlementDate: "string | null" => opt_date via front_settlement_date_opt,
    /// Set the contract's back settlement date.
    /// @param value - Explicit back-month settlement date override. When set, bypasses the SIFMA calendar lookup for the back leg.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    back_settlement_date as backSettlementDate: "string | null" => opt_date via back_settlement_date_opt,
    /// Set the contract's front price.
    /// @param value - Front-month price (sell price).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    front_price as frontPrice: "number" => js_f64,
    /// Set the contract's back price.
    /// @param value - Back-month price (buy price).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    back_price as backPrice: "number" => js_f64,
    /// Set the contract's trade date.
    /// @param value - Trade date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    trade_date as tradeDate: "string | null" => opt_date via trade_date_opt,
    /// Set the contract's front assumed pool.
    /// @param value - Optional explicit assumed pool for the front TBA leg, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    front_assumed_pool as frontAssumedPool: "NonNullable<generated.valuations.AgencyTba['assumed_pool']> | null" => opt_wire via front_assumed_pool_opt,
    /// Set the contract's back assumed pool.
    /// @param value - Optional explicit assumed pool for the back TBA leg, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    back_assumed_pool as backAssumedPool: "NonNullable<generated.valuations.AgencyTba['assumed_pool']> | null" => opt_wire via back_assumed_pool_opt,
    /// Set the contract's front generic assumptions.
    /// @param value - Expressly authored generic collateral assumptions for the front TBA leg, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    front_generic_assumptions as frontGenericAssumptions: "GenericPoolAssumptions | null" => opt_wire via front_generic_assumptions_opt,
    /// Set the contract's back generic assumptions.
    /// @param value - Expressly authored generic collateral assumptions for the back TBA leg, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    back_generic_assumptions as backGenericAssumptions: "GenericPoolAssumptions | null" => opt_wire via back_generic_assumptions_opt,
    /// Set the contract's front delivery state.
    /// @param value - Delivery lifecycle state of the front TBA leg.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    front_delivery_state as frontDeliveryState: "TbaDeliveryState" => js_wire,
    /// Set the contract's back delivery state.
    /// @param value - Delivery lifecycle state of the back TBA leg.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    back_delivery_state as backDeliveryState: "TbaDeliveryState" => js_wire,
    /// Set the contract's discount curve id.
    /// @param value - Discount curve identifier.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    discount_curve_id as discountCurveId: "string" => id,
    /// Set the contract's carry curve id.
    /// @param value - Optional explicit carry curve identifier for transporting foregone P&I to back settlement, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    carry_curve_id as carryCurveId: "string | null" => optional_id via carry_curve_id_opt,
    /// Set the contract's repo curve id.
    /// @param value - Optional repo/financing curve identifier (carry-only). Discount curve used by roll specialness to calculate the simple financing rate (DF(front)/DF(back) − 1)/τ over the front/back settlement interval, with τ on ACT/360. The implied financing rate itself is determined by prices and carry. See the carry calculations (see crate::dollar_roll::carry module). Does **not** affect the mark-to-market PV, which always discounts both legs at discount_curve_id. When None, the discount curve rate is used as the reference financing rate for carry analytics.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    repo_curve_id as repoCurveId: "string | null" => optional_id via repo_curve_id_opt,
});
common_setters!(JsDollarRollBuilder, "DollarRollBuilder");

handle_setters!(JsDollarRollBuilder, "DollarRollBuilder", {
    /// Set the contract's notional.
    /// @param value - Trade notional (par amount).
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    notional as notional => JsMoney,
});

#[wasm_bindgen(js_class = DollarRoll)]
impl JsDollarRoll {
    /// Report the paired physical exchanges of the front-month sale and back-month purchase (mirrors Rust `DollarRoll::physical_exchange`).
    /// @returns `DollarRollPhysicalExchange` plain object with `roll_id`, `front_leg`, and `back_leg`.
    /// @throws Error - Throws with kind `validation` if either TBA leg fails collateral or settlement validation.
    #[wasm_bindgen(js_name = physicalExchange, unchecked_return_type = "DollarRollPhysicalExchange")]
    pub fn physical_exchange(&self) -> Result<JsValue, JsValue> {
        let exchange = self
            .inner
            .physical_exchange()
            .map_err(crate::utils::to_js_err)?;
        crate::utils::to_js_value(&exchange)
    }

    /// Surviving-face dollar-roll carry using an explicit qualified carry curve (mirrors Rust `surviving_face_financing_rate`).
    /// @param marketJson - Canonical market-context JSON supplying `carryCurveId`.
    /// @param carryCurveId - Explicit discount curve identifier used to transport off-date foregone P&I cashflows to the back settlement date.
    /// @returns `DollarRollCarryResult` plain object with implied financing rate, drop, coupon income, principal paydown, and roll days.
    /// @throws Error - Throws with kind `not_found` if `carryCurveId` is missing, and kind `validation` if roll dates, collateral, or discount factors are invalid.
    #[wasm_bindgen(js_name = survivingFaceFinancingRate, unchecked_return_type = "DollarRollCarryResult")]
    pub fn surviving_face_financing_rate(
        &self,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(js_name = "carryCurveId", unchecked_param_type = "string")]
        carry_curve_id: JsValue,
    ) -> Result<JsValue, JsValue> {
        let market = crate::api::core::market_context::load_market(&market_json, "marketJson")?;
        let carry_curve_id = finstack_quant_core::types::CurveId::new(
            crate::utils::input::js_string(&carry_curve_id, "carryCurveId")?,
        );
        let result = finstack_quant_valuations::instruments::fixed_income::dollar_roll::surviving_face_financing_rate(
            &self.inner,
            &market,
            &carry_curve_id,
        )
        .map_err(crate::utils::to_js_err)?;
        #[derive(serde::Serialize)]
        struct CarryResultWire {
            implied_rate: f64,
            drop: f64,
            roll_days: i64,
            coupon_income: f64,
            principal_paydown: f64,
            transported_cash_w: f64,
            surviving_face_pct: f64,
        }
        crate::utils::to_js_value(&CarryResultWire {
            implied_rate: result.implied_rate,
            drop: result.drop,
            roll_days: result.roll_days,
            coupon_income: result.coupon_income,
            principal_paydown: result.principal_paydown,
            transported_cash_w: result.transported_cash_w,
            surviving_face_pct: result.surviving_face_pct,
        })
    }
}
