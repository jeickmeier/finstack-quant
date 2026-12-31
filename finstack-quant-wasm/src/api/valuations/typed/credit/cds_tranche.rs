//! Typed `CdsTranche` and `CdsTrancheBuilder` WASM bindings.

use crate::api::core::money::JsMoney;
use crate::utils::input::{from_js_json, js_string};
use crate::utils::to_js_err;
use crate::utils::wire::js_wire;
use finstack_quant_valuations::instruments::Instrument;
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed wrapper for the Rust `CdsTranche` instrument (synthetic index tranche).
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const cdsTranche = valuations.instruments.CdsTranche.example();
    /// console.log(cdsTranche.id, cdsTranche.toDict());
    /// cdsTranche.free();
    /// ```
    JsCdsTranche,
    "CdsTranche",
    finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche
);

instrument_surface!(
    JsCdsTranche,
    "CdsTranche",
    JsCdsTrancheBuilder,
    "generated.valuations.CdsTranche"
);

to_builder_method!(
    /// Copy this CDS tranche into an independent editable builder.
    /// @returns Builder seeded with the attachment and detachment points, index conventions and pricing overrides.
    JsCdsTranche,
    "CdsTranche",
    JsCdsTrancheBuilder
);

getters!(JsCdsTranche, "CdsTranche", |i| {
        /// Canonical model key used when `model="default"` is passed to `price`.
        /// @returns Registered model key such as `"hazard_rate"` or `"black76"`.
        default_model as defaultModel: "string" => text(Instrument::default_model(i)),
        /// Underlying index name.
        /// @returns The index name.
        index_name as indexName: "generated.valuations.CdsTranche['index_name']" => json(i.index_name),
        /// Index series number.
        /// @returns The series number.
        series as series: "generated.valuations.CdsTranche['series']" => json(i.series),
        /// Attachment point in percent.
        /// @returns Attachment (`3.0` = 3%).
        attach_pct as attachPct: "generated.valuations.CdsTranche['attach_pct']" => json(i.attach_pct),
        /// Detachment point in percent.
        /// @returns Detachment (`7.0` = 7%).
        detach_pct as detachPct: "generated.valuations.CdsTranche['detach_pct']" => json(i.detach_pct),
        /// Tranche notional.
        /// @returns Currency-tagged notional.
        notional as notional: "Money" => money(i.notional),
        /// Scheduled maturity.
        /// @returns The maturity date.
        maturity as maturity: "string" => date(i.maturity),
        /// Contractual running coupon (bp) paid on the tranche premium leg.
        /// @returns Coupon quoted in basis points per annum on the outstanding tranche notional (for example `100.0` for a 100 bp coupon), not as a decimal rate. Accrues on the premium-leg day count.
        coupon_bp as couponBp: "generated.valuations.CdsTranche['coupon_bp']" => json(i.coupon_bp),
        /// Discount curve identifier.
        /// @returns The curve id.
        discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
        /// Credit index identifier for the loss distribution.
        /// @returns The credit index id.
        credit_index_id as creditIndexId: "string" => text(i.credit_index_id),
        /// Direction of the tranche position from the holder's perspective.
        /// @returns Serde string, either `"pay"` (buys protection: pays the running coupon and receives tranche loss payments) or `"receive"` (sells protection: receives the coupon and pays losses), matching the CDS and CDS index `side`.
        side as side: "generated.valuations.CdsTranche['side']" => json(i.side),
        /// First civil day of protection.
        /// @returns ISO calendar date at which protection begins, inclusive.
        first_covered_day as firstCoveredDay: "string" => date(i.first_covered_day),
        /// Contractual coupon schedule.
        /// @returns Quarterly ACT/360 with explicit anchor and calendar, or authored coupon slices.
        schedule as schedule: "generated.valuations.CdsTranche['schedule']" => json(i.schedule),
        /// Tranche settlement and claims.
        /// @returns Protection settlement, same-day cash, quote basis, claims and numerical limits.
        settlement as settlement: "generated.valuations.CdsTranche['settlement']" => json(i.settlement),
        /// Get the contractual index version within its series.
        /// @returns Published index version, starting at one.
        index_version as indexVersion: "number" => json(i.index_version),
        /// Read recognized pool credit events.
        /// @returns Dated incremental losses and recoveries in original pool notional fractions.
        credit_events as creditEvents: "generated.valuations.CdsTranche['credit_events']" => json(i.credit_events),
        /// Read the explicit or calibrated dependence model.
        /// @returns Copula specification or fitted Student-t parameter reference.
        copula as copula: "generated.valuations.CdsTranche['copula']" => json(i.copula),
        /// Upfront payment as `(payment_date, amount)`.
        /// @returns The pair, or `null`.
        upfront as upfront: "[string, Money] | null" => dated_money(i.upfront),
        /// Maturity as seen by the pricer.
        /// @returns The maturity, or `null`.
        expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
});

