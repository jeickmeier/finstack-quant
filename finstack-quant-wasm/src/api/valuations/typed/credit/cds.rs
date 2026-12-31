//! Typed `CreditDefaultSwap` and `CreditDefaultSwapBuilder` WASM bindings.

use crate::api::core::money::JsMoney;
use crate::api::valuations::typed::arg;
use crate::utils::to_js_err;
use finstack_quant_valuations::instruments::Instrument;
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed wrapper for the Rust `CreditDefaultSwap` instrument (single-name CDS).
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const creditDefaultSwap = valuations.instruments.CreditDefaultSwap.example();
    /// console.log(creditDefaultSwap.id, creditDefaultSwap.toDict());
    /// creditDefaultSwap.free();
    /// ```
    JsCreditDefaultSwap,
    "CreditDefaultSwap",
    finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap
);

instrument_surface!(
    JsCreditDefaultSwap,
    "CreditDefaultSwap",
    JsCreditDefaultSwapBuilder,
    "generated.valuations.CreditDefaultSwap"
);

to_builder_method!(
    /// Copy this credit default swap into an independent editable builder.
    /// @returns Builder seeded with the premium and protection legs, upfront election and pricing overrides.
    JsCreditDefaultSwap,
    "CreditDefaultSwap",
    JsCreditDefaultSwapBuilder
);

getters!(JsCreditDefaultSwap, "CreditDefaultSwap", |i| {
        /// Same-day premium and actual upfront cash election.
        /// @returns True when payments dated on the valuation date are still owed.
        include_valuation_date_cashflows as includeValuationDateCashflows: "boolean" => json(i.include_valuation_date_cashflows),
        /// Canonical model key used when `model="default"` is passed to `price`.
        /// @returns Registered model key such as `"hazard_rate"` or `"black76"`.
        default_model as defaultModel: "string" => text(Instrument::default_model(i)),
        /// Notional amount of protection.
        /// @returns Currency-tagged notional.
        notional as notional: "Money" => money(i.notional),
        /// Protection perspective.
        /// @returns `"pay"` (buy protection) or `"receive"` (sell protection).
        side as side: "generated.valuations.CreditDefaultSwap['side']" => json(i.side),
        /// ISDA regional convention (serde name).
        /// @returns `"isda_na"`, `"isda_eu"`, `"isda_as"` or `"custom"`.
        convention as convention: "generated.valuations.CreditDefaultSwap['convention']" => json(i.convention),
        /// Premium (fixed coupon) leg specification.
        /// @returns The premium leg.
        premium_leg as premiumLeg: "generated.valuations.CreditDefaultSwap['premium_leg']" => json(i.premium_leg),
        /// Protection (default-contingent) leg specification.
        /// @returns The protection leg.
        protection_leg as protectionLeg: "generated.valuations.CreditDefaultSwap['protection_leg']" => json(i.protection_leg),
        /// Valuation presentation convention (serde name).
        /// @returns `"bloomberg_cdsw_clean"` (default), `"bloomberg_cdsw_clean_full_premium"`, `"isda_dirty"` or `"quant_lib_isda_parity"`.
        valuation_convention as valuationConvention: "NonNullable< generated.valuations.CreditDefaultSwap['valuation_convention'] >" => json(i.valuation_convention),
        /// Booked upfront payment as `(payment_date, amount)`. The buyer pays positive amounts on the supplied date, independently of spot settlement.
        /// @returns The upfront pair, or `null` when the trade has no upfront.
        upfront as upfront: "[string, Money] | null" => dated_money(i.upfront),
        /// Explicit ISDA documentation clause (serde name).
        /// @returns The clause, or `null` when derived from the convention.
        doc_clause as docClause: "NonNullable<generated.valuations.CreditDefaultSwap['doc_clause']> | null" => json(i.doc_clause),
        /// Effective documentation clause after convention-based resolution (mirrors Rust `doc_clause_effective`).
        /// @returns `"xr14"` for `isda_na` / `isda_as` / `custom`, `"mm14"` for `isda_eu`, or the explicit clause resolved to its 2014 variant.
        doc_clause_effective as docClauseEffective: "string" => json(i.doc_clause_effective()),
        /// Protection effective date for a forward-starting CDS.
        /// @returns The date, or `null` when protection starts with the premium leg.
        protection_effective_date as protectionEffectiveDate: "string | null" => opt_date(i.protection_effective_date),
        /// Date protection starts (mirrors Rust `protection_start`).
        /// @returns `protection_effective_date` when set, else the premium start date.
        protection_start as protectionStart: "string" => date(i.protection_start()),
        /// OTC margin specification in serde form.
        /// @returns The `OtcMarginSpec` plain object, or `null` for unmargined trades.
        margin_spec as marginSpec: "NonNullable<generated.valuations.CreditDefaultSwap['margin_spec']> | null" => json(i.margin_spec),
        /// Premium-leg end date as seen by the pricer.
        /// @returns The scheduled maturity, or `null`.
        expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
});

