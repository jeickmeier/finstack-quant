//! XVA inputs and margin valuation adjustment: funding configuration,
//! exposure and initial-margin profiles, decay profiles and MVA.
//!
//! `FundingConfig`, `ExposureProfile`, `ImProfile`, `ImDecayProfile` and
//! `MvaResult` cross the boundary as plain JSON values (the generated
//! TypeScript types of the same names). The functions named after a type are
//! the twins of that Python class's factories and methods.

use super::im::{JsSimmCalculator, JsSimmSensitivities};
use crate::api::core::market_discount::JsDiscountCurve;
use crate::api::core::market_hazard::JsHazardCurve;
use crate::utils::input::{from_js_json, js_f64, js_opt_uint};
use crate::utils::wire::{js_dated_values, js_opt_wire, js_wire};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_margin::xva::{mva, types as xva};
use wasm_bindgen::prelude::*;

fn parse_funding(funding: &JsValue, label: &str) -> Result<xva::FundingConfig, JsValue> {
    let funding: xva::FundingConfig = from_js_json(funding, label)?;
    funding.validate().map_err(to_js_err)?;
    Ok(funding)
}

fn parse_exposure_profile(profile: &JsValue, label: &str) -> Result<xva::ExposureProfile, JsValue> {
    let profile: xva::ExposureProfile = from_js_json(profile, label)?;
    profile.validate().map_err(to_js_err)?;
    Ok(profile)
}

fn parse_im_profile(profile: &JsValue, label: &str) -> Result<mva::ImProfile, JsValue> {
    let profile: mva::ImProfile = from_js_json(profile, label)?;
    profile.validate().map_err(to_js_err)?;
    Ok(profile)
}

fn parse_im_projection_spec(spec: &JsValue, label: &str) -> Result<mva::ImProjectionSpec, JsValue> {
    let spec: mva::ImProjectionSpec = from_js_json(spec, label)?;
    spec.validate().map_err(to_js_err)?;
    Ok(spec)
}

fn parse_margin_funding_spread(
    spread: &JsValue,
    label: &str,
) -> Result<mva::MarginFundingSpread, JsValue> {
    let spread: mva::MarginFundingSpread = from_js_json(spread, label)?;
    spread.validate().map_err(to_js_err)?;
    Ok(spread)
}

// ---------------------------------------------------------------------------
// FundingConfig / ExposureDiagnostics
// ---------------------------------------------------------------------------

/// Validate a funding configuration for FVA and optional MVA calculation.
/// @param funding - `FundingConfig` (object or JSON) with `funding_spread_bp`, optional `funding_benefit_bp`, and optional paired `im_profile` and `margin_funding_spread`.
/// @returns The validated `FundingConfig` as a plain object.
/// @throws Error if `funding` is malformed, has unknown fields, negative/non-finite spreads, `funding_benefit_bp > funding_spread_bp`, or an unpaired or invalid IM profile/spread.
#[wasm_bindgen(js_name = fundingConfig, unchecked_return_type = "FundingConfig")]
pub fn funding_config(
    #[wasm_bindgen(unchecked_param_type = "FundingConfig | string")] funding: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&parse_funding(&funding, "funding")?)
}

/// Construct exposure-simulation completeness diagnostics with zero defaults for omitted counts.
/// @param marketRollFailures - Optional count of market-roll failures (non-negative whole number; defaults to `0`).
/// @param valuationFailures - Optional count of valuation failures (non-negative whole number; defaults to `0`).
/// @param totalTimePoints - Optional total number of evaluated time points (non-negative whole number; defaults to `0`).
/// @returns The `ExposureDiagnostics` plain object.
/// @throws TypeError if a supplied count is not a non-negative whole number.
#[wasm_bindgen(js_name = exposureDiagnostics, unchecked_return_type = "ExposureDiagnostics")]
pub fn exposure_diagnostics(
    #[wasm_bindgen(
        js_name = "marketRollFailures",
        unchecked_optional_param_type = "number | null"
    )]
    market_roll_failures: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "valuationFailures",
        unchecked_optional_param_type = "number | null"
    )]
    valuation_failures: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "totalTimePoints",
        unchecked_optional_param_type = "number | null"
    )]
    total_time_points: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let diagnostics = xva::ExposureDiagnostics {
        market_roll_failures: js_opt_uint::<usize>(
            market_roll_failures.as_ref(),
            "marketRollFailures",
        )?
        .unwrap_or(0),
        valuation_failures: js_opt_uint::<usize>(valuation_failures.as_ref(), "valuationFailures")?
            .unwrap_or(0),
        total_time_points: js_opt_uint::<usize>(total_time_points.as_ref(), "totalTimePoints")?
            .unwrap_or(0),
    };
    to_js_value(&diagnostics)
}

