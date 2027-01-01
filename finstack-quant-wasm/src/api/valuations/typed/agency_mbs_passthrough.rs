//! An agency mortgage pass-through with projected scheduled and prepaid principal.

use crate::api::core::dates::JsDayCount;
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyMbsPassthroughBuilder,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// An agency mortgage pass-through with projected scheduled and prepaid principal.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.AgencyMbsPassthrough.example();
    /// console.log(future.id);
    /// future.free();
    /// ```
    JsAgencyMbsPassthrough,
    "AgencyMbsPassthrough",
    AgencyMbsPassthrough
);
instrument_surface!(
    JsAgencyMbsPassthrough,
    "AgencyMbsPassthrough",
    JsAgencyMbsPassthroughBuilder,
    "generated.valuations.AgencyMbsPassthrough"
);
factories!(JsAgencyMbsPassthrough, "AgencyMbsPassthrough", AgencyMbsPassthrough, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsAgencyMbsPassthrough, "AgencyMbsPassthrough", |i| {
    /// Effective expiry of the contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's pool id.
    /// @returns Pool identifier (CUSIP or internal pool ID).
    pool_id as poolId: "string" => text(i.pool_id),
    /// Read the contract's agency.
    /// @returns Agency program (FNMA, FHLMC, GNMA).
    agency as agency: "generated.valuations.AgencyMbsPassthrough['agency']" => json(i.agency),
    /// Read the contract's pool type.
    /// @returns Pool type label (generic or specified). Informational only: no pricing, prepayment or metric calculation reads it.
    pool_type as poolType: "generated.valuations.AgencyMbsPassthrough['pool_type']" => json(i.pool_type),
    /// Read the contract's original face.
    /// @returns Original face amount (initial principal balance).
    original_face as originalFace: "Money" => money(i.original_face),
    /// Read the contract's current face.
    /// @returns Current face amount (remaining principal balance).
    current_face as currentFace: "Money" => money(i.current_face),
    /// Read the contract's wac.
    /// @returns Weighted average coupon (gross rate on underlying mortgages).
    wac as wac: "number" => json(i.wac),
    /// Read the contract's coupon.
    /// @returns Net pass-through coupon paid to the investor, as an annual decimal (0.04 = 4%): wac less the servicing and guarantee fees.
    coupon as coupon: "number" => json(i.coupon),
    /// Read the contract's servicing fee bp.
    /// @returns Optional disclosed annual servicing fee in basis points (25.0 = 0.25%), retained as provenance; null when omitted.
    servicing_fee_bp as servicingFeeBp: "number | null" => json(i.servicing_fee_bp),
    /// Read the contract's guarantee fee bp.
    /// @returns Optional disclosed annual agency guarantee fee (g-fee) in basis points (25.0 = 0.25%), retained as provenance; null when omitted.
    guarantee_fee_bp as guaranteeFeeBp: "number | null" => json(i.guarantee_fee_bp),
    /// Read the contract's wam months.
    /// @returns Remaining weighted average maturity in months as of the valuation date (current WAM, not the original term). Loan age for seasoning ramps comes separately from issue_loan_age_months and issue_date.
    wam_months as wamMonths: "number" => json(i.wam_months),
    /// Read the contract's issue loan age months.
    /// @returns Weighted average loan age in whole months at the start of the issue month: the pool's disclosed loan age (WALA) less the calendar months since issue. It places the pool on the PSA/CDR ramp. 0 means loans that begin amortizing in the issue month. Required.
    issue_loan_age_months as issueLoanAgeMonths: "number" => json(i.issue_loan_age_months),
    /// Read the contract's issue date.
    /// @returns Issue date of the pool.
    issue_date as issueDate: "string" => date(i.issue_date),
    /// Read the contract's last paid accrual end.
    /// @returns End date of the latest accrual period whose delayed P&I payment has settled and is already reflected in current_face. When omitted, pricing infers the latest paid period from the agency payment-delay rule and as_of.
    last_paid_accrual_end as lastPaidAccrualEnd: "string | null" => opt_date(i.last_paid_accrual_end),
    /// Read the contract's maturity.
    /// @returns Legal maturity date.
    maturity as maturity: "string" => date(i.maturity),
    /// Read the contract's payment rule.
    /// @returns Explicit monthly distribution date, business-day adjustment, and qualified holiday calendar rule.
    payment_rule as paymentRule: "MbsPaymentRule" => json(i.payment_rule),
    /// Read the contract's factor vintage metadata.
    /// @returns Optional factor-vintage and publication metadata, or null when unset.
    factor_vintage as factorVintage: "FactorVintage | null" => json(i.factor_vintage),
    /// Read the contract's pending distributions.
    /// @returns Determined prior-month P&I distributions carried separately from the continuing balance projection.
    pending_distributions as pendingDistributions: "PendingDistribution[]" => json(i.pending_distributions),
    /// Read the contract's terminal principal rule.
    /// @returns Optional separately authorized terminal principal discharge rule, or null when unset.
    terminal_principal_rule as terminalPrincipalRule: "TerminalPrincipalRule | null" => json(i.terminal_principal_rule),
    /// Read the contract's prepayment spec.
    /// @returns Prepayment model specification.
    prepayment_spec as prepaymentSpec: "generated.valuations.AgencyMbsPassthrough['prepayment_spec']" => json(i.prepayment_spec),
    /// Read the contract's prepayment response policy.
    /// @returns Optional explicit refinancing-rate response policy for effective rate risk and MC OAS, or null when unset.
    prepayment_response as prepaymentResponse: "PrepaymentResponseSpec | null" => json(i.prepayment_response),
    /// Read the contract's discount curve id.
    /// @returns Discount curve identifier for pricing.
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
    /// Read the contract's day count.
    /// @returns Day count convention for accrual.
    day_count as dayCount: "DayCount" => day_count(i.day_count),
});
common_getters!(JsAgencyMbsPassthrough, "AgencyMbsPassthrough");
to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsAgencyMbsPassthrough,
    "AgencyMbsPassthrough",
    JsAgencyMbsPassthroughBuilder
);

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.AgencyMbsPassthrough.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsAgencyMbsPassthroughBuilder,
    "AgencyMbsPassthroughBuilder",
    AgencyMbsPassthroughBuilder,
    JsAgencyMbsPassthrough,
    |b| b.build()
);