common_getters!(JsCreditDefaultSwap, "CreditDefaultSwap");

factories!(JsCreditDefaultSwap, "CreditDefaultSwap", finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap, {
        /// Canonical 5-year USD 10,000,000 investment-grade payer CDS (mirrors Rust `CreditDefaultSwap::example`): `isda_na` convention, 100bp running spread, 40% recovery, curves `USD-OIS` / `CORP-HAZARD`, premium 2024-03-20 to 2029-03-20.
        /// @returns The example CDS.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example as example,
});

#[wasm_bindgen(js_class = CreditDefaultSwap)]
impl JsCreditDefaultSwap {
    /// Create a CDS on the standard terms of a regional ISDA convention.
    ///
    /// The registry selects premium terms by regional convention and notional
    /// currency, using the region's default record when no currency-specific
    /// record exists. For example, `"isda_as"` uses `jpto` for JPY and `auce`
    /// for AUD. The standard schedule uses quarterly 20th dates.
    ///
    /// Protection pays at default. The default clean spot quote rebates current
    /// accrual through trade-date close at T+3 business days on the premium
    /// calendar. A fully earned interim coupon receives no rebate. The clean
    /// par spread in basis points sets the value before upfront payments to
    /// zero. Use `toBuilder()` for a contractual protection lag or dated upfront.
    /// @param convention - Regional ISDA convention: `"isda_na"`, `"isda_eu"`, `"isda_as"` or `"custom"`.
    /// @param couponBp - Contractual running premium coupon in basis points as an exact decimal string (`"100"` = 1% a year).
    /// @param params - `CdsTradeParams` (plain object or JSON text), every key required: `id`; `notional` - strictly positive Money wire object `{ amount: "10000000", currency: "USD" }` (decimal string amount) on which both legs are computed; `side` - `"pay"` (buy protection) or `"receive"`; `start` / `end` - ISO-8601 premium accrual start and scheduled maturity; `recovery_rate` - decimal fraction of par (`0.4` = 40%); `discount_curve_id`; `credit_curve_id` - hazard curve; `include_valuation_date_cashflows` - true when payments dated on the valuation date are still owed.
    /// @returns The validated CDS.
    /// @throws Error - Throws with kind `validation` if `convention` is not one of the four labels, `couponBp` is not a valid decimal string, `params` is malformed or the instrument fails validation (start after end, recovery outside `[0, 1]`). Throws with kind `not_found` if neither a currency-specific record nor a regional default exists, and kind `invalid_type` if `convention` is not a string, `couponBp` is not a string or `params` is not an object or JSON text.
    #[wasm_bindgen(js_name = fromConvention)]
    pub fn from_convention(
        #[wasm_bindgen(
            unchecked_param_type = "generated.valuations.CreditDefaultSwap['convention']"
        )]
        convention: JsValue,
        #[wasm_bindgen(js_name = "couponBp", unchecked_param_type = "string")] coupon_bp: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.CdsTradeParams | JsonInput")]
        params: JsValue,
    ) -> Result<JsCreditDefaultSwap, JsValue> {
        let convention: finstack_quant_valuations::market::conventions::CdsConvention =
            arg::js_wire(&convention, "convention")?;
        let coupon_bp = arg::exact_decimal(&coupon_bp, "couponBp")?;
        let params: finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams =
            arg::from_js_json(&params, "params")?;
        finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap::from_convention(
            convention, coupon_bp, params,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }
}