/// Funding benefit spread applied to negative exposure.
///
/// The configured `funding_benefit_bp`, or the funding spread when no
/// separate benefit spread is set (symmetric funding).
/// @param funding - `FundingConfig` (object or JSON).
/// @returns The benefit spread in basis points.
/// @throws FinstackError if `funding` is malformed, has unknown fields, or fails validation.
#[wasm_bindgen(js_name = fundingConfigEffectiveBenefitBp)]
pub fn funding_config_effective_benefit_bp(
    #[wasm_bindgen(unchecked_param_type = "FundingConfig | string")] funding: JsValue,
) -> Result<f64, JsValue> {
    Ok(parse_funding(&funding, "funding")?.effective_benefit_bp())
}

// ---------------------------------------------------------------------------
// ExposureProfile / ImProfile / ImProjectionSpec / MarginFundingSpread
// ---------------------------------------------------------------------------

/// Validate and return an exposure profile on a strictly increasing dated time grid.
/// @param exposureProfile - `ExposureProfile` (object or JSON) with valuation cut, reporting currency, dated grid, signed marks, EPE and ENE, and completeness diagnostics.
/// @returns The validated `ExposureProfile` as a plain object.
/// @throws FinstackError if the profile is malformed, has unknown fields, mismatched array lengths, a non-increasing or non-finite time grid, `times` inconsistent with `dates`, or invalid exposures.
#[wasm_bindgen(js_name = exposureProfile, unchecked_return_type = "ExposureProfile")]
pub fn exposure_profile(
    #[wasm_bindgen(
        js_name = "exposureProfile",
        unchecked_param_type = "ExposureProfile | string"
    )]
    exposure_profile: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&parse_exposure_profile(
        &exposure_profile,
        "exposureProfile",
    )?)
}

/// Validate an exposure profile: equal-length arrays on a strictly increasing time grid reconciled with dates.
/// @param exposureProfile - `ExposureProfile` (object or JSON) with valuation cut, reporting currency, dated grid, signed marks, EPE and ENE, and completeness diagnostics.
/// @throws FinstackError if the profile is malformed, has unknown fields, mismatched array lengths, a non-increasing or non-finite time grid, `times` inconsistent with `dates` from `as_of` on ACT/365F or ACT/360, or invalid exposures.
#[wasm_bindgen(js_name = exposureProfileValidate)]
pub fn exposure_profile_validate(
    #[wasm_bindgen(
        js_name = "exposureProfile",
        unchecked_param_type = "ExposureProfile | string"
    )]
    exposure_profile: JsValue,
) -> Result<(), JsValue> {
    parse_exposure_profile(&exposure_profile, "exposureProfile").map(|_| ())
}

/// Validate and return an expected initial-margin profile.
/// @param imProfile - `ImProfile` (object or JSON) with currency, bilateral or cleared scope, valuation date, calendar observations and expected IM.
/// @returns The validated `ImProfile` as a plain object.
/// @throws FinstackError for incomplete scope, invalid `SimmDecay` parameters, unanchored or unordered dates, or non-finite or negative amounts.
#[wasm_bindgen(js_name = imProfile, unchecked_return_type = "ImProfile")]
pub fn im_profile(
    #[wasm_bindgen(js_name = "imProfile", unchecked_param_type = "ImProfile | string")]
    im_profile: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&parse_im_profile(&im_profile, "imProfile")?)
}