setters!(JsAgencyMbsPassthroughBuilder, "AgencyMbsPassthroughBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's pool id.
    /// @param value - Pool identifier (CUSIP or internal pool ID).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    pool_id as poolId: "string" => id,
    /// Set the contract's agency.
    /// @param value - Agency program (FNMA, FHLMC, GNMA).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    agency as agency: "generated.valuations.AgencyMbsPassthrough['agency']" => js_wire,
    /// Set the contract's pool type.
    /// @param value - Pool type label (generic or specified). Informational only: no pricing, prepayment or metric calculation reads it.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    pool_type as poolType: "generated.valuations.AgencyMbsPassthrough['pool_type']" => js_wire,
    /// Set the contract's wac.
    /// @param value - Weighted average coupon (gross rate on underlying mortgages).
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    wac as wac: "number" => js_f64,
    /// Set the contract's coupon.
    /// @param value - Net pass-through coupon paid to the investor, as an annual decimal (0.04 = 4%): wac less the servicing and guarantee fees.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    coupon as coupon: "number" => js_f64,
    /// Set the contract's servicing fee bp.
    /// @param value - Optional disclosed annual servicing fee in basis points (25.0 = 0.25%), or null to omit.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    servicing_fee_bp as servicingFeeBp: "number | null" => opt_f64 via servicing_fee_bp_opt,
    /// Set the contract's guarantee fee bp.
    /// @param value - Optional disclosed annual agency guarantee fee (g-fee) in basis points (25.0 = 0.25%), or null to omit.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    guarantee_fee_bp as guaranteeFeeBp: "number | null" => opt_f64 via guarantee_fee_bp_opt,
    /// Set the contract's wam months.
    /// @param value - Remaining weighted average maturity in months as of the valuation date (current WAM, not the original term). Loan age for seasoning ramps comes separately from issue_loan_age_months and issue_date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    wam_months as wamMonths: "number" => js_uint,
    /// Set the contract's issue loan age months.
    /// @param value - Weighted average loan age in whole months at the start of the issue month: the pool's disclosed loan age (WALA) less the calendar months since issue. It places the pool on the PSA/CDR ramp. 0 means loans that begin amortizing in the issue month. Required.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    issue_loan_age_months as issueLoanAgeMonths: "number" => js_uint,
    /// Set the contract's issue date.
    /// @param value - Issue date of the pool.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    issue_date as issueDate: "string" => js_date,
    /// Set the contract's last paid accrual end.
    /// @param value - End date of the latest accrual period whose delayed P&I payment has settled and is already reflected in current_face. When omitted, pricing infers the latest paid period from the agency payment-delay rule and as_of.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    last_paid_accrual_end as lastPaidAccrualEnd: "string | null" => opt_date via last_paid_accrual_end_opt,
    /// Set the contract's maturity.
    /// @param value - Legal maturity date.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    maturity as maturity: "string" => js_date,
    /// Set the contract's payment rule.
    /// @param value - Explicit monthly distribution date, business-day adjustment, and qualified holiday calendar rule.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    payment_rule as paymentRule: "MbsPaymentRule" => js_wire,
    /// Set the contract's factor vintage metadata.
    /// @param value - Optional factor-vintage and publication metadata, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    factor_vintage as factorVintage: "FactorVintage | null" => opt_wire via factor_vintage_opt,
    /// Set the contract's pending distributions.
    /// @param value - Determined prior-month P&I distributions carried separately from the continuing balance projection.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    pending_distributions as pendingDistributions: "PendingDistribution[]" => js_wire,
    /// Set the contract's terminal principal rule.
    /// @param value - Optional separately authorized terminal principal discharge rule, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    terminal_principal_rule as terminalPrincipalRule: "TerminalPrincipalRule | null" => opt_wire via terminal_principal_rule_opt,
    /// Set the contract's prepayment spec.
    /// @param value - Prepayment model specification.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    prepayment_spec as prepaymentSpec: "generated.valuations.AgencyMbsPassthrough['prepayment_spec']" => js_wire,
    /// Set the contract's prepayment response policy.
    /// @param value - Optional explicit refinancing-rate response policy for effective rate risk and MC OAS, or null to clear.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    prepayment_response as prepaymentResponse: "PrepaymentResponseSpec | null" => opt_wire via prepayment_response_opt,
    /// Set the contract's discount curve id.
    /// @param value - Discount curve identifier for pricing.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    discount_curve_id as discountCurveId: "string" => id,
});
common_setters!(JsAgencyMbsPassthroughBuilder, "AgencyMbsPassthroughBuilder");

