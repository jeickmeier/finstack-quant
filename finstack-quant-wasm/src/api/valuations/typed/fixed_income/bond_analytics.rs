//! Promoted bond analytics WASM entry points mirroring `bond_analytics.rs`.

use super::bond::JsBond;

use crate::api::core::market_context::load_market;
use crate::utils::input::{from_js_json, js_f64, js_string, js_uint};
use crate::utils::wire::{js_date, js_opt_wire, js_wire};
use crate::utils::{date_to_iso, parse_iso_date, to_js_err, to_js_value};
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::bond::{
    self, AswSwapLegSpec, BondYieldRisk, IssuePrice, YieldCompounding,
};
use wasm_bindgen::prelude::*;

/// Plain-object wire representation of `BondYieldRisk`.
#[derive(serde::Serialize)]
struct BondYieldRiskDto {
    yield_rate: f64,
    price: f64,
    duration_mac: f64,
    duration_mod: f64,
    convexity: f64,
    yield_dv01: f64,
}

impl From<BondYieldRisk> for BondYieldRiskDto {
    fn from(v: BondYieldRisk) -> Self {
        Self {
            yield_rate: v.yield_rate,
            price: v.price,
            duration_mac: v.duration_mac,
            duration_mod: v.duration_mod,
            convexity: v.convexity,
            yield_dv01: v.yield_dv01,
        }
    }
}

fn js_dated_money_flows(value: &JsValue, label: &str) -> Result<Vec<(Date, Money)>, JsValue> {
    from_js_json::<Vec<(String, Money)>>(value, label)?
        .into_iter()
        .map(|(date, amount)| Ok((parse_iso_date(&date)?, amount)))
        .collect()
}

fn js_opt_dated_money_flows(
    value: Option<&JsValue>,
    label: &str,
) -> Result<Option<Vec<(Date, Money)>>, JsValue> {
    match value {
        Some(v) if !(v.is_null() || v.is_undefined()) => js_dated_money_flows(v, label).map(Some),
        _ => Ok(None),
    }
}

/// Compute buyer-side Par ASW using an explicit multi-curve `AswSwapLegSpec` at `dirtyPriceCurrency` (mirrors Rust `asw_par_with_spec`).
/// @param bond - Borrowed `Bond` handle whose entitled fixed coupons and principal repayments define the asset swap.
/// @param marketJson - Canonical market-context JSON containing the swap discount curve and any configured forward projection curve or historical fixings.
/// @param asOf - ISO-8601 valuation date used to derive settlement and select entitled cashflows.
/// @param dirtyPriceCurrency - Whole-position dirty settlement price in bond currency; must be finite and strictly positive.
/// @param spec - Explicit `AswSwapLegSpec` swap discount curve and floating-leg schedule terms, as a plain object or JSON string.
/// @returns Buyer-side Par ASW spread as a decimal (`0.01` = 100 bp).
/// @throws Error - Throws with kind `validation` for PIK bonds, non-positive prices or face, or invalid floating schedules, kind `not_found` for missing market curves, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = aswParWithSpec)]
pub fn asw_par_with_spec(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "dirtyPriceCurrency", unchecked_param_type = "number")]
    dirty_price_currency: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AswSwapLegSpec | string")] spec: JsValue,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let dirty_price_currency = js_f64(&dirty_price_currency, "dirtyPriceCurrency")?;
    let spec: AswSwapLegSpec = from_js_json(&spec, "spec")?;
    bond::asw_par_with_spec(&bond.inner, &market, as_of, dirty_price_currency, &spec)
        .map_err(to_js_err)
}

