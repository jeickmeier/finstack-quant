//! Typed contracts and fluent builders for inflation-linked bonds.

use super::fixed_income::JsBond;
use crate::api::core::dates::JsTenor;
use crate::api::core::market_context::load_market;
use crate::api::core::money::JsMoney;
use crate::utils::input::{from_js_json, js_f64, opt_from_js_json};
use crate::utils::to_js_err;
use crate::utils::wire::{js_date, js_parse, js_wire};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::inflation_linked_bond::{
    self as ilb, InflationLinkedBond, InflationLinkedBondBuilder, RealYieldConvention,
    RealYieldSolverControls,
};
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Bond whose nominal cashflows follow the contractual CPI indexation rules.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const bond = valuations.instruments.InflationLinkedBond.example();
    /// console.log(bond.realCoupon);
    /// bond.free();
    /// ```
    JsInflationLinkedBond,
    "InflationLinkedBond",
    InflationLinkedBond
);
instrument_surface!(
    JsInflationLinkedBond,
    "InflationLinkedBond",
    JsInflationLinkedBondBuilder,
    "generated.valuations.InflationLinkedBond"
);
factories!(JsInflationLinkedBond, "InflationLinkedBond", InflationLinkedBond, {
    /// Construct the canonical inflation-linked bond example.
    /// @returns A validated bond with a contractual real coupon and CPI base.
    /// @throws FinstackError if the example's terms are invalid.
    example as example,
});
getters!(JsInflationLinkedBond, "InflationLinkedBond", |i| {
    /// Effective maturity after contractual calendar adjustment.
    /// @returns The ISO maturity date, or null when date adjustment fails.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Native default pricing model.
    /// @returns The registered model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the bond's notional.
    /// @returns Positive face amount in real terms, with its nominal payment currency.
    notional as notional: "Money" => money(i.notional),
    /// Read the bond's issue date.
    /// @returns Contractual issue date before payment-date adjustments.
    issue_date as issueDate: "string" => date(i.issue_date),
    /// Read the bond's maturity.
    /// @returns Contractual maturity before payment-date adjustments.
    maturity as maturity: "string" => date(i.maturity),
    /// Read the bond's real coupon.
    /// @returns Exact annual real coupon as a decimal rate, such as 0.025 for 2.5 percent.
    real_coupon as realCoupon: "string" => text(i.real_coupon),
    /// Read the bond's frequency.
    /// @returns Positive coupon interval, such as 6M for semiannual payments.
    frequency as frequency: "Tenor" => tenor(i.frequency),
    /// Read the bond's day count.
    /// @returns Accrual year-fraction convention, such as 30_360.
    day_count as dayCount: "DayCount" => day_count(i.day_count),
    /// Read the bond's base date.
    /// @returns Reference CPI date from the issue terms, which may differ from the issue date.
    base_date as baseDate: "string" => date(i.base_date),
    /// Read the bond's base cpi.
    /// @returns Positive contractual base index level in CPI points.
    base_cpi as baseCpi: "number" => json(i.base_cpi),
    /// Read the bond's indexation method.
    /// @returns Indexation convention: tips, canadian, uk, french or japanese.
    indexation_method as indexationMethod: "NonNullable<generated.valuations.InflationLinkedBond['indexation_method']>" => json(i.indexation_method),
    /// Read the bond's lag.
    /// @returns Contractual observation shift, using 3M for three calendar months, 90D for 90 days or none.
    lag as lag: "string" => text(i.lag),
    /// Read the bond's deflation protection.
    /// @returns Protected payments: none, maturity_only or all_payments.
    deflation_protection as deflationProtection: "NonNullable<generated.valuations.InflationLinkedBond['deflation_protection']>" => json(i.deflation_protection),
    /// Read the bond's floor vol surface id.
    /// @returns Black strike surface ID for unpublished protected CPI ratios.
    floor_vol_surface_id as floorVolSurfaceId: "string | null" => opt_text(i.floor_vol_surface_id),
    /// Read the bond's business day convention.
    /// @returns Payment-date adjustment. Omit the setter to use modified_following.
    business_day_convention as businessDayConvention: "NonNullable<generated.valuations.InflationLinkedBond['business_day_convention']>" => json(i.business_day_convention),
    /// Read the bond's stub.
    /// @returns Coupon stub convention. Omit the setter to use short_front.
    stub as stub: "NonNullable<generated.valuations.InflationLinkedBond['stub']>" => json(i.stub),
    /// Read the bond's calendar id.
    /// @returns Holiday calendar driving contractual payment adjustment.
    calendar_id as calendarId: "string | null" => opt_text(i.calendar_id),
    /// Read the bond's discount curve id.
    /// @returns Nominal discount curve ID used for projected nominal cash.
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
    /// Read the bond's inflation index id.
    /// @returns ID shared by the realized CPI series and projected CPI curve.
    inflation_index_id as inflationIndexId: "string" => text(i.inflation_index_id),
    /// Read the contractual CPI publication identity.
    /// @returns Series, reference base, seasonal adjustment, currency and release selection.
    /// @throws FinstackError when the identity cannot be serialized.
    inflation_series as inflationSeries: "InflationSeries" => json(i.inflation_series),
    /// Read the elected real-yield quoting convention.
    /// @returns `"street"`, `"tips_auction"`, `"uk_dmo3_month"`, or `"french_cno_annual"`.
    real_yield_convention as realYieldConvention: "RealYieldConvention" => json(i.real_yield_convention),
    /// Read the optional explicit real-yield solver controls.
    /// @returns `RealYieldSolverControls` plain object, or null.
    real_yield_solver_controls as realYieldSolverControls: "RealYieldSolverControls | null" => json(i.real_yield_solver_controls),
    /// Read the optional index-ratio reference date override.
    /// @returns ISO-8601 date, or null.
    index_ratio_reference_date as indexRatioReferenceDate: "string | null" => opt_date(i.index_ratio_reference_date),
    /// Read the optional comparable nominal benchmark bond for breakeven inflation.
    /// @returns Serialized `Bond` object, or null.
    nominal_benchmark_bond as nominalBenchmarkBond: "generated.valuations.Bond | null" => json(i.nominal_benchmark_bond),
});
common_getters!(JsInflationLinkedBond, "InflationLinkedBond");
to_builder_method!(
    /// Copy the native terms into an editable builder.
    /// @returns A builder retaining the exact coupon, terms, and overrides.
    JsInflationLinkedBond,
    "InflationLinkedBond",
    JsInflationLinkedBondBuilder
);