/// Validate an expected initial-margin profile.
/// @param imProfile - `ImProfile` (object or JSON) with currency, bilateral or cleared scope, valuation date, calendar observations and expected IM.
/// @throws FinstackError for incomplete scope, invalid `SimmDecay` parameters, unanchored or unordered dates, or non-finite or negative amounts.
#[wasm_bindgen(js_name = imProfileValidate)]
pub fn im_profile_validate(
    #[wasm_bindgen(js_name = "imProfile", unchecked_param_type = "ImProfile | string")] im_profile: JsValue,
) -> Result<(), JsValue> {
    parse_im_profile(&im_profile, "imProfile").map(|_| ())
}

/// Derive observation times for expected initial margin.
/// @param imProfile - Canonical `ImProfile` object or JSON with its valuation date and ordered observation dates.
/// @returns Elapsed ACT/365 Fixed years from the valuation date for each observation in profile order as a `Float64Array`.
/// @throws FinstackError for malformed or invalid profile records, or TypeError for a non-JSON argument.
#[wasm_bindgen(js_name = imProfileTimes)]
pub fn im_profile_times(
    #[wasm_bindgen(js_name = "imProfile", unchecked_param_type = "ImProfile | string")] im_profile: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    Ok(parse_im_profile(&im_profile, "imProfile")?
        .times()
        .into_boxed_slice())
}

/// Validate and return a dated SIMM initial-margin projection specification.
/// @param spec - `ImProjectionSpec` (object or JSON) with valuation date, currency, netting scope, source identifier, strictly increasing dates, and decay profile.
/// @returns The validated `ImProjectionSpec` as a plain object.
/// @throws Error if `spec` is malformed, has unknown fields, blank scope or source identifiers, invalid decay parameters, or an unanchored or non-strictly-increasing date grid.
#[wasm_bindgen(js_name = imProjectionSpec, unchecked_return_type = "ImProjectionSpec")]
pub fn im_projection_spec(
    #[wasm_bindgen(unchecked_param_type = "ImProjectionSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&parse_im_projection_spec(&spec, "spec")?)
}

/// Validate a dated SIMM initial-margin projection specification.
/// @param spec - `ImProjectionSpec` (object or JSON) with valuation date, currency, netting scope, source identifier, strictly increasing dates, and decay profile.
/// @throws Error if `spec` is malformed, has unknown fields, blank scope or source identifiers, invalid decay parameters, or an unanchored or non-strictly-increasing date grid.
#[wasm_bindgen(js_name = imProjectionSpecValidate)]
pub fn im_projection_spec_validate(
    #[wasm_bindgen(unchecked_param_type = "ImProjectionSpec | string")] spec: JsValue,
) -> Result<(), JsValue> {
    parse_im_projection_spec(&spec, "spec").map(|_| ())
}

/// Construct a validated flat initial-margin funding spread in basis points.
/// @param spreadBp - Finite non-negative funding spread in basis points (for example `50` for 0.50%).
/// @returns The validated flat `MarginFundingSpread` as a plain object.
/// @throws Error if `spreadBp` is negative or non-finite, or `TypeError` if `spreadBp` is not a number.
#[wasm_bindgen(js_name = marginFundingSpreadFlat, unchecked_return_type = "MarginFundingSpread")]
pub fn margin_funding_spread_flat(
    #[wasm_bindgen(js_name = "spreadBp", unchecked_param_type = "number")] spread_bp: JsValue,
) -> Result<JsValue, JsValue> {
    let spread =
        mva::MarginFundingSpread::flat(js_f64(&spread_bp, "spreadBp")?).map_err(to_js_err)?;
    to_js_value(&spread)
}

/// Construct a validated dated initial-margin funding spread schedule in basis points.
/// @param knots - Array (or JSON) of at least two `[isoDate, spreadBp]` pairs with strictly increasing dates and finite non-negative basis-point spreads.
/// @returns The validated dated `MarginFundingSpread` as a plain object.
/// @throws Error if fewer than two knots are supplied, a date is malformed or non-increasing, or any spread is negative or non-finite.
#[wasm_bindgen(js_name = marginFundingSpreadDated, unchecked_return_type = "MarginFundingSpread")]
pub fn margin_funding_spread_dated(
    #[wasm_bindgen(unchecked_param_type = "readonly (readonly [string, number])[] | string")]
    knots: JsValue,
) -> Result<JsValue, JsValue> {
    let knots = js_dated_values(&knots, "knots")?;
    let spread = mva::MarginFundingSpread::dated(knots).map_err(to_js_err)?;
    to_js_value(&spread)
}