/// Compute buyer-side Market (Proceeds) ASW using an explicit multi-curve `AswSwapLegSpec` at `dirtyPriceCurrency` (mirrors Rust `asw_market_with_spec`).
/// @param bond - Borrowed `Bond` handle whose entitled fixed coupons and principal repayments define the asset swap.
/// @param marketJson - Canonical market-context JSON containing the swap discount curve and any configured forward projection curve or historical fixings.
/// @param asOf - ISO-8601 valuation date used to derive settlement and select entitled cashflows.
/// @param dirtyPriceCurrency - Whole-position dirty settlement price in bond currency; must be finite and strictly positive.
/// @param spec - Explicit `AswSwapLegSpec` swap discount curve and floating-leg schedule terms, as a plain object or JSON string.
/// @returns Buyer-side Market (Proceeds) ASW spread as a decimal (`0.01` = 100 bp).
/// @throws Error - Throws with kind `validation` for PIK bonds, non-positive prices or face, or invalid floating schedules, kind `not_found` for missing market curves, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = aswMarketWithSpec)]
pub fn asw_market_with_spec(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "dirtyPriceCurrency", unchecked_param_type = "number")]
    dirty_price_currency: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AswSwapLegSpec | string")] spec: JsValue,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let dirty_price_currency = js_f64(&dirty_price_currency, "dirtyPriceCurrency")?;
    let spec: AswSwapLegSpec = from_js_json(&spec, "spec")?;
    bond::asw_market_with_spec(&bond.inner, &market, as_of, dirty_price_currency, &spec)
        .map_err(to_js_err)
}

/// Compute buyer-side Par ASW at an explicit whole-position dirty settlement price using an explicit forward curve (mirrors Rust `asw_par_at_price_with_forward`).
/// @param bond - Borrowed `Bond` handle whose entitled fixed coupons and principal repayments define the asset swap.
/// @param marketJson - Canonical market-context JSON providing the bond's discount curve and the named forward curve.
/// @param asOf - ISO-8601 valuation date used to derive settlement and select entitled cashflows.
/// @param forwardCurveId - Market-context identifier of the floating-leg forward curve.
/// @param floatSpreadBp - Floating-leg contractual spread in basis points added to projected forward coupons.
/// @param dirtyPriceCurrency - Whole-position dirty settlement price in bond currency; must be finite and strictly positive.
/// @returns Buyer-side Par ASW spread as a decimal (`0.01` = 100 bp).
/// @throws Error - Throws with kind `validation` for PIK bonds, non-positive dirty price, or schedule checks, kind `not_found` for missing curves, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = aswParAtPriceWithForward)]
pub fn asw_par_at_price_with_forward(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "forwardCurveId", unchecked_param_type = "string")]
    forward_curve_id: JsValue,
    #[wasm_bindgen(js_name = "floatSpreadBp", unchecked_param_type = "number")]
    float_spread_bp: JsValue,
    #[wasm_bindgen(js_name = "dirtyPriceCurrency", unchecked_param_type = "number")]
    dirty_price_currency: JsValue,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let forward_curve_id = js_string(&forward_curve_id, "forwardCurveId")?;
    let float_spread_bp = js_f64(&float_spread_bp, "floatSpreadBp")?;
    let dirty_price_currency = js_f64(&dirty_price_currency, "dirtyPriceCurrency")?;
    bond::asw_par_at_price_with_forward(
        &bond.inner,
        &market,
        as_of,
        &forward_curve_id,
        float_spread_bp,
        dirty_price_currency,
    )
    .map_err(to_js_err)
}

/// Compute buyer-side Par ASW using an explicit forward curve and whole-position dirty settlement price (mirrors Rust `asw_par_with_forward`).
/// @param bond - Borrowed `Bond` handle whose entitled fixed coupons and principal repayments define the asset swap.
/// @param marketJson - Canonical market-context JSON providing the bond's discount curve and the named forward curve.
/// @param asOf - ISO-8601 valuation date used to derive settlement and select entitled cashflows.
/// @param forwardCurveId - Market-context identifier of the floating-leg forward curve.
/// @param floatSpreadBp - Floating-leg contractual spread in basis points added to projected forward coupons.
/// @param dirtyPriceCurrency - Whole-position dirty settlement price in bond currency; must be finite and strictly positive.
/// @param fixedLegDayCount - Optional fixed-leg day-count label retained for signature compatibility.
/// @returns Buyer-side Par ASW spread as a decimal (`0.01` = 100 bp).
/// @throws Error - Throws with kind `validation` for PIK bonds, non-positive dirty price, or invalid inputs, kind `not_found` for missing curves, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = aswParWithForward)]
pub fn asw_par_with_forward(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "forwardCurveId", unchecked_param_type = "string")]
    forward_curve_id: JsValue,
    #[wasm_bindgen(js_name = "floatSpreadBp", unchecked_param_type = "number")]
    float_spread_bp: JsValue,
    #[wasm_bindgen(js_name = "dirtyPriceCurrency", unchecked_param_type = "number")]
    dirty_price_currency: JsValue,
    #[wasm_bindgen(
        js_name = "fixedLegDayCount",
        unchecked_optional_param_type = "generated.core.DayCount | null"
    )]
    fixed_leg_day_count: Option<JsValue>,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let forward_curve_id = js_string(&forward_curve_id, "forwardCurveId")?;
    let float_spread_bp = js_f64(&float_spread_bp, "floatSpreadBp")?;
    let dirty_price_currency = js_f64(&dirty_price_currency, "dirtyPriceCurrency")?;
    let fixed_leg_day_count: Option<DayCount> =
        js_opt_wire(fixed_leg_day_count.as_ref(), "fixedLegDayCount")?;
    bond::asw_par_with_forward(
        &bond.inner,
        &market,
        as_of,
        &forward_curve_id,
        float_spread_bp,
        dirty_price_currency,
        fixed_leg_day_count,
    )
    .map_err(to_js_err)
}