builder_class!(
    /// Fluent authoring of inflation-linked bond terms.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const builder = valuations.instruments.InflationLinkedBond.builder().id("TIPS");
    /// builder.free();
    /// ```
    JsInflationLinkedBondBuilder,
    "InflationLinkedBondBuilder",
    InflationLinkedBondBuilder,
    JsInflationLinkedBond,
    |b| b.build()
);
setters!(JsInflationLinkedBondBuilder, "InflationLinkedBondBuilder", {
    /// Set the bond's id.
    /// @param value - Stable contract identifier used for pricing and metric keys.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    id as id: "string" => id,
    /// Set the bond's issue date.
    /// @param value - Contractual issue date before payment-date adjustments.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    issue_date as issueDate: "string" => js_date,
    /// Set the bond's maturity.
    /// @param value - Contractual maturity before payment-date adjustments.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    maturity as maturity: "string" => js_date,
    /// Set the bond's day count.
    /// @param value - Accrual year-fraction convention, such as 30_360.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    day_count as dayCount: "generated.valuations.InflationLinkedBond['day_count']" => js_parse,
    /// Set the bond's base date.
    /// @param value - Reference CPI date from the issue terms, which may differ from the issue date.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    base_date as baseDate: "string" => js_date,
    /// Set the bond's base cpi.
    /// @param value - Positive contractual base index level in CPI points.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    base_cpi as baseCpi: "number" => js_f64,
    /// Set the bond's indexation method.
    /// @param value - Indexation convention: tips, canadian, uk, french or japanese.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    indexation_method as indexationMethod: "NonNullable<generated.valuations.InflationLinkedBond['indexation_method']>" => js_wire,
    /// Set the bond's deflation protection.
    /// @param value - Protected payments: none, maturity_only or all_payments.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    deflation_protection as deflationProtection: "NonNullable<generated.valuations.InflationLinkedBond['deflation_protection']>" => js_wire,
    /// Set the bond's floor vol surface id.
    /// @param value - Black strike surface ID for unpublished protected CPI ratios.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    floor_vol_surface_id as floorVolSurfaceId: "string" => id,
    /// Set the bond's business day convention.
    /// @param value - Payment-date adjustment. Omit the setter to use modified_following.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    business_day_convention as businessDayConvention: "NonNullable<generated.valuations.InflationLinkedBond['business_day_convention']>" => js_wire,
    /// Set the bond's stub.
    /// @param value - Coupon stub convention. Omit the setter to use short_front.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    stub as stub: "NonNullable<generated.valuations.InflationLinkedBond['stub']>" => js_wire,
    /// Set the bond's calendar id.
    /// @param value - Holiday calendar driving contractual payment adjustment.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    calendar_id as calendarId: "string" => id,
    /// Set the bond's discount curve id.
    /// @param value - Nominal discount curve ID used for projected nominal cash.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    discount_curve_id as discountCurveId: "string" => id,
    /// Set the bond's inflation index id.
    /// @param value - ID shared by the realized CPI series and projected CPI curve.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    inflation_index_id as inflationIndexId: "string" => id,
    /// Select the contractual CPI publication identity.
    /// @param value - Required series, reference base, seasonal adjustment, currency and release selection.
    /// @returns The active builder.
    /// @throws FinstackError when the identity cannot be converted or the builder has already been consumed.
    inflation_series as inflationSeries: "InflationSeries" => js_wire,
    /// Select the real-yield quoting convention.
    /// @param value - `"street"`, `"tips_auction"`, `"uk_dmo3_month"`, or `"french_cno_annual"`.
    /// @returns The active builder.
    /// @throws FinstackError when the convention cannot be converted or the builder has already been consumed.
    real_yield_convention as realYieldConvention: "RealYieldConvention" => js_wire,
    /// Set optional explicit real-yield solver controls.
    /// @param value - `RealYieldSolverControls` plain object, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    real_yield_solver_controls as realYieldSolverControls: "RealYieldSolverControls | null" => opt_wire via real_yield_solver_controls_opt,
    /// Set the optional index-ratio reference date override.
    /// @param value - ISO-8601 date, or null.
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    index_ratio_reference_date as indexRatioReferenceDate: "string | null" => opt_date via index_ratio_reference_date_opt,
    /// Set the exact annual real coupon.
    /// @param value - Decimal string in rate units. Use "0.025" for 2.5 percent.
    /// @returns The builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid decimal text or a consumed builder.
    real_coupon as realCoupon: "string" => exact_decimal,
    /// Set the contractual reference CPI observation shift.
    /// @param value - Observation lag label, such as "3M", "90D" or "none".
    /// @returns The builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid lag text or a consumed builder.
    lag as lag: "string" => js_parse,
    /// Set the optional comparable nominal benchmark bond for breakeven inflation.
    /// @param value - Serialized `Bond` object, or null to clear.
    /// @returns The same builder for chaining.
    /// @throws TypeError for a mistyped value or FinstackError for invalid input or a consumed builder.
    nominal_benchmark_bond as nominalBenchmarkBond: "generated.valuations.Bond | null" => opt_wire via nominal_benchmark_bond_opt,
});
common_setters!(JsInflationLinkedBondBuilder, "InflationLinkedBondBuilder");
handle_setters!(JsInflationLinkedBondBuilder, "InflationLinkedBondBuilder", {
    /// Set the contractual face amount.
    /// @param value - Positive face amount in real terms, with its nominal payment currency.
    /// @returns The builder for chaining.
    /// @throws FinstackError for a consumed builder.
    notional as notional => JsMoney,
    /// Set the coupon interval.
    /// @param value - Positive tenor, such as six months for semiannual coupon payments.
    /// @returns The builder for chaining.
    /// @throws FinstackError for a consumed builder.
    frequency as frequency => JsTenor,
});