builder_class!(
    /// Fluent builder for `CreditDefaultSwap`; one setter per Rust `FinancialBuilder` setter.
    ///
    /// Every setter returns the builder, so calls chain; `build()` validates
    /// and consumes it.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const builder = valuations.instruments.CreditDefaultSwap.builder();
    /// console.log(typeof builder.build);
    /// builder.free();
    /// ```
    JsCreditDefaultSwapBuilder,
    "CreditDefaultSwapBuilder",
    finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwapBuilder,
    JsCreditDefaultSwap,
    |b| b.build()
);

setters!(JsCreditDefaultSwapBuilder, "CreditDefaultSwapBuilder", {
        /// Elect whether to include payments due on the valuation date.
        /// @param value - True when same-day premium and actual upfront are still owed.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` for non-boolean inputs or `validation` once the builder is consumed.
        include_valuation_date_cashflows as includeValuationDateCashflows: "boolean" => js_bool,
        /// Set the instrument identifier.
        /// @param value - Unique identifier for the CDS.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        id as id: "string" => id,
        /// Set the protection buyer/seller perspective.
        /// @param value - `"pay"` to buy protection (pay premium), `"receive"` to sell protection (receive premium).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        side as side: "generated.valuations.CreditDefaultSwap['side']" => js_wire,
        /// Set the ISDA regional convention.
        /// @param value - Use `"isda_na"` for North America, `"isda_eu"` for Europe, `"isda_as"` for Asia-Pacific or `"custom"` for bespoke terms. The leg specifications supply the schedule and protection lag.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        convention as convention: "generated.valuations.CreditDefaultSwap['convention']" => js_wire,
        /// Set the premium leg specification.
        /// @param value - Premium leg specification.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        premium_leg as premiumLeg: "generated.valuations.CreditDefaultSwap['premium_leg']" => from_js_json,
        /// Set the protection leg specification.
        /// @param value - Credit curve, recovery fraction and contractual payment lag. Set `settlement_delay` to zero for payment at default or a positive number of business days with an explicit `premium_leg.calendar_id` (such as `"weekends_only"`) for deferred payment.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        protection_leg as protectionLeg: "generated.valuations.CreditDefaultSwap['protection_leg']" => from_js_json,
        /// Set the valuation presentation convention.
        /// @param value - `"bloomberg_cdsw_clean"` (default) reports clean valuation-date PV with the accrued rebate. `"bloomberg_cdsw_clean_full_premium"` uses the full premium annuity for the quoted par spread. `"isda_dirty"` reports dirty PV and `"quant_lib_isda_parity"` follows QuantLib `IsdaCdsEngine`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        valuation_convention as valuationConvention: "NonNullable<generated.valuations.CreditDefaultSwap['valuation_convention']>" => js_wire,
        /// Set the ISDA documentation clause for restructuring credit events.
        /// @param value - One of the four 2014 ISDA restructuring elections, a regional ISDA corporate default, or `"custom"`. If never set, the effective clause is derived from the CDS convention (see `CreditDefaultSwap.doc_clause_effective`).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        doc_clause as docClause: "NonNullable<generated.valuations.CreditDefaultSwap['doc_clause']>" => js_wire,
        /// Set the protection effective date for a forward-starting CDS.
        /// @param value - Date on which credit protection begins; must satisfy `premium.start <= value <= premium.end` as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        protection_effective_date as protectionEffectiveDate: "string" => js_date,
        /// Set the OTC margin (CSA / initial-margin) specification.
        /// @param value - Rust `OtcMarginSpec` in serde form (plain object or JSON string); cleared CDS use the `cleared` form, bilateral CDS need a SIMM credit classification.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        margin_spec as marginSpec: "NonNullable<generated.valuations.CreditDefaultSwap['margin_spec']>" => from_js_json,
});

common_setters!(JsCreditDefaultSwapBuilder, "CreditDefaultSwapBuilder");

handle_setters!(JsCreditDefaultSwapBuilder, "CreditDefaultSwapBuilder", {
        /// Set the strictly positive protection notional.
        /// @param value - Notional amount, as a `Money` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        notional as notional => JsMoney,
});

upfront_setter!(JsCreditDefaultSwapBuilder, "CreditDefaultSwapBuilder");