/// Validate intrinsic invariants of an initial-margin funding spread schedule.
/// @param fundingSpread - `MarginFundingSpread` (object or JSON), flat or dated.
/// @throws Error if `fundingSpread` is malformed, has unknown fields, negative or non-finite spreads, or fewer than two strictly increasing dated knots.
#[wasm_bindgen(js_name = marginFundingSpreadValidate)]
pub fn margin_funding_spread_validate(
    #[wasm_bindgen(
        js_name = "fundingSpread",
        unchecked_param_type = "MarginFundingSpread | string"
    )]
    funding_spread: JsValue,
) -> Result<(), JsValue> {
    parse_margin_funding_spread(&funding_spread, "fundingSpread").map(|_| ())
}

// ---------------------------------------------------------------------------
// ImDecayProfile
// ---------------------------------------------------------------------------

/// Linear IM decay profile: `factor(t) = max(1 - t/T, 0)`.
/// @param maturityYears - Portfolio maturity `T` in years; positive and finite.
/// @returns The `ImDecayProfile` value `{ linear_to_maturity: { maturity_years } }`.
/// @throws FinstackError if `maturityYears` is non-positive or non-finite.
#[wasm_bindgen(js_name = imDecayProfileLinearToMaturity, unchecked_return_type = "ImDecayProfile")]
pub fn im_decay_profile_linear_to_maturity(
    #[wasm_bindgen(js_name = "maturityYears", unchecked_param_type = "number")]
    maturity_years: JsValue,
) -> Result<JsValue, JsValue> {
    let maturity_years = js_f64(&maturity_years, "maturityYears")?;
    to_js_value(&mva::ImDecayProfile::linear_to_maturity(maturity_years).map_err(to_js_err)?)
}

/// Square-root IM decay profile: `factor(t) = sqrt(max(1 - t/T, 0))`.
/// @param maturityYears - Portfolio maturity `T` in years; positive and finite.
/// @returns The `ImDecayProfile` value `{ sqrt_time: { maturity_years } }`.
/// @throws FinstackError if `maturityYears` is non-positive or non-finite.
#[wasm_bindgen(js_name = imDecayProfileSqrtTime, unchecked_return_type = "ImDecayProfile")]
pub fn im_decay_profile_sqrt_time(
    #[wasm_bindgen(js_name = "maturityYears", unchecked_param_type = "number")]
    maturity_years: JsValue,
) -> Result<JsValue, JsValue> {
    let maturity_years = js_f64(&maturity_years, "maturityYears")?;
    to_js_value(&mva::ImDecayProfile::sqrt_time(maturity_years).map_err(to_js_err)?)
}

/// Decay factor of an IM decay profile at time `t`.
/// @param decay - `ImDecayProfile` (object or JSON), for example `"constant"` or `{ linear_to_maturity: { maturity_years: 5 } }`.
/// @param t - Elapsed time from valuation in years; must be finite and non-negative.
/// @returns The factor multiplying today's IM, in `[0, 1]`.
/// @throws FinstackError if `decay` is malformed or has a non-positive/non-finite maturity, or if `t` is negative or non-finite.
#[wasm_bindgen(js_name = imDecayProfileFactor)]
pub fn im_decay_profile_factor(
    #[wasm_bindgen(unchecked_param_type = "ImDecayProfile | string")] decay: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
) -> Result<f64, JsValue> {
    let decay = parse_decay(&decay, "decay")?;
    decay.factor(js_f64(&t, "t")?).map_err(to_js_err)
}

/// A decay profile argument: the plain serde value, bare label `"constant"`, or JSON text.
fn parse_decay(decay: &JsValue, label: &str) -> Result<mva::ImDecayProfile, JsValue> {
    let decay: mva::ImDecayProfile = js_wire(decay, label)?;
    decay.validate().map_err(to_js_err)?;
    Ok(decay)
}