/// Compute quoted-yield duration, convexity, and yield DV01 under an explicitly elected `YieldCompounding` law (mirrors Rust `bond_yield_risk`).
/// @param bond - Borrowed `Bond` handle (with optional market quotes for target dirty price).
/// @param marketJson - Canonical market-context JSON used to project cashflows and derive settlement dirty price.
/// @param asOf - ISO-8601 trade/valuation date from which settlement is resolved.
/// @param compounding - Elected `YieldCompounding` law (`"street"`, `"moosmuller"`, or `{"rate": ...}`).
/// @returns `BondYieldRisk` plain object with `yield_rate`, `price`, `duration_mac`, `duration_mod`, `convexity`, and `yield_dv01`.
/// @throws Error - Throws with kind `validation` when Moosmüller is requested on an ineligible schedule or option-bearing bond, or yield solving fails, kind `not_found` for missing market curves, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = bondYieldRisk, unchecked_return_type = "BondYieldRisk")]
pub fn bond_yield_risk(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.YieldCompounding | string")]
    compounding: JsValue,
) -> Result<JsValue, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let compounding: YieldCompounding = js_wire(&compounding, "compounding")?;
    let risk =
        bond::bond_yield_risk(&bond.inner, &market, as_of, compounding).map_err(to_js_err)?;
    to_js_value(&BondYieldRiskDto::from(risk))
}

/// Reprice a bond at a future horizon date holding the opening yield constant under the elected `YieldCompounding` law (mirrors Rust `horizon_constant_yield_value`).
/// @param bond - Borrowed `Bond` handle whose contractual schedule and settlement conventions govern horizon repricing.
/// @param marketJson - Canonical market-context JSON supplying curves and any required fixings.
/// @param rolledDate - Closing horizon ISO-8601 valuation date.
/// @param ytm - Held annual opening yield as a decimal rate (`0.05` = 5%).
/// @param compounding - Elected `YieldCompounding` convention (`"street"`, `"moosmuller"`, or `{"rate": ...}`).
/// @returns Horizon dirty value at `rolledDate` in native bond currency (`0.0` at a proved extinguished terminal cut).
/// @throws Error - Throws with kind `validation` when schedule generation, settlement carry, or yield discounting fails, kind `not_found` for missing curves, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = horizonConstantYieldValue)]
pub fn horizon_constant_yield_value(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "rolledDate", unchecked_param_type = "string")] rolled_date: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] ytm: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.YieldCompounding | string")]
    compounding: JsValue,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let rolled_date = js_date(&rolled_date, "rolledDate")?;
    let ytm = js_f64(&ytm, "ytm")?;
    let compounding: YieldCompounding = js_wire(&compounding, "compounding")?;
    bond::horizon_constant_yield_value(&bond.inner, &market, rolled_date, ytm, compounding)
        .map_err(to_js_err)
}