#[wasm_bindgen(js_class = InflationLinkedBond)]
impl JsInflationLinkedBond {
    /// Solve real yield under an explicit market quoting convention and solver controls (mirrors Rust `InflationLinkedBond::real_yield_with_convention`).
    /// @param cleanPrice - Unindexed real clean price as percentage of par (positive, finite).
    /// @param asOf - ISO-8601 settlement date for real accrued interest and yield timing.
    /// @param convention - Elected real-yield formula (`"street"`, `"tips_auction"`, `"uk_dmo3_month"`, or `"french_cno_annual"`).
    /// @param controls - `RealYieldSolverControls` object or JSON (`lower_bound`, `upper_bound`, `yield_tolerance`, `price_residual_tolerance`, `max_iterations`).
    /// @returns Solved annualized real yield as a decimal.
    /// @throws Error - Throws with kind `validation` if inputs or controls are invalid or the convention mismatches the bond's indexation/frequency, and kind `computation` if root finding does not converge.
    #[wasm_bindgen(js_name = realYieldWithConvention)]
    pub fn real_yield_with_convention(
        &self,
        #[wasm_bindgen(js_name = "cleanPrice", unchecked_param_type = "number")]
        clean_price: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "RealYieldConvention")] convention: JsValue,
        #[wasm_bindgen(unchecked_param_type = "RealYieldSolverControls | string")]
        controls: JsValue,
    ) -> Result<f64, JsValue> {
        let clean_price = js_f64(&clean_price, "cleanPrice")?;
        let as_of = js_date(&as_of, "asOf")?;
        let convention: RealYieldConvention = js_wire(&convention, "convention")?;
        let controls: RealYieldSolverControls = from_js_json(&controls, "controls")?;
        self.inner
            .real_yield_with_convention(clean_price, as_of, convention, controls)
            .map_err(to_js_err)
    }

    /// Analytic modified real duration `-P'(y) / P(y)` under an explicit market convention (mirrors Rust `InflationLinkedBond::real_duration_with_convention`).
    /// @param asOf - ISO-8601 settlement date for real yield inversion and duration timing.
    /// @param convention - Elected real-yield formula (`"street"`, `"tips_auction"`, `"uk_dmo3_month"`, or `"french_cno_annual"`).
    /// @param controls - Required explicit `RealYieldSolverControls` for non-Street conventions (or when same-day cash is present); optional for Street.
    /// @returns Modified real duration in years.
    /// @throws Error - Throws with kind `validation` if quoted clean price or required controls are missing or invalid, and kind `computation` if yield inversion fails.
    #[wasm_bindgen(js_name = realDurationWithConvention)]
    pub fn real_duration_with_convention(
        &self,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "RealYieldConvention")] convention: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "RealYieldSolverControls | string | null")]
        controls: Option<JsValue>,
    ) -> Result<f64, JsValue> {
        let as_of = js_date(&as_of, "asOf")?;
        let convention: RealYieldConvention = js_wire(&convention, "convention")?;
        let controls: Option<RealYieldSolverControls> =
            opt_from_js_json(controls.as_ref(), "controls")?;
        self.inner
            .real_duration_with_convention(as_of, convention, controls)
            .map_err(to_js_err)
    }

    /// Calculate breakeven inflation against an explicitly identified comparable nominal coupon bond (mirrors Rust `InflationLinkedBond::breakeven_inflation_vs_bond`).
    /// @param nominalBond - Borrowed comparable nominal `Bond` handle in the same currency.
    /// @param nominalCleanPricePct - Clean quote of the nominal bond (% of par).
    /// @param marketJson - Canonical market-context JSON used to resolve the nominal bond's YTM and UK DMO pre-fixing state.
    /// @param asOf - Common ISO-8601 valuation/quote date.
    /// @returns Effective annual breakeven inflation rate `expm1(g_nominal - g_real)` as a decimal.
    /// @throws Error - Throws with kind `validation` on currency mismatch, non-positive horizon, or missing quotes, and kind `not_found` if required market data is missing.
    #[wasm_bindgen(js_name = breakevenInflationVsBond)]
    pub fn breakeven_inflation_vs_bond(
        &self,
        #[wasm_bindgen(js_name = "nominalBond")] nominal_bond: &JsBond,
        #[wasm_bindgen(js_name = "nominalCleanPricePct", unchecked_param_type = "number")]
        nominal_clean_price_pct: JsValue,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<f64, JsValue> {
        let nominal_clean_price_pct = js_f64(&nominal_clean_price_pct, "nominalCleanPricePct")?;
        let market = load_market(&market_json, "marketJson")?;
        let as_of = js_date(&as_of, "asOf")?;
        self.inner
            .breakeven_inflation_vs_bond(
                &nominal_bond.inner,
                nominal_clean_price_pct,
                &market,
                as_of,
            )
            .map_err(to_js_err)
    }
}