// ---------------------------------------------------------------------------
// IM profile and MVA
// ---------------------------------------------------------------------------

/// Project the opening historical SIMM value over a dated runoff schedule.
/// @param calculator - Elected SIMM parameter version and MPOR.
/// @param sensitivities - Signed risk of the admitted netting set.
/// @param spec - Dated legal scope, risk snapshot, currency and elected runoff; any within-horizon ACT/365F runoff date is inserted automatically if absent.
/// @returns Complete expected IM at each date, including the opening SIMM.
/// @throws Error if the scope, date grid, decay or sensitivities fail validation.
#[wasm_bindgen(js_name = imProfileFromSimm, unchecked_return_type = "ImProfile")]
pub fn im_profile_from_simm(
    calculator: &JsSimmCalculator,
    sensitivities: &JsSimmSensitivities,
    #[wasm_bindgen(unchecked_param_type = "ImProjectionSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec = from_js_json(&spec, "spec")?;
    let profile = mva::im_profile_from_simm(&calculator.inner, &sensitivities.inner, &spec)
        .map_err(to_js_err)?;
    to_js_value(&profile)
}

fn compute_mva_inner(
    im_profile: &JsValue,
    funding_spread: &JsValue,
    discount_curve: &JsDiscountCurve,
    survival_curve: Option<&JsHazardCurve>,
) -> Result<JsValue, JsValue> {
    let im_profile: mva::ImProfile = from_js_json(im_profile, "imProfile")?;
    let funding_spread: mva::MarginFundingSpread = from_js_json(funding_spread, "fundingSpread")?;
    let result = mva::compute_mva(
        &im_profile,
        &funding_spread,
        &discount_curve.inner,
        survival_curve.map(|curve| curve.inner.as_ref()),
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Margin valuation adjustment over an expected-IM profile, without
/// own-default weighting.
///
/// Sample each curve on its own calendar clock and integrate the full product.
/// @param imProfile - `ImProfile` (object or JSON) of expected IM.
/// @param fundingSpread - Explicit flat or dated basis-point funding spread covering the posted-margin horizon.
/// @param discountCurve - Risk-free discount curve handle.
/// @returns MVA, expected IM weighted only by time, and complete interval evidence.
/// @throws FinstackError if the profile or spread curve is malformed or invalid, or a curve evaluation is non-finite.
#[wasm_bindgen(js_name = computeMvaWithoutSurvival, unchecked_return_type = "MvaResult")]
pub fn compute_mva_without_survival(
    #[wasm_bindgen(js_name = "imProfile", unchecked_param_type = "ImProfile | string")] im_profile: JsValue,
    #[wasm_bindgen(
        js_name = "fundingSpread",
        unchecked_param_type = "MarginFundingSpread | string"
    )]
    funding_spread: JsValue,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
) -> Result<JsValue, JsValue> {
    compute_mva_inner(&im_profile, &funding_spread, discount_curve, None)
}

/// Margin valuation adjustment weighted by the bank's own survival probability.
///
/// Sample each curve on its own calendar clock and integrate the full product.
/// @param imProfile - `ImProfile` (object or JSON) of expected IM.
/// @param fundingSpread - Explicit flat or dated basis-point funding spread covering the posted-margin horizon.
/// @param discountCurve - Risk-free discount curve handle.
/// @param survivalCurve - The bank's own hazard curve handle.
/// @returns MVA, expected IM weighted only by time, and complete interval evidence.
/// @throws FinstackError if the profile or spread curve is malformed or invalid, or a curve evaluation is non-finite.
#[wasm_bindgen(js_name = computeMvaWithSurvival, unchecked_return_type = "MvaResult")]
pub fn compute_mva_with_survival(
    #[wasm_bindgen(js_name = "imProfile", unchecked_param_type = "ImProfile | string")] im_profile: JsValue,
    #[wasm_bindgen(
        js_name = "fundingSpread",
        unchecked_param_type = "MarginFundingSpread | string"
    )]
    funding_spread: JsValue,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "survivalCurve")] survival_curve: &JsHazardCurve,
) -> Result<JsValue, JsValue> {
    compute_mva_inner(
        &im_profile,
        &funding_spread,
        discount_curve,
        Some(survival_curve),
    )
}