handle_setters!(JsAgencyMbsPassthroughBuilder, "AgencyMbsPassthroughBuilder", {
    /// Set the contract's original face.
    /// @param value - Original face amount (initial principal balance).
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    original_face as originalFace => JsMoney,
    /// Set the contract's current face.
    /// @param value - Current face amount (remaining principal balance).
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    current_face as currentFace => JsMoney,
    /// Set the contract's day count.
    /// @param value - Day count convention for accrual.
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    day_count as dayCount => JsDayCount,
});

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McOasSolverControlsWire {
    bracket: (f64, f64),
    spread_tolerance: f64,
    max_iterations: usize,
    price_residual_tolerance: f64,
}

#[derive(serde::Serialize)]
struct FrozenStripZSpreadResultWire {
    z_spread: f64,
    dirty_target: f64,
    model_price: f64,
    price_residual: f64,
    bracket: (f64, f64),
}

fn parse_mc_oas_solver_controls(
    value: &JsValue,
) -> Result<
    finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::McOasSolverControls,
    JsValue,
> {
    let wire: McOasSolverControlsWire = crate::utils::input::from_js_json(value, "controls")?;
    Ok(
        finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::McOasSolverControls {
            bracket: wire.bracket,
            spread_tolerance: wire.spread_tolerance,
            max_iterations: wire.max_iterations,
            price_residual_tolerance: wire.price_residual_tolerance,
        },
    )
}