/// Apply issue-specific legal reference-CPI rounding (mirrors Rust `round_reference_for_issue`).
/// @param method - Issue indexation convention (`"tips"`, `"canadian"`, `"uk"`, `"french"`, or `"japanese"`).
/// @param lag - Contractual observation lag string (e.g. `"3M"`, `"8M"`, `"none"`).
/// @param referenceCpi - Unrounded finite positive reference CPI level.
/// @returns Legally rounded reference CPI level.
/// @throws Error - Throws with kind `validation` if `method`, `lag`, or `referenceCpi` is invalid.
#[wasm_bindgen(js_name = roundReferenceForIssue)]
pub fn round_reference_for_issue(
    #[wasm_bindgen(
        unchecked_param_type = "NonNullable<generated.valuations.InflationLinkedBond['indexation_method']>"
    )]
    method: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] lag: JsValue,
    #[wasm_bindgen(js_name = "referenceCpi", unchecked_param_type = "number")]
    reference_cpi: JsValue,
) -> Result<f64, JsValue> {
    let method = js_wire(&method, "method")?;
    let lag = js_parse(&lag, "lag")?;
    let reference_cpi = js_f64(&reference_cpi, "referenceCpi")?;
    ilb::round_reference_for_issue(method, lag, reference_cpi).map_err(to_js_err)
}