/// Compute unilateral Credit Valuation Adjustment (CVA).
///
/// Twin of Python and Rust `compute_cva`. The unilateral form assumes the
/// institution itself does not default, so it is not the `cva` leg of
/// `computeBilateralXva` (which applies first-to-default weighting):
/// `CVA = (1 - R) * sum EPE_mid * [S_c(t_{i-1}) - S_c(t_i)] * DF_mid`.
/// @param exposureProfile - Strict `ExposureProfile` (object or JSON); only EPE is read.
/// @param counterpartyHazardCurve - Hazard curve for the counterparty's credit, sampled at the profile dates.
/// @param discountCurve - Risk-free discount curve for present-valuing.
/// @param recoveryRate - Recovery on counterparty default, as a decimal in `[0, 1]`.
/// @returns `XvaResult` with `cva`, its per-interval rows and the exposure metrics; `dva`, `fva` and `mva` are absent and `total_xva` equals `cva`.
/// @throws Error if the profile is malformed, empty or inconsistent, `recoveryRate` is not a number in `[0, 1]`, or a curve evaluation fails.
#[wasm_bindgen(js_name = computeCva, unchecked_return_type = "XvaResult")]
pub fn compute_cva(
    #[wasm_bindgen(
        js_name = "exposureProfile",
        unchecked_param_type = "ExposureProfile | string"
    )]
    exposure_profile: JsValue,
    #[wasm_bindgen(js_name = "counterpartyHazardCurve")] counterparty_hazard_curve: &JsHazardCurve,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "recoveryRate", unchecked_param_type = "number")]
    recovery_rate: JsValue,
) -> Result<JsValue, JsValue> {
    let exposure: xva::ExposureProfile = from_js_json(&exposure_profile, "exposureProfile")?;
    let result = finstack_quant_margin::xva::cva::compute_cva(
        &exposure,
        &counterparty_hazard_curve.inner,
        &discount_curve.inner,
        js_f64(&recovery_rate, "recoveryRate")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Compute unilateral Debit Valuation Adjustment (DVA).
///
/// Twin of Python and Rust `compute_dva`. The unilateral form assumes the
/// counterparty does not default, so the own-default gain on ENE is not
/// weighted by counterparty survival:
/// `DVA = (1 - R_own) * sum ENE_mid * [S_own(t_{i-1}) - S_own(t_i)] * DF_mid`.
/// @param exposureProfile - Strict `ExposureProfile` (object or JSON); only the non-negative ENE is read.
/// @param ownHazardCurve - Hazard curve for the institution's own credit.
/// @param discountCurve - Risk-free discount curve for present-valuing.
/// @param ownRecoveryRate - Recovery on own default, as a decimal in `[0, 1]`.
/// @returns DVA in the profile currency (positive = benefit to the desk).
/// @throws Error if the profile is malformed, empty or inconsistent, `ownRecoveryRate` is not a number in `[0, 1]`, or a curve evaluation fails.
#[wasm_bindgen(js_name = computeDva)]
pub fn compute_dva(
    #[wasm_bindgen(
        js_name = "exposureProfile",
        unchecked_param_type = "ExposureProfile | string"
    )]
    exposure_profile: JsValue,
    #[wasm_bindgen(js_name = "ownHazardCurve")] own_hazard_curve: &JsHazardCurve,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "ownRecoveryRate", unchecked_param_type = "number")]
    own_recovery_rate: JsValue,
) -> Result<f64, JsValue> {
    let exposure: xva::ExposureProfile = from_js_json(&exposure_profile, "exposureProfile")?;
    finstack_quant_margin::xva::cva::compute_dva(
        &exposure,
        &own_hazard_curve.inner,
        &discount_curve.inner,
        js_f64(&own_recovery_rate, "ownRecoveryRate")?,
    )
    .map_err(to_js_err)
}