common_getters!(JsCdsTranche, "CdsTranche");

factories!(JsCdsTranche, "CdsTranche", finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche, {
        /// Canonical CDX.NA.IG 42 equity (0–3%) tranche, USD 10,000,000 (mirrors Rust `CdsTranche::example`): buy protection, 100bp running, maturity 2029-12-20, curves `USD-OIS` / `CDX.NA.IG.HAZARD`.
        /// @returns The example tranche.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example as example,
});

builder_class!(
    /// Fluent builder for `CdsTranche`; one setter per Rust `FinancialBuilder` setter.
    ///
    /// Every setter returns the builder, so calls chain; `build()` validates
    /// and consumes it.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const builder = valuations.instruments.CdsTranche.builder();
    /// console.log(typeof builder.build);
    /// builder.free();
    /// ```
    JsCdsTrancheBuilder,
    "CdsTrancheBuilder",
    finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheBuilder,
    JsCdsTranche,
    |b| b.build()
);

setters!(JsCdsTrancheBuilder, "CdsTrancheBuilder", {
        /// Set the instrument identifier.
        /// @param value - Unique identifier for the tranche trade.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        id as id: "string" => id,
        /// Set the underlying index name.
        /// @param value - Index name, e.g. `"CDX.NA.IG"`, `"CDX.NA.HY"`, `"iTraxx EUR"`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        index_name as indexName: "string" => id,
        /// Set the series number.
        /// @param value - Series number, e.g. `42`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        series as series: "number" => js_uint,
        /// Set the attachment point.
        /// @param value - Attachment point quoted in percent (`0.0` for equity; `3.0` for a tranche attaching at 3%).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        attach_pct as attachPct: "number" => js_f64,
        /// Set the detachment point.
        /// @param value - Detachment in percentage points (`0.5` for 0.5%, `3.0` for 3%).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        detach_pct as detachPct: "number" => js_f64,
        /// Set the maturity date of the tranche.
        /// @param value - Maturity date as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        maturity as maturity: "string" => js_date,
        /// Set the running coupon.
        /// @param value - Running coupon in basis points (`100.0` = 1.00%).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        coupon_bp as couponBp: "number" => js_f64,
        /// Set the discount curve identifier (by quote currency).
        /// @param value - Discount curve identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        discount_curve_id as discountCurveId: "string" => id,
        /// Set the credit index identifier for survival/loss modeling.
        /// @param value - Credit index identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        credit_index_id as creditIndexId: "string" => id,
        /// Set the tranche side (`"pay"` buys protection, `"receive"` sells it).
        /// @param value - Tranche side.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        side as side: "generated.valuations.CdsTranche['side']" => js_wire,
        /// Set first civil day of protection.
        /// @param value - ISO calendar date at which protection begins, inclusive.
        /// @returns The builder for chaining.
        /// @throws Error - Throws on malformed terms or a consumed builder.
        first_covered_day as firstCoveredDay: "string" => js_date,
        /// Set contractual coupon schedule.
        /// @param value - Quarterly ACT/360 with explicit anchor and calendar, or authored coupon slices.
        /// @returns The builder for chaining.
        /// @throws Error - Throws on malformed terms or a consumed builder.
        schedule as schedule: "generated.valuations.CdsTranche['schedule']" => js_wire,
        /// Set tranche settlement and claims.
        /// @param value - Protection settlement, same-day cash, quote basis, claims and numerical limits.
        /// @returns The builder for chaining.
        /// @throws Error - Throws on malformed terms or a consumed builder.
        settlement as settlement: "generated.valuations.CdsTranche['settlement']" => js_wire,
        /// Set the published index version within its series.
        /// @param value - Positive version, starting at one.
        /// @returns This builder.
        /// @throws Error for an invalid index version or a consumed builder.
        index_version as indexVersion: "number" => js_uint,
        /// Set recognized pool credit events, in recognition date order.
        /// @param value - Dated incremental loss and recovery fractions of original pool notional.
        /// @returns This builder.
        /// @throws Error for malformed event data or a consumed builder.
        credit_events as creditEvents: "generated.valuations.CdsTranche['credit_events']" => js_wire,
        /// Choose the dependence law for expected tranche loss.
        /// @param value - Explicit copula specification or fitted Student-t parameter reference.
        /// @returns This builder.
        /// @throws Error for malformed copula data or a consumed builder.
        copula as copula: "generated.valuations.CdsTranche['copula']" => js_wire,
});

