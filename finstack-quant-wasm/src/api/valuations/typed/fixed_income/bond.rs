//! Typed `Bond` and `BondBuilder` WASM bindings.

use super::super::data::JsMertonMcConfig;
use crate::api::core::money::JsMoney;
use crate::utils::input::{from_js_json, js_f64, js_string};
use crate::utils::to_js_err;
use crate::utils::wire::js_date;
use finstack_quant_core::dates::StubKind;
use finstack_quant_valuations::instruments::Instrument;
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed wrapper for the canonical Rust Bond instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { core, valuations } from "finstack-quant-wasm";
    /// await init();
    /// const bond = valuations.instruments.Bond.example();
    /// const market = new core.MarketContext();
    /// market.insert(core.DiscountCurve.flat("USD-OIS", "2024-06-30", 0.03, "act_365f"));
    /// const result = valuations.instruments.priceInstrument(bond.toJson(), market.toJson(), "2024-06-30", "default");
    /// console.log(result.value.amount, result.value.currency);
    /// ```
    JsBond,
    "Bond",
    finstack_quant_valuations::instruments::fixed_income::bond::Bond
);

#[wasm_bindgen(js_class = Bond)]
impl JsBond {
    /// Return a copy of this bond with a different coupon-schedule stub rule.
    ///
    /// Mirrors Rust `Bond::with_stub`; the receiver is not modified.
    /// @param stub - Stub policy: `none`, `short_front`, `short_back`,
    /// `long_front`, or `long_back`.
    /// @returns A new bond whose coupon schedule uses `stub`.
    /// @throws Error - Throws with kind `validation` if `stub` is not a known stub policy.
    #[wasm_bindgen(js_name = withStub)]
    pub fn with_stub(
        &self,
        #[wasm_bindgen(
            unchecked_param_type = "'none' | 'short_front' | 'short_back' | 'long_front' | 'long_back'"
        )]
        stub: JsValue,
    ) -> Result<JsBond, JsValue> {
        let stub: &str = &js_string(&stub, "stub")?;
        let inner = self
            .inner
            .clone()
            .with_stub(stub.parse::<StubKind>().map_err(to_js_err)?)
            .map_err(to_js_err)?;
        Ok(JsBond { inner })
    }

    /// Create a floating-rate bond (FRN) from a named market convention preset.
    ///
    /// Mirrors Rust `Bond::floating_with_convention`. The preset supplies the
    /// payment and settlement calendars, business-day convention and settlement lag. The coupon is
    /// `forward index + spread_bp`.
    /// @param params - `FloatingBondParams` (plain object or JSON text): `id`, `notional` (Money wire object),
    /// `forward_curve_id`, `spread_bp` (basis points as a decimal string), `issue_date`,
    /// `maturity`, `frequency`, `day_count`, `quote_compounding`, and `discount_curve_id`.
    /// @param convention - Bond convention preset: `us_treasury`, `us_agency`,
    /// `german_bund`, `uk_gilt`, `french_oat`, `jgb`, `us_corporate`, or
    /// `eur_corporate`.
    /// @returns The validated floating-rate note.
    /// @throws Error - Throws with kind `validation` if `params` is malformed,
    /// `convention` is not a known preset, or bond validation fails, and kind
    /// `invalid_type` for a wrong argument type.
    #[wasm_bindgen(js_name = floatingWithConvention)]
    pub fn floating_with_convention(
        #[wasm_bindgen(
            unchecked_param_type = "generated.valuations.FloatingBondParams | JsonInput"
        )]
        params: JsValue,
        #[wasm_bindgen(
            unchecked_param_type = "'us_treasury' | 'us_agency' | 'german_bund' | 'uk_gilt' | 'french_oat' | 'jgb' | 'us_corporate' | 'eur_corporate'"
        )]
        convention: JsValue,
    ) -> Result<JsBond, JsValue> {
        let params: finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams =
            from_js_json(&params, "params")?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            params,
            js_string(&convention, "convention")?
                .parse::<finstack_quant_valuations::instruments::fixed_income::BondConvention>()
                .map_err(to_js_err)?,
        )
        .map(|inner| JsBond { inner })
        .map_err(to_js_err)
    }

    /// Create a zero-coupon bond that pays `notional` at maturity.
    ///
    /// Mirrors Rust `Bond::zero_coupon`.
    /// @param id - Unique instrument identifier.
    /// @param notional - Principal repaid at maturity.
    /// @param issueDate - Issue date as an ISO-8601 string (`"YYYY-MM-DD"`).
    /// @param maturity - Maturity date as an ISO-8601 string (`"YYYY-MM-DD"`).
    /// @param quoteCompounding - Compounding of the bond's z-spread and OAS quotes, in `Compounding` wire form (`"continuous"`, `"simple"` or `{ periodic: n }`); required.
    /// @param discountCurveId - Discount curve identifier used for pricing.
    /// @returns The validated zero-coupon bond.
    /// @throws Error - Throws with kind `validation` if a date is malformed or
    /// bond validation fails (e.g. maturity not after issue_date).
    #[wasm_bindgen(js_name = zeroCoupon)]
    pub fn zero_coupon(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        notional: &JsMoney,
        #[wasm_bindgen(js_name = "issueDate", unchecked_param_type = "string")] issue_date: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] maturity: JsValue,
        #[wasm_bindgen(
            js_name = "quoteCompounding",
            unchecked_param_type = "generated.valuations.Bond['quote_compounding']"
        )]
        quote_compounding: JsValue,
        #[wasm_bindgen(js_name = "discountCurveId", unchecked_param_type = "string")]
        discount_curve_id: JsValue,
    ) -> Result<JsBond, JsValue> {
        let inner = finstack_quant_valuations::instruments::fixed_income::bond::Bond::zero_coupon(
            js_string(&id, "id")?,
            notional.inner,
            js_date(&issue_date, "issueDate")?,
            js_date(&maturity, "maturity")?,
            crate::utils::wire::js_wire(&quote_compounding, "quoteCompounding")?,
            js_string(&discount_curve_id, "discountCurveId")?,
        )
        .map_err(to_js_err)?;
        Ok(JsBond { inner })
    }
}