/// Compute Funding Valuation Adjustment (FVA) without default weighting.
///
/// Twin of Python and Rust `compute_fva`:
/// `FVA = sum [EPE_mid * s+ - ENE_mid * s-] * DF_mid * dt`, with both spreads
/// converted from basis points to decimals. Unlike the FVA leg of
/// `computeBilateralXva`, no survival weighting applies.
/// @param exposureProfile - Strict `ExposureProfile` (object or JSON).
/// @param discountCurve - Risk-free discount curve for present-valuing.
/// @param fundingSpreadBp - Funding cost spread in basis points (`50` = 0.50%) applied to EPE; finite and non-negative.
/// @param fundingBenefitBp - Funding benefit spread in basis points applied to ENE; finite, non-negative and at most `fundingSpreadBp`.
/// @returns FVA in the profile currency (positive = net funding cost, negative = net benefit).
/// @throws Error if the profile is malformed, empty or inconsistent, a spread is not a finite non-negative number, the benefit spread exceeds the cost spread, or a discount evaluation fails.
#[wasm_bindgen(js_name = computeFva)]
pub fn compute_fva(
    #[wasm_bindgen(
        js_name = "exposureProfile",
        unchecked_param_type = "ExposureProfile | string"
    )]
    exposure_profile: JsValue,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "fundingSpreadBp", unchecked_param_type = "number")]
    funding_spread_bp: JsValue,
    #[wasm_bindgen(js_name = "fundingBenefitBp", unchecked_param_type = "number")]
    funding_benefit_bp: JsValue,
) -> Result<f64, JsValue> {
    let exposure: xva::ExposureProfile = from_js_json(&exposure_profile, "exposureProfile")?;
    finstack_quant_margin::xva::cva::compute_fva(
        &exposure,
        &discount_curve.inner,
        js_f64(&funding_spread_bp, "fundingSpreadBp")?,
        js_f64(&funding_benefit_bp, "fundingBenefitBp")?,
    )
    .map_err(to_js_err)
}