#[wasm_bindgen(js_class = AgencyMbsPassthrough)]
impl JsAgencyMbsPassthrough {
    /// Solve frozen-strip continuous Z-spread against a settlement dirty price target (mirrors Rust `frozen_strip_z_spread`).
    /// @param dirtyTarget - Authorized settlement dirty price target in native currency (finite, positive).
    /// @param marketJson - Canonical market-context JSON supplying the pool's discount curve.
    /// @param settlement - Buyer ISO-8601 settlement date.
    /// @param controls - `McOasSolverControls` object or JSON (`bracket`, `spread_tolerance`, `price_residual_tolerance`, `max_iterations`).
    /// @returns `FrozenStripZSpreadResult` plain object (`z_spread`, `dirty_target`, `model_price`, `price_residual`, `bracket`).
    /// @throws Error - Throws with kind `validation` if inputs or controls are invalid or the target is unbracketed, and kind `not_found` if the discount curve is missing.
    #[wasm_bindgen(js_name = frozenStripZSpread, unchecked_return_type = "FrozenStripZSpreadResult")]
    pub fn frozen_strip_z_spread(
        &self,
        #[wasm_bindgen(js_name = "dirtyTarget", unchecked_param_type = "number")]
        dirty_target: JsValue,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] settlement: JsValue,
        #[wasm_bindgen(unchecked_param_type = "McOasSolverControls | string")] controls: JsValue,
    ) -> Result<JsValue, JsValue> {
        let dirty_target = crate::utils::input::js_f64(&dirty_target, "dirtyTarget")?;
        let market = crate::api::core::market_context::load_market(&market_json, "marketJson")?;
        let settlement = crate::utils::wire::js_date(&settlement, "settlement")?;
        let controls = parse_mc_oas_solver_controls(&controls)?;
        let result = finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::frozen_strip_z_spread(
            &self.inner,
            dirty_target,
            &market,
            settlement,
            &controls,
        )
        .map_err(crate::utils::to_js_err)?;
        crate::utils::to_js_value(&FrozenStripZSpreadResultWire {
            z_spread: result.z_spread,
            dirty_target: result.dirty_target,
            model_price: result.model_price,
            price_residual: result.price_residual,
            bracket: result.bracket,
        })
    }

    /// Solve frozen-strip continuous Z-spread from a clean price quote per 100 current face (mirrors Rust `frozen_strip_z_spread_from_clean`).
    /// @param cleanPricePct - Clean quote as a percentage of current face (e.g. `98.5`).
    /// @param marketJson - Canonical market-context JSON supplying the pool's discount curve.
    /// @param settlement - Buyer ISO-8601 settlement date.
    /// @param controls - `McOasSolverControls` object or JSON (`bracket`, `spread_tolerance`, `price_residual_tolerance`, `max_iterations`).
    /// @returns `FrozenStripZSpreadResult` plain object (`z_spread`, `dirty_target`, `model_price`, `price_residual`, `bracket`).
    /// @throws Error - Throws with kind `validation` if inputs or controls are invalid or the target is unbracketed, and kind `not_found` if the discount curve is missing.
    #[wasm_bindgen(js_name = frozenStripZSpreadFromClean, unchecked_return_type = "FrozenStripZSpreadResult")]
    pub fn frozen_strip_z_spread_from_clean(
        &self,
        #[wasm_bindgen(js_name = "cleanPricePct", unchecked_param_type = "number")]
        clean_price_pct: JsValue,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] settlement: JsValue,
        #[wasm_bindgen(unchecked_param_type = "McOasSolverControls | string")] controls: JsValue,
    ) -> Result<JsValue, JsValue> {
        let clean_price_pct = crate::utils::input::js_f64(&clean_price_pct, "cleanPricePct")?;
        let market = crate::api::core::market_context::load_market(&market_json, "marketJson")?;
        let settlement = crate::utils::wire::js_date(&settlement, "settlement")?;
        let controls = parse_mc_oas_solver_controls(&controls)?;
        let result = finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::frozen_strip_z_spread_from_clean(
            &self.inner,
            clean_price_pct,
            &market,
            settlement,
            &controls,
        )
        .map_err(crate::utils::to_js_err)?;
        crate::utils::to_js_value(&FrozenStripZSpreadResultWire {
            z_spread: result.z_spread,
            dirty_target: result.dirty_target,
            model_price: result.model_price,
            price_residual: result.price_residual,
            bracket: result.bracket,
        })
    }
}