/// Compute held-to-maturity MOIC with an explicit issue investment binding and optional frozen settled receipt ledger (mirrors Rust `moic_with_issue_basis`).
/// @param bond - Borrowed `Bond` handle whose contractual schedule supplies future holder flows.
/// @param marketJson - Canonical market-context JSON for future floating projections.
/// @param asOf - ISO-8601 valuation date separating frozen settled history (`<= asOf`) from projected future cashflows (`> asOf`).
/// @param issuePrice - Explicit original issue investment binding (`"par"`, `{"pct_of_par": ...}`, or `{"amount": ...}`).
/// @param settledHistory - Optional authoritative `[isoDate, Money]` settled receipts on or before `asOf`, or `null`.
/// @returns Held-to-maturity money multiple (dimensionless ratio).
/// @throws Error - Throws with kind `validation` on invalid or conflicting issue price, currency mismatch, or schedule failure, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = moicWithIssueBasis)]
pub fn moic_with_issue_basis(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(
        js_name = "issuePrice",
        unchecked_param_type = "generated.valuations.IssuePrice | string"
    )]
    issue_price: JsValue,
    #[wasm_bindgen(
        js_name = "settledHistory",
        unchecked_optional_param_type = "readonly [string, generated.core.Money][] | string | null"
    )]
    settled_history: Option<JsValue>,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let issue_price: IssuePrice = js_wire(&issue_price, "issuePrice")?;
    let settled = js_opt_dated_money_flows(settled_history.as_ref(), "settledHistory")?;
    bond::moic_with_issue_basis(&bond.inner, &market, as_of, issue_price, settled.as_deref())
        .map_err(to_js_err)
}

/// Compute issuer-controlled worst-exit MOIC with an explicit issue investment binding and optional frozen settled receipt ledger (mirrors Rust `moic_to_worst_with_issue_basis`).
/// @param bond - Borrowed `Bond` handle whose contractual schedule and issuer calls define exits.
/// @param marketJson - Canonical market-context JSON for projections and make-whole references.
/// @param asOf - ISO-8601 valuation date separating frozen settled history (`<= asOf`) from future cashflows (`> asOf`).
/// @param issuePrice - Explicit original issue investment binding (`"par"`, `{"pct_of_par": ...}`, or `{"amount": ...}`).
/// @param settledHistory - Optional authoritative `[isoDate, Money]` settled receipts on or before `asOf`, or `null`.
/// @returns Worst-exit money multiple across issuer calls and maturity (dimensionless ratio).
/// @throws Error - Throws with kind `validation` on invalid or conflicting issue price, currency mismatch, or schedule/exit failure, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = moicToWorstWithIssueBasis)]
pub fn moic_to_worst_with_issue_basis(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(
        js_name = "issuePrice",
        unchecked_param_type = "generated.valuations.IssuePrice | string"
    )]
    issue_price: JsValue,
    #[wasm_bindgen(
        js_name = "settledHistory",
        unchecked_optional_param_type = "readonly [string, generated.core.Money][] | string | null"
    )]
    settled_history: Option<JsValue>,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let as_of = js_date(&as_of, "asOf")?;
    let issue_price: IssuePrice = js_wire(&issue_price, "issuePrice")?;
    let settled = js_opt_dated_money_flows(settled_history.as_ref(), "settledHistory")?;
    bond::moic_to_worst_with_issue_basis(
        &bond.inner,
        &market,
        as_of,
        issue_price,
        settled.as_deref(),
    )
    .map_err(to_js_err)
}

/// Price a bond from a Moosmüller yield anchored to the bond's contractual next-coupon slot (mirrors Rust `price_from_moosmuller_ytm`).
/// @param bond - Borrowed `Bond` handle supplying the regular contractual coupon grid and day count.
/// @param flows - Dated signed `[isoDate, Money]` bond cashflows to discount; flows on or before `asOf` are excluded.
/// @param asOf - ISO-8601 yield settlement date from which cashflows discount.
/// @param ytm - Annual Moosmüller yield as a decimal (`0.05` = 5%).
/// @returns Whole-position dirty settlement price in native bond currency.
/// @throws Error - Throws with kind `validation` if the schedule is ineligible for Moosmüller discounting or discounting fails, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = priceFromMoosmullerYtm)]
pub fn price_from_moosmuller_ytm(
    bond: &JsBond,
    #[wasm_bindgen(unchecked_param_type = "readonly [string, generated.core.Money][] | string")]
    flows: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] ytm: JsValue,
) -> Result<f64, JsValue> {
    let flows = js_dated_money_flows(&flows, "flows")?;
    let as_of = js_date(&as_of, "asOf")?;
    let ytm = js_f64(&ytm, "ytm")?;
    bond::price_from_moosmuller_ytm(&bond.inner, &flows, as_of, ytm).map_err(to_js_err)
}