factories!(JsBond, "Bond", finstack_quant_valuations::instruments::fixed_income::bond::Bond, {
        /// Canonical example bond (mirrors Rust `Bond::example`): a 10-year US
        /// Treasury, USD 1,000,000 at 4.25%, issued 2024-01-15.
        /// @returns The example bond.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example as example,
        /// Canonical example floating-rate note (mirrors Rust `Bond::example_floating`):
        /// USD SOFR 3M + 150bp with a 0% index floor.
        /// @returns The example floating-rate note.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example_floating as exampleFloating,
        /// Canonical example callable bond (mirrors Rust `Bond::example_callable`):
        /// a 5% semi-annual bond with a declining call schedule.
        /// @returns The example callable bond.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example_callable as exampleCallable,
        /// Canonical example amortizing bond (mirrors Rust `Bond::example_amortizing`):
        /// a 4% semi-annual bond with a scheduled principal amortization.
        /// @returns The example amortizing bond.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example_amortizing as exampleAmortizing,
});

instrument_surface!(JsBond, "Bond", JsBondBuilder, "generated.valuations.Bond");

getters!(JsBond, "Bond", |i| {
        /// Principal amount of the bond.
        /// @returns Currency-tagged principal.
        notional as notional: "Money" => money(i.notional),
        /// Issue date of the bond.
        /// @returns The contractual issue date.
        issue_date as issueDate: "string" => date(i.issue_date),
        /// Maturity (final redemption) date.
        /// @returns The contractual maturity date.
        maturity as maturity: "string" => date(i.maturity),
        /// Coupon/cashflow specification in serde form.
        /// @returns One-key plain object: `{"fixed": {...}}`, `{"floating": {...}}`, `{"step_up": {...}}`, `{"amortizing": {...}}`, `{"zero_coupon": {...}}`, or `{"custom": {...}}`.
        cashflow_spec as cashflowSpec: "generated.valuations.Bond['cashflow_spec']" => json(i.cashflow_spec),
        /// Quote compounding of the z-spread and OAS (spread pricing, quote inversion and CS01), stated independently of the coupon frequency.
        /// @returns The `Compounding` wire value.
        quote_compounding as quoteCompounding: "generated.valuations.Bond['quote_compounding']" => json(i.quote_compounding),
        /// Discount curve identifier.
        /// @returns Curve id used for discounting.
        discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
        /// Hazard curve identifier for `hazard_rate` and `rates_credit` pricing.
        /// @returns Curve id, or `null` when no credit-consuming model is configured.
        credit_curve_id as creditCurveId: "string | null" => opt_text(i.credit_curve_id),
        /// Repo (financing) discount curve identifier.
        /// @returns Curve id, or `null`.
        repo_curve_id as repoCurveId: "string | null" => opt_text(i.repo_curve_id),
        /// Call/put schedule in serde form.
        /// @returns `{"calls": [...], "puts": [...]}` or `null` for a bullet bond.
        call_put as callPut: "NonNullable<generated.valuations.Bond['call_put']> | null" => json(i.call_put),
        /// Return-floor specification (minimum MOIC / XIRR) in serde form.
        /// @returns The spec plain object, or `null`.
        return_floor as returnFloor: "NonNullable<generated.valuations.Bond['return_floor']> | null" => json(i.return_floor),
        /// Explicit original issue investment binding for issue-to-exit return metrics (`moic`, `moic_to_worst`).
        /// @returns The `IssuePrice` wire value, or `null`.
        issue_price as issuePrice: "NonNullable<generated.valuations.Bond['issue_price']> | null" => json(i.issue_price),
        /// Authoritative frozen ledger of covered settled cash receipts through `through_date`.
        /// @returns The `SettledCashHistory` plain object, or `null`.
        settled_history as settledHistory: "NonNullable<generated.valuations.Bond['settled_history']> | null" => json(i.settled_history),
        /// Optional explicit quoted-yield compounding basis elected for registered yield-risk metrics and constant-yield carry.
        /// @returns The `YieldCompounding` wire value, or `null` when using the canonical Street basis.
        yield_risk_compounding as yieldRiskCompounding: "NonNullable<generated.valuations.Bond['yield_risk_compounding']> | null" => json(i.yield_risk_compounding),
        /// Optional rates-only lattice grid admission policy (`"exact_nodes"` or `"snapped_steps"`).
        /// @returns The `TreeGridPolicy` string, or `null` (defaults to `"exact_nodes"`).
        tree_grid_policy as treeGridPolicy: "NonNullable<generated.valuations.Bond['tree_grid_policy']> | null" => json(i.tree_grid_policy),
        /// Regular-way settlement and ex-coupon conventions in serde form.
        /// @returns The business-day lag, ex-coupon days, optional calendar IDs and the record-date convention, or `null` when unset. An omitted settlement calendar uses the payment calendar.
        settlement_convention as settlementConvention: "Pick< generated.valuations.Bond, 'settlement_days' | 'settlement_calendar_id' | 'ex_coupon_days' | 'ex_coupon_calendar_id' | 'ex_coupon_after_record' > | null" => json(i.settlement_convention),
        /// Settlement lag in business days.
        /// @returns The lag, or `null` when no settlement convention is set.
        settlement_days as settlementDays: "number | null" => json(i.settlement_days()),
        /// Ex-coupon period in business days.
        /// @returns The period, or `null` when no settlement convention is set.
        ex_coupon_days as exCouponDays: "number | null" => json(i.ex_coupon_days()),
        /// Whether coupons depend on forward-curve projection (FRNs).
        /// @returns `true` for floating (or amortizing-floating) cashflow specs.
        has_floating_coupons as hasFloatingCoupons: "boolean" => json(i.has_floating_coupons()),
        /// Fixed coupon terms (rate, schedule with frequency and day count, cash/PIK type), for a fixed bond or an amortizing bond over a fixed base.
        /// @returns The `FixedCouponSpec` plain object, or `null` for floating and step-up coupons.
        fixed_coupon as fixedCoupon: "generated.cashflows.FixedCouponSpec | null" => json(i.fixed_coupon()),
        /// Floating coupon terms (index, spread, reset rules and schedule), for an FRN or an amortizing bond over a floating base.
        /// @returns The `FloatingCouponSpec` plain object, or `null` for fixed and step-up coupons.
        floating_coupon as floatingCoupon: "generated.cashflows.FloatingCouponSpec | null" => json(i.floating_coupon()),
        /// Canonical model key used when `model="default"` is passed to `price`.
        /// @returns Registered model key such as `"discounting"` or `"black76"`.
        default_model as defaultModel: "string" => text(Instrument::default_model(i)),
        /// Expiry date exposed by the Rust `Instrument` trait.
        /// @returns The expiry/maturity date, or `null` when the instrument type reports none.
        expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
});