common_setters!(JsCdsTrancheBuilder, "CdsTrancheBuilder");

handle_setters!(JsCdsTrancheBuilder, "CdsTrancheBuilder", {
        /// Set the notional amount of the tranche.
        /// @param value - Notional amount of the tranche, as a `Money` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        notional as notional => JsMoney,
});

#[wasm_bindgen(js_class = CdsTranche)]
impl JsCdsTranche {
    /// Create an index tranche from explicit coupon, coverage and settlement terms.
    /// @param id - Unique instrument identifier.
    /// @param params - `CdsTrancheParams`, e.g. from `valuations.instruments.cdsTrancheParamsGaussianEquityTranche`.
    /// @param schedule - Quarterly ACT/360 with an explicit accrual anchor and calendar, or authored coupon slices.
    /// @param terms - Inclusive first covered day, settlement, claims and numerical limits.
    /// @param discountCurveId - Discount curve identifier.
    /// @param creditIndexId - Credit index data identifier (index hazard curve and base correlation).
    /// @param side - Protection direction: `pay` (buy protection) or `receive`.
    /// @returns The validated tranche.
    /// @throws Error - Throws with kind `validation` if `params` or `side` is malformed or the tranche fails validation, and kind `invalid_type` for a wrong argument type.
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.CdsTrancheParams | string")]
        params: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.CdsTranche['schedule']")]
        schedule: JsValue,
        #[wasm_bindgen(
            unchecked_param_type = "Pick<generated.valuations.CdsTranche, 'first_covered_day' | 'settlement'>"
        )]
        terms: JsValue,
        #[wasm_bindgen(js_name = "discountCurveId", unchecked_param_type = "string")]
        discount_curve_id: JsValue,
        #[wasm_bindgen(js_name = "creditIndexId", unchecked_param_type = "string")] credit_index_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "'pay' | 'receive'")] side: JsValue,
    ) -> Result<JsCdsTranche, JsValue> {
        let params: finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheParams =
            from_js_json(&params, "params")?;
        finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche::new(
            js_string(&id, "id")?,
            &params,
            from_js_json(&schedule, "schedule")?,
            from_js_json(&terms, "terms")?,
            js_string(&discount_curve_id, "discountCurveId")?,
            js_string(&credit_index_id, "creditIndexId")?,
            js_wire(&side, "side")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }
}

upfront_setter!(JsCdsTrancheBuilder, "CdsTrancheBuilder");