/// Convert an I-spread quote on an explicitly identified fixed workout path into settlement dirty price with forward reproduction check (mirrors Rust `price_from_i_spread_on_path`).
/// @param bond - Borrowed `Bond` handle supplying schedule conventions, day count, and discount curve id.
/// @param marketJson - Canonical market-context JSON supplying the discount curve and any forward curve.
/// @param quoteDate - ISO-8601 settlement date where the quote and swap benchmark begin.
/// @param pathFlows - Entitled dated `[isoDate, Money]` cashflows of the explicitly selected fixed exit path.
/// @param horizon - ISO-8601 terminal redemption date of the selected path.
/// @param iSpread - I-spread as a decimal (`0.015` = 150 bp).
/// @returns Whole-position dirty settlement price in native bond currency.
/// @throws Error - Throws with kind `validation` when `iSpread` is non-finite, the swap benchmark is unavailable, the resulting dirty price is non-positive, or forward reproduction fails, kind `not_found` for missing curves, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = priceFromISpreadOnPath)]
pub fn price_from_i_spread_on_path(
    bond: &JsBond,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "quoteDate", unchecked_param_type = "string")] quote_date: JsValue,
    #[wasm_bindgen(
        js_name = "pathFlows",
        unchecked_param_type = "readonly [string, generated.core.Money][] | string"
    )]
    path_flows: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] horizon: JsValue,
    #[wasm_bindgen(js_name = "iSpread", unchecked_param_type = "number")] i_spread: JsValue,
) -> Result<f64, JsValue> {
    let market = load_market(&market_json, "marketJson")?;
    let quote_date = js_date(&quote_date, "quoteDate")?;
    let path_flows = js_dated_money_flows(&path_flows, "pathFlows")?;
    let horizon = js_date(&horizon, "horizon")?;
    let i_spread = js_f64(&i_spread, "iSpread")?;
    bond::price_from_i_spread_on_path(
        &bond.inner,
        &market,
        quote_date,
        &path_flows,
        horizon,
        i_spread,
    )
    .map_err(to_js_err)
}

/// Resolve a bond settlement date strictly without silent payment-calendar substitution or silent clamping to `issueDate` (mirrors Rust `resolve_settlement_date_strict`).
/// @param settlementDays - Non-negative settlement lag in business days (`0` applies business-day adjustment directly).
/// @param calendarId - Registered settlement holiday calendar identifier (unknown calendars throw).
/// @param businessDayConvention - Business-day adjustment convention (`"following"`, `"modified_following"`, etc.) applied after advancing.
/// @param issueDate - ISO-8601 bond issue date; resolved settlements strictly earlier than `issueDate` throw.
/// @param asOf - ISO-8601 trade/valuation date from which settlement is advanced.
/// @returns Resolved ISO-8601 settlement date.
/// @throws Error - Throws with kind `not_found` when `calendarId` is unknown, kind `validation` when `settlementDays` overflows or the adjusted settlement precedes `issueDate`, and kind `invalid_type` for wrong argument types.
#[wasm_bindgen(js_name = resolveSettlementDateStrict)]
pub fn resolve_settlement_date_strict(
    #[wasm_bindgen(js_name = "settlementDays", unchecked_param_type = "number")]
    settlement_days: JsValue,
    #[wasm_bindgen(js_name = "calendarId", unchecked_param_type = "string")] calendar_id: JsValue,
    #[wasm_bindgen(
        js_name = "businessDayConvention",
        unchecked_param_type = "generated.core.BusinessDayConvention"
    )]
    business_day_convention: JsValue,
    #[wasm_bindgen(js_name = "issueDate", unchecked_param_type = "string")] issue_date: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<String, JsValue> {
    let settlement_days: u32 = js_uint(&settlement_days, "settlementDays")?;
    let calendar_id = js_string(&calendar_id, "calendarId")?;
    let business_day_convention: BusinessDayConvention =
        js_wire(&business_day_convention, "businessDayConvention")?;
    let issue_date = js_date(&issue_date, "issueDate")?;
    let as_of = js_date(&as_of, "asOf")?;
    let settled = bond::resolve_settlement_date_strict(
        settlement_days,
        &calendar_id,
        business_day_convention,
        issue_date,
        as_of,
    )
    .map_err(to_js_err)?;
    Ok(date_to_iso(settled))
}