common_getters!(JsBond, "Bond");

to_builder_method!(
    /// Seed an independent builder from the complete bond contract.
    /// @returns Builder carrying contractual dates, cashflow terms, curves and overrides.
    JsBond,
    "Bond",
    JsBondBuilder
);

builder_class!(
    /// Fluent builder for `Bond`; one setter per Rust `FinancialBuilder` setter.
    ///
    /// Every setter returns the builder, so calls chain; `build()` validates
    /// and consumes it.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const builder = valuations.instruments.Bond.builder();
    /// console.log(typeof builder.build);
    /// builder.free();
    /// ```
    JsBondBuilder,
    "BondBuilder",
    finstack_quant_valuations::instruments::fixed_income::bond::BondBuilder,
    JsBond,
    |b| b.build()
);

setters!(JsBondBuilder, "BondBuilder", {
        /// Set the quote compounding of the z-spread and OAS (required; never derived from the coupon frequency).
        /// @param value - `Compounding` wire value: `"continuous"`, `"simple"` or `{ periodic: n }`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        quote_compounding as quoteCompounding: "generated.valuations.Bond['quote_compounding']" => js_wire,
        /// Set the instrument identifier.
        /// @param value - Instrument identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        id as id: "string" => id,
        /// Set the required contractual issue date.
        /// @param value - Required contractual issue date as an ISO-8601 string. `build()` throws when it is not set.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        issue_date as issueDate: "string" => js_date,
        /// Set the maturity date.
        /// @param value - Maturity date as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        maturity as maturity: "string" => js_date,
        /// Set the coupon/cashflow specification.
        /// @param value - Rust `CashflowSpec` in serde form (plain object or JSON string), e.g. `{"fixed": {"coupon_type": "cash", "rate": "0.05", "schedule": {...}}}` (copy `Bond.example().cashflow_spec`).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        cashflow_spec as cashflowSpec: "generated.valuations.Bond['cashflow_spec']" => from_js_json,
        /// Set the discount curve identifier.
        /// @param value - Discount curve identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        discount_curve_id as discountCurveId: "string" => id,
        /// Set the hazard curve identifier for `hazard_rate` and `rates_credit` pricing.
        /// @param value - Hazard curve identifier for scalar or joint rates-credit pricing.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        credit_curve_id as creditCurveId: "string" => id,
        /// Set the repo (financing) discount curve identifier.
        /// @param value - Repo (financing) discount curve identifier.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        repo_curve_id as repoCurveId: "string" => id,
        /// Set the call/put schedule.
        /// @param value - Rust `CallPutSchedule` in serde form (plain object or JSON string), e.g. `{"calls": [{"start": "2027-01-15", "end": "2029-01-15", "price_pct_of_par": 100.0}], "puts": []}`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        call_put as callPut: "NonNullable<generated.valuations.Bond['call_put']>" => from_js_json,
        /// Set the return-floor specification (minimum MOIC / XIRR on early redemption).
        /// @param value - Rust `ReturnFloorSpec` in serde form (plain object or JSON string) with explicit `kind`, `issue_price`, and `window`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        return_floor as returnFloor: "NonNullable<generated.valuations.Bond['return_floor']>" => from_js_json,
        /// Set the explicit original issue investment binding for issue-to-exit return metrics.
        /// @param value - Rust `IssuePrice` in serde form (`"par"`, `{"pct_of_par": 98.0}`, or `{"amount": {...}}`), or `null` to clear.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        issue_price as issuePrice: "NonNullable<generated.valuations.Bond['issue_price']> | null" => opt_wire via issue_price_opt,
        /// Set the authoritative frozen ledger of covered settled cash receipts.
        /// @param value - Rust `SettledCashHistory` in serde form (`{"through_date": "YYYY-MM-DD", "flows": [...]}`), or `null` to clear.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        settled_history as settledHistory: "NonNullable<generated.valuations.Bond['settled_history']> | null" => opt_wire via settled_history_opt,
        /// Set the explicit quoted-yield compounding basis for registered yield-risk metrics and constant-yield carry.
        /// @param value - Rust `YieldCompounding` in serde form (`"street"`, `"moosmuller"`, or `{"rate": ...}`), or `null` to clear.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        yield_risk_compounding as yieldRiskCompounding: "NonNullable<generated.valuations.Bond['yield_risk_compounding']> | null" => opt_wire via yield_risk_compounding_opt,
        /// Set the rates-only lattice time-grid admission policy.
        /// @param value - Rust `TreeGridPolicy` (`"exact_nodes"` or `"snapped_steps"`), or `null` to clear.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        tree_grid_policy as treeGridPolicy: "NonNullable<generated.valuations.Bond['tree_grid_policy']> | null" => opt_wire via tree_grid_policy_opt,
        /// Set the settlement convention (settlement lag and ex-coupon period).
        /// @param value - Rust `BondSettlementConvention` in serde form. For U.S. Treasury secondary settlement use `{"settlement_days": 1, "settlement_calendar_id": "ficc_gsd"}`. An omitted settlement calendar uses the payment calendar. Set `ex_coupon_after_record` when settlement on the record date retains the coupon.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        settlement_convention as settlementConvention: "Pick< generated.valuations.Bond, 'settlement_days' | 'settlement_calendar_id' | 'ex_coupon_days' | 'ex_coupon_calendar_id' | 'ex_coupon_after_record' >" => from_js_json,
});