/// Compute bilateral XVA: CVA, DVA, FVA, MVA, and the all-in adjustment.
///
/// All legs are weighted by joint (first-to-default) survival. MVA is computed
/// only when `funding` carries an `im_profile`. Bilateral DVA uses the
/// supplied ENE measured under the elected collateral and close-out terms.
///
/// The returned object reports the required all-in amount as
/// `total_xva = CVA - DVA + FVA + MVA`. Optional funding legs are absent from
/// the payload when they were not computed.
///
/// @param exposureProfile - Strict `ExposureProfile` (object or JSON) with `times`,
/// `mtm_values`, `epe`, and `ene` arrays of equal length and a `diagnostics`
/// object (`market_roll_failures`, `valuation_failures`, `total_time_points`);
/// unknown fields are rejected.
/// @param counterpartyHazardCurve - Hazard curve for the counterparty's credit.
/// @param ownHazardCurve - Hazard curve for the institution's own credit.
/// @param discountCurve - Risk-free discount curve for present-valuing.
/// @param counterpartyRecoveryRate - Recovery on counterparty default, in `[0, 1]`.
/// @param ownRecoveryRate - Recovery on own default, in `[0, 1]`.
/// @param funding - Optional strict `FundingConfig` (plain object or JSON string) driving FVA and,
/// when it carries `im_profile`, MVA; unknown fields are rejected. Omit or pass `null` for
/// credit legs only.
/// @returns The `XvaResult` as a plain object.
/// @throws Error - If input is malformed or has unknown profile or funding fields, a recovery rate
/// is outside `[0, 1]`, a profile is invalid or has a mismatched IM horizon,
/// or a curve evaluation is non-finite.
///
/// @example
/// ```javascript
/// import init, { core, margin } from "finstack-quant-wasm";
/// await init();
/// const df = new core.DiscountCurve({
///   id: "USD-OIS",
///   baseDate: "2025-01-01",
///   knots: [0.0, 1.0, 5.0, 1.0],
///   interp: "log_linear",
///   extrapolation: "extend",
///   dayCount: "act_365f",
/// });
/// const hz = core.HazardCurve.flat("CPTY", "2025-01-01", 0.02, 0.4, "act_365f");
/// const result = margin.computeBilateralXva(
///   {
///     as_of: "2025-01-01", currency: "USD",
///     basis: { kind: "external", source_id: "complete-grid", policy_id: "unsecured" },
///     dates: ["2025-01-01", "2026-01-01", "2027-01-01"], times: [0, 1, 2],
///     mtm_values: [1e6, 1e6, 1e6], epe: [1e6, 1e6, 1e6], ene: [0, 0, 0],
///     diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 3 },
///   },
///   hz, hz, df, 0.4, 0.4,
///   { funding_spread_bp: 50.0 },
/// );
/// // Annual default increments, average endpoint discount and survival
/// // factors, 60% LGD and 50bp funding. Allow one microdollar for roundoff.
/// if (!(Math.abs(result.cva - 23065.096084009285) < 1e-6 && result.dva === 0 &&
///       result.fva != null && Math.abs(result.fva - 9610.777048091612) < 1e-6 &&
///       result.mva === undefined && Math.abs(result.total_xva - 32675.873132100896) < 1e-6)) {
///   throw new Error("Unexpected bilateral adjustments in USD");
/// }
/// ```
///
/// @example
/// ```typescript
/// import init, { core, margin } from "finstack-quant-wasm";
/// await init();
/// const df = core.DiscountCurve.flat("USD-OIS", "2025-01-01", 0.03, "act_365f");
/// const hz = core.HazardCurve.flat("CPTY", "2025-01-01", 0.02, 0.4, "act_365f");
/// const result = margin.computeBilateralXva(
///   {
///     as_of: "2025-01-01", currency: "USD",
///     basis: { kind: "external", source_id: "complete-grid", policy_id: "unsecured" },
///     dates: ["2025-01-01", "2026-01-01", "2027-01-01"], times: [0, 1, 2],
///     mtm_values: [1e6, 1e6, 1e6], epe: [1e6, 1e6, 1e6], ene: [0, 0, 0],
///     diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 3 },
///   },
///   hz, hz, df, 0.4, 0.4,
///   { funding_spread_bp: 50.0 },
/// );
/// // Annual default increments, average endpoint discount and survival
/// // factors, 60% LGD and 50bp funding. Allow one microdollar for roundoff.
/// if (!(Math.abs(result.cva - 22395.17126052159) < 1e-6 && result.dva === 0 &&
///       result.fva != null && Math.abs(result.fva - 9331.632400522332) < 1e-6 &&
///       result.mva === undefined && Math.abs(result.total_xva - 31726.803661043923) < 1e-6)) {
///   throw new Error("Unexpected bilateral adjustments in USD");
/// }
/// ```
#[wasm_bindgen(js_name = computeBilateralXva, unchecked_return_type = "XvaResult")]
pub fn compute_bilateral_xva(
    #[wasm_bindgen(
        js_name = "exposureProfile",
        unchecked_param_type = "ExposureProfile | string"
    )]
    exposure_profile: JsValue,
    #[wasm_bindgen(js_name = "counterpartyHazardCurve")] counterparty_hazard_curve: &JsHazardCurve,
    #[wasm_bindgen(js_name = "ownHazardCurve")] own_hazard_curve: &JsHazardCurve,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "counterpartyRecoveryRate", unchecked_param_type = "number")]
    counterparty_recovery_rate: JsValue,
    #[wasm_bindgen(js_name = "ownRecoveryRate", unchecked_param_type = "number")]
    own_recovery_rate: JsValue,
    #[wasm_bindgen(
        js_name = "funding",
        unchecked_optional_param_type = "FundingConfig | string | null"
    )]
    funding: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let counterparty_recovery_rate =
        js_f64(&counterparty_recovery_rate, "counterpartyRecoveryRate")?;
    let own_recovery_rate = js_f64(&own_recovery_rate, "ownRecoveryRate")?;
    let exposure: xva::ExposureProfile = from_js_json(&exposure_profile, "exposureProfile")?;
    let funding: Option<xva::FundingConfig> = js_opt_wire(funding.as_ref(), "funding")?;

    let result = finstack_quant_margin::xva::cva::compute_bilateral_xva(
        &exposure,
        &counterparty_hazard_curve.inner,
        &own_hazard_curve.inner,
        &discount_curve.inner,
        counterparty_recovery_rate,
        own_recovery_rate,
        funding.as_ref(),
    )
    .map_err(to_js_err)?;

    to_js_value(&result)
}