/// Apply issue-specific legal index-ratio rounding (mirrors Rust `round_index_ratio_for_issue`).
/// @param method - Issue indexation convention (`"tips"`, `"canadian"`, `"uk"`, `"french"`, or `"japanese"`).
/// @param lag - Contractual observation lag string (e.g. `"3M"`, `"8M"`, `"none"`).
/// @param ratio - Unrounded finite positive dimensionless index ratio.
/// @returns Legally rounded index ratio.
/// @throws Error - Throws with kind `validation` if `method`, `lag`, or `ratio` is invalid.
#[wasm_bindgen(js_name = roundIndexRatioForIssue)]
pub fn round_index_ratio_for_issue(
    #[wasm_bindgen(
        unchecked_param_type = "NonNullable<generated.valuations.InflationLinkedBond['indexation_method']>"
    )]
    method: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] lag: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] ratio: JsValue,
) -> Result<f64, JsValue> {
    let method = js_wire(&method, "method")?;
    let lag = js_parse(&lag, "lag")?;
    let ratio = js_f64(&ratio, "ratio")?;
    ilb::round_index_ratio_for_issue(method, lag, ratio).map_err(to_js_err)
}

/// Apply issue-specific legal index-ratio rounding accounting for issue date (mirrors Rust `round_index_ratio_for_issue_dated`).
/// @param method - Issue indexation convention (`"tips"`, `"canadian"`, `"uk"`, `"french"`, or `"japanese"`).
/// @param lag - Contractual observation lag string (e.g. `"3M"`, `"8M"`, `"none"`).
/// @param issueDate - Original ISO-8601 issue date of the bond (distinguishes pre-April-2016 JGBi 3-dp rounding).
/// @param ratio - Unrounded finite positive dimensionless index ratio.
/// @returns Legally rounded index ratio.
/// @throws Error - Throws with kind `validation` if `method`, `lag`, `issueDate`, or `ratio` is invalid.
#[wasm_bindgen(js_name = roundIndexRatioForIssueDated)]
pub fn round_index_ratio_for_issue_dated(
    #[wasm_bindgen(
        unchecked_param_type = "NonNullable<generated.valuations.InflationLinkedBond['indexation_method']>"
    )]
    method: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] lag: JsValue,
    #[wasm_bindgen(js_name = "issueDate", unchecked_param_type = "string")] issue_date: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] ratio: JsValue,
) -> Result<f64, JsValue> {
    let method = js_wire(&method, "method")?;
    let lag = js_parse(&lag, "lag")?;
    let issue_date = js_date(&issue_date, "issueDate")?;
    let ratio = js_f64(&ratio, "ratio")?;
    ilb::round_index_ratio_for_issue_dated(method, lag, issue_date, ratio).map_err(to_js_err)
}

/// Apply issue-specific per-100 legal cash rounding for known payments (mirrors Rust `round_cash_per_100_for_issue`).
/// @param method - Issue indexation convention (`"tips"`, `"canadian"`, `"uk"`, `"french"`, or `"japanese"`).
/// @param lag - Contractual observation lag string (e.g. `"3M"`, `"8M"`, `"none"`).
/// @param cashPer100 - Unrounded finite non-negative nominal cash per 100 real face.
/// @returns Legally rounded nominal cash per 100 real face.
/// @throws Error - Throws with kind `validation` if `method`, `lag`, or `cashPer100` is invalid.
#[wasm_bindgen(js_name = roundCashPer100ForIssue)]
pub fn round_cash_per_100_for_issue(
    #[wasm_bindgen(
        unchecked_param_type = "NonNullable<generated.valuations.InflationLinkedBond['indexation_method']>"
    )]
    method: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] lag: JsValue,
    #[wasm_bindgen(js_name = "cashPer100", unchecked_param_type = "number")] cash_per_100: JsValue,
) -> Result<f64, JsValue> {
    let method = js_wire(&method, "method")?;
    let lag = js_parse(&lag, "lag")?;
    let cash_per_100 = js_f64(&cash_per_100, "cashPer100")?;
    ilb::round_cash_per_100_for_issue(method, lag, cash_per_100).map_err(to_js_err)
}