common_setters!(JsBondBuilder, "BondBuilder");

handle_setters!(JsBondBuilder, "BondBuilder", {
        /// Set the principal amount.
        /// @param value - Principal amount, as a `Money` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        notional as notional => JsMoney,
});

#[wasm_bindgen(js_class = Bond)]
impl JsBond {
    /// Price the bond with the Merton structural Monte Carlo engine.
    ///
    /// Mirrors Rust `Bond::price_merton_mc`: simulates the issuer's asset
    /// value, defaults on a barrier crossing, and prices cash, PIK and toggle
    /// coupons path by path. The estimator count, antithetic flag and seed
    /// label must be supplied explicitly in `instrument_pricing_overrides.model_config`
    /// (`mc_paths`, `mc_antithetic`, `mc_seed_scenario`).
    /// @param config - Merton Monte Carlo configuration built with `MertonMcConfig`.
    /// @param discountRate - Flat continuously compounded risk-free rate as a decimal (`0.04` = 4%).
    /// @param asOf - ISO-8601 valuation date.
    /// @param capture - Optional capture request for selected trajectories from this valuation. Omit to disable path retention.
    /// @returns `MertonMcResult` with prices per 100 face. `expected_shortfall_95` is the signed benchmark loss over the worst 5% of physical path mass as a fraction of initial face. Benchmark diagnostics are null without a positive no-default PV or explicit elections for toggle dates.
    /// @throws Error - Throws with kind `validation` if `asOf` is malformed or the bond or configuration is invalid, kind `invalid_type` if `discountRate` is not a number, and kind `computation` if the simulation fails.
    #[wasm_bindgen(js_name = priceMertonMc, unchecked_return_type = "MertonMcResult")]
    pub fn price_merton_mc(
        &self,
        config: &JsMertonMcConfig,
        #[wasm_bindgen(js_name = "discountRate", unchecked_param_type = "number")]
        discount_rate: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(
            unchecked_optional_param_type = "generated.models.PathRequest | string | null"
        )]
        capture: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let capture = crate::utils::input::opt_from_js_json(capture.as_ref(), "capture")?;
        let discount_rate = js_f64(&discount_rate, "discountRate")?;
        let as_of = js_date(&as_of, "asOf")?;
        crate::api::models::capture::result_value(
            &self
                .inner
                .price_merton_mc(&config.inner, discount_rate, as_of, capture.as_ref())
                .map_err(to_js_err)?,
        )
    }
}
