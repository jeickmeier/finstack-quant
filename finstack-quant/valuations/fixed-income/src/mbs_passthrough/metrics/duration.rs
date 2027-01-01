//! Effective duration, effective convexity, and rate-risk rebuild for agency MBS.
//!
//! Implements Rec 14 §§2–5:
//! - Survival-exponent monthly prepayment response law
//!   `H = -log1p(-m)`, `H_shocked = H * exp(-β Δq)`, `m_shocked = -expm1(-H_shocked)`
//!   with literal endpoint preservation and no `0.9999` cap.
//! - Dated fixed-tenor forward refinance proxy `q(d) = -log P_R(d, T) / ACT365F(d, T)`
//!   with frozen unshocked reference `q_ref(d)` per eligible decision month.
//! - Raw holder PV effective duration and unscaled effective convexity on
//!   strictly positive center `H_0`.

use crate::mbs_passthrough::pricer::{
    first_unpaid_accrual_start, next_month_start, price_mbs_raw, price_mbs_raw_with_smms,
    validate_projection_horizon,
};
use crate::mbs_passthrough::{AgencyMbsPassthrough, PrepaymentResponseSpec};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::dates::{Date, DateExt, calendar_by_id_strict};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::rates::clock::model_time;

/// Apply Rec 14 §2's survival-exponent prepayment response law to a baseline
/// monthly mortality `base_smm` under a refinancing proxy rate move `delta_q`.
///
/// - Literal endpoints `0.0` and `1.0` are preserved exactly.
/// - Zero rate move (`delta_q == 0.0`) or zero sensitivity (`sensitivity == 0.0`)
///   preserves `base_smm` exactly.
/// - Interior values `0 < m < 1` evaluate `log H_shocked = log(-log1p(-m)) - β Δq`
///   and `m_shocked = -expm1(-exp(log H_shocked))`, rejecting numerical false
///   zero or false depletion rather than clamping at `0.9999`.
///
/// # Arguments
///
/// * `base_smm` - Baseline monthly mortality in `[0, 1]`.
/// * `delta_q` - Annual decimal refinancing proxy change `q_live(d) - q_ref(d)`.
/// * `sensitivity` - Non-negative finite sensitivity `β` per unit annual decimal rate.
pub(crate) fn survival_exponent_smm(base_smm: f64, delta_q: f64, sensitivity: f64) -> Result<f64> {
    if !base_smm.is_finite() || !(0.0..=1.0).contains(&base_smm) {
        return Err(Error::Validation(format!(
            "MBS base SMM must be finite in [0, 1], got {base_smm}"
        )));
    }
    if !delta_q.is_finite() || !sensitivity.is_finite() || sensitivity < 0.0 {
        return Err(Error::Validation(format!(
            "MBS prepayment response requires finite delta_q ({delta_q}) and non-negative finite sensitivity ({sensitivity})"
        )));
    }
    if base_smm <= 0.0 || base_smm >= 1.0 || delta_q == 0.0 || sensitivity == 0.0 {
        return Ok(base_smm);
    }
    let h = -(-base_smm).ln_1p();
    if !h.is_finite() || h <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS unresolved interior survival exponent for base SMM={base_smm}"
        )));
    }
    let log_h_shocked = h.ln() - sensitivity * delta_q;
    if !log_h_shocked.is_finite() {
        return Err(Error::Validation(format!(
            "MBS shocked survival exponent log out of range: {log_h_shocked}"
        )));
    }
    let h_shocked = log_h_shocked.exp();
    if !h_shocked.is_finite() || h_shocked <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS shocked survival exponent collapsed/overflowed ({h_shocked}) for interior base SMM={base_smm}"
        )));
    }
    let m_shocked = -(-h_shocked).exp_m1();
    if !m_shocked.is_finite() || m_shocked <= 0.0 || m_shocked >= 1.0 {
        return Err(Error::Validation(format!(
            "MBS shocked SMM ({m_shocked}) suffered numerical false depletion or false zero for interior base SMM={base_smm}"
        )));
    }
    Ok(m_shocked)
}

/// Deterministic continuous-zero fixed-tenor forward refinance proxy (Rec 14 §3):
/// `q(d) = -log P_R(d, T) / ACT365F(d, T)` with `T = d + tenor_months`.
pub(crate) fn deterministic_refinance_proxy(
    curve: &dyn Discounting,
    decision_date: Date,
    tenor_months: u32,
) -> Result<f64> {
    let months = i32::try_from(tenor_months).map_err(|_| {
        Error::Validation("MBS refinance proxy tenor_months exceeds calendar range".into())
    })?;
    let end_date = decision_date.add_months(months)?;
    let tau = model_time(decision_date, end_date);
    if !tau.is_finite() || tau <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS refinance proxy requires positive ACT/365F span from {decision_date} to {end_date}"
        )));
    }
    let df = curve.df_between_dates(decision_date, end_date)?;
    if !df.is_finite() || df <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS refinance proxy requires positive finite discount factor on [{decision_date}, {end_date}], got {df}"
        )));
    }
    let rate = -df.ln() / tau;
    if !rate.is_finite() {
        return Err(Error::Validation(format!(
            "MBS refinance proxy rate is non-finite on [{decision_date}, {end_date}]"
        )));
    }
    Ok(rate)
}

/// Compute per-month shocked SMMs for an MBS between `base` and `bumped` markets.
fn compute_shocked_smms(
    mbs: &AgencyMbsPassthrough,
    base: &MarketContext,
    bumped: &MarketContext,
    as_of: Date,
) -> Result<Option<(Vec<f64>, Vec<u32>)>> {
    if mbs.current_face.amount() <= 0.0 {
        return Ok(None);
    }
    let calendar = calendar_by_id_strict(&mbs.payment_rule.calendar_id)?;
    let first_start = first_unpaid_accrual_start(mbs, as_of)?;
    let horizon = validate_projection_horizon(mbs, first_start, calendar)?;

    let mut period_starts = Vec::with_capacity(horizon as usize);
    let mut seasonings = Vec::with_capacity(horizon as usize);
    let mut base_smms = Vec::with_capacity(horizon as usize);

    let mut period_start = first_start;
    for _ in 0..horizon {
        let accrual_end = next_month_start(period_start);
        period_starts.push(period_start);
        seasonings.push(mbs.seasoning_months(accrual_end).max(1));
        base_smms.push(mbs.smm(accrual_end)?);
        period_start = accrual_end;
    }

    let has_interior_smm = base_smms.iter().any(|&m| m > 0.0 && m < 1.0);
    let response = match &mbs.prepayment_response {
        Some(spec) => spec,
        None if !has_interior_smm => return Ok(None),
        None => {
            return Err(Error::Validation(format!(
                "MBS '{}': explicit prepayment_response (Frozen or Responsive) is required for \
                 rate risk when live interior prepayment is present (Rec 14 §2)",
                mbs.id
            )));
        }
    };

    match response {
        PrepaymentResponseSpec::Frozen => Ok(None),
        PrepaymentResponseSpec::Responsive {
            sensitivity,
            proxy_tenor_months,
            refinance_curve_id,
        } => {
            if !has_interior_smm || *sensitivity == 0.0 {
                return Ok(None);
            }
            let refi_id = refinance_curve_id
                .as_ref()
                .unwrap_or(&mbs.discount_curve_id);
            let base_curve = base.get_discount(refi_id)?;
            let bumped_curve = bumped.get_discount(refi_id)?;

            let mut shocked = Vec::with_capacity(base_smms.len());
            for (&p_start, &base_smm) in period_starts.iter().zip(&base_smms) {
                let decision_date = p_start.max(as_of);
                let q_ref = deterministic_refinance_proxy(
                    base_curve.as_ref(),
                    decision_date,
                    *proxy_tenor_months,
                )?;
                let q_live = deterministic_refinance_proxy(
                    bumped_curve.as_ref(),
                    decision_date,
                    *proxy_tenor_months,
                )?;
                let smm = survival_exponent_smm(base_smm, q_live - q_ref, *sensitivity)?;
                shocked.push(smm);
            }
            Ok(Some((shocked, seasonings)))
        }
    }
}

/// Convert a monthly mortality `smm` to annual CPR preserving interior bounds.
fn smm_to_checked_cpr(smm: f64) -> Result<f64> {
    if smm <= 0.0 {
        return Ok(0.0);
    }
    if smm >= 1.0 {
        return Ok(1.0);
    }
    let h = -(-smm).ln_1p();
    let cpr = -(-12.0 * h).exp_m1();
    if !cpr.is_finite() || cpr <= 0.0 || cpr >= 1.0 {
        return Err(Error::Validation(format!(
            "MBS shocked monthly SMM ({smm}) cannot be represented as an interior annual CPR ({cpr})"
        )));
    }
    Ok(cpr)
}

/// Reproject the pool's per-month prepayment vector under a changed market
/// using Rec 14 §§2–3's dated forward proxy and survival-exponent response law.
///
/// Used by `Instrument::rate_risk_rebuild` for both parallel `Dv01` and
/// triangular key-rate `BucketedDv01`.
///
/// # Arguments
///
/// * `mbs` - Base agency MBS passthrough instrument.
/// * `base` - Unshocked base market context supplying frozen reference proxies.
/// * `bumped` - Shocked market context supplying live refinance proxies.
/// * `as_of` - Valuation date.
#[doc(hidden)]
pub fn rate_risk_pool(
    mbs: &AgencyMbsPassthrough,
    base: &MarketContext,
    bumped: &MarketContext,
    as_of: Date,
) -> Result<AgencyMbsPassthrough> {
    let Some((shocked_smms, seasonings)) = compute_shocked_smms(mbs, base, bumped, as_of)? else {
        return Ok(mbs.clone());
    };
    let max_seasoning = seasonings.iter().copied().max().unwrap_or(1) as usize;
    let mut annual_cpr = (1..=max_seasoning)
        .map(|month| mbs.prepayment_spec.annual_cpr(month as u32))
        .collect::<Result<Vec<f64>>>()?;
    for (&smm, &seasoning) in shocked_smms.iter().zip(&seasonings) {
        let idx = (seasoning as usize).saturating_sub(1);
        if let Some(slot) = annual_cpr.get_mut(idx) {
            *slot = smm_to_checked_cpr(smm)?;
        }
    }
    let mut pool = mbs.clone();
    pool.prepayment_spec = PrepaymentModelSpec::vector(annual_cpr)?;
    Ok(pool)
}

/// Effective duration and unscaled effective convexity result.
#[derive(Debug, Clone)]
pub(crate) struct DurationResult {
    /// Effective duration (years).
    pub duration: f64,
    /// Effective convexity (unscaled years²).
    pub convexity: f64,
}

/// Calculate both effective duration and unscaled effective convexity in one
/// two-sided parallel pass per Rec 14 §§4–5.
///
/// Moves all elected active rate curves (discount curve plus any distinct
/// refinance curve under [`PrepaymentResponseSpec::Responsive`]) coherently by
/// `±shock_bp` and evaluates exact per-month survival-exponent SMM overrides on
/// raw unrounded holder PV `H_0`.
pub(crate) fn duration_convexity(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
    shock_bp: Option<f64>,
) -> Result<DurationResult> {
    let shock_bp = shock_bp.unwrap_or(25.0);
    if !shock_bp.is_finite() || shock_bp <= 0.0 {
        return Err(Error::Validation(
            "MBS rate shock must be finite and positive in basis points".into(),
        ));
    }
    let a = shock_bp / 10_000.0;
    let c = a;

    let h_0 = price_mbs_raw(mbs, market, as_of)?;
    if !h_0.is_finite() || h_0 <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS '{}': effective duration and convexity require a strictly positive finite raw center PV, got {h_0}",
            mbs.id
        )));
    }

    // Move all elected active rate sources coherently for combined parallel risk (Rec 14 §4).
    let mut active_curves = vec![mbs.discount_curve_id.clone()];
    if let Some(PrepaymentResponseSpec::Responsive {
        refinance_curve_id: Some(refi_id),
        ..
    }) = &mbs.prepayment_response
        && *refi_id != mbs.discount_curve_id
    {
        active_curves.push(refi_id.clone());
    }

    let up_bumps: Vec<_> = active_curves
        .iter()
        .map(|id| {
            MarketDataTarget::DiscountCurve(id.clone()).into_bump(BumpSpec::parallel_bp(shock_bp))
        })
        .collect();
    let down_bumps: Vec<_> = active_curves
        .iter()
        .map(|id| {
            MarketDataTarget::DiscountCurve(id.clone()).into_bump(BumpSpec::parallel_bp(-shock_bp))
        })
        .collect();

    let market_up = market.bump(up_bumps)?;
    let market_down = market.bump(down_bumps)?;

    let smms_up = compute_shocked_smms(mbs, market, &market_up, as_of)?.map(|(s, _)| s);
    let smms_down = compute_shocked_smms(mbs, market, &market_down, as_of)?.map(|(s, _)| s);

    let h_up = price_mbs_raw_with_smms(mbs, &market_up, as_of, smms_up.as_deref())?;
    let h_down = price_mbs_raw_with_smms(mbs, &market_down, as_of, smms_down.as_deref())?;

    // Rec 14 §5 exact stencil formulas:
    // u = (H_+ - H_0) / a, l = (H_0 - H_-) / c
    // D_eff = -(c u + a l) / ((a + c) H_0)
    // C_eff = 2 (u - l) / ((a + c) H_0)
    let u = (h_up - h_0) / a;
    let l = (h_0 - h_down) / c;
    let denom = (a + c) * h_0;
    let duration = -(c * u + a * l) / denom;
    let convexity = 2.0 * (u - l) / denom;

    Ok(DurationResult {
        duration,
        convexity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mbs_passthrough::{AgencyProgram, MbsPaymentRule};
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    const BETA_DOUBLE: f64 = std::f64::consts::LN_2 / 0.01;

    /// Rec 14 independent arithmetic check §2:
    /// Base SMM = 0.20, β = ln(2)/0.01 -> -100 bp gives 0.36, +100 bp gives 0.105572809000.
    #[test]
    fn survival_exponent_smm_matches_rec14_arithmetic() {
        let down = survival_exponent_smm(0.20, -0.01, BETA_DOUBLE).expect("down");
        let up = survival_exponent_smm(0.20, 0.01, BETA_DOUBLE).expect("up");
        assert!((down - 0.36).abs() < 1e-14, "down={down}");
        assert!((up - 0.105_572_809_000_084_14).abs() < 1e-14, "up={up}");

        // Literal endpoints preserved exactly.
        assert_eq!(survival_exponent_smm(0.0, -0.05, BETA_DOUBLE).unwrap(), 0.0);
        assert_eq!(survival_exponent_smm(1.0, 0.05, BETA_DOUBLE).unwrap(), 1.0);
        assert_eq!(survival_exponent_smm(0.20, 0.0, BETA_DOUBLE).unwrap(), 0.20);

        // No 0.9999 cap: interior high-SMM move > 0.9999 succeeds without clamping.
        let high = survival_exponent_smm(0.50, -0.04, BETA_DOUBLE).expect("high");
        assert!(high > 0.9999 && high < 1.0, "high={high}");

        // Numerical false depletion fails instead of silently clamping to 0.9999 or 1.0.
        assert!(survival_exponent_smm(0.50, -0.50, BETA_DOUBLE).is_err());
    }

    /// Rec 14 independent arithmetic check §§2–5:
    /// Two-installment zero-WAC, zero-coupon pool of 100 paying 2025-02-18 and
    /// 2025-03-17 (15th-day Following on usny). Opening 2025-01-01 flat 3%
    /// continuous ACT/365F curve, first-month SMM 0.20, β = ln(2)/0.01, ±100 bp.
    /// Expected:
    /// - Raw center: 99.51793708797
    /// - Effective duration: 0.17395476792
    /// - Effective convexity: -0.18179758996
    /// - DV01 (at ±100 bp): -0.0017311619650
    #[test]
    fn rec14_two_installment_effective_risk_matches_independent_arithmetic() {
        let as_of = date!(2025 - 01 - 01);
        let cpr_20_smm = -(-12.0 * -(-0.20_f64).ln_1p()).exp_m1();
        let mut mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("REC14-2M"))
            .pool_id("REC14".into())
            .agency(AgencyProgram::GnmaI)
            .original_face(Money::from((100_i64, Currency::USD)))
            .current_face(Money::from((100_i64, Currency::USD)))
            .wac(0.0)
            .coupon(0.0)
            .wam_months(2)
            .issue_date(as_of)
            .issue_loan_age_months(0)
            .maturity(date!(2025 - 03 - 01))
            .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::GnmaI, "usny").expect("rule"))
            .prepayment_spec(PrepaymentModelSpec::constant_cpr(cpr_20_smm).expect("cpr"))
            .prepayment_response(
                PrepaymentResponseSpec::responsive(BETA_DOUBLE, 12, None).expect("resp"),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("mbs");

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, (-0.30_f64).exp())])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new().insert(disc).expect("market");

        let center = price_mbs_raw(&mbs, &market, as_of).expect("center");
        assert!((center - 99.517_937_087_97).abs() < 1e-8, "center={center}");

        let effective = duration_convexity(&mbs, &market, as_of, Some(100.0)).expect("effective");
        assert!(
            (effective.duration - 0.173_954_767_92).abs() < 1e-8,
            "duration={}",
            effective.duration
        );
        assert!(
            (effective.convexity - (-0.181_797_589_96)).abs() < 1e-8,
            "convexity={}",
            effective.convexity
        );

        mbs.metric_pricing_overrides.bump_config.rate_bump_bp = Some(100.0);
        let dv01 = mbs
            .price_with_metrics(&market, as_of, &[MetricId::Dv01], PricingOptions::default())
            .expect("dv01")
            .get_measures()["dv01"];
        assert!((dv01 - (-0.001_731_161_965_0)).abs() < 1e-10, "dv01={dv01}");
    }

    /// Rec 14 §3: distinct refinance curve leaves prepayment unchanged when only
    /// the discount curve is shocked.
    #[test]
    fn distinct_refinance_curve_decouples_discount_only_shock() {
        let as_of = date!(2024 - 01 - 15);
        let mut mbs = AgencyMbsPassthrough::example().expect("mbs");
        mbs.prepayment_response = Some(
            PrepaymentResponseSpec::responsive(BETA_DOUBLE, 120, Some(CurveId::new("USD-REFI")))
                .expect("resp"),
        );

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (40.0, (-0.04 * 40.0_f64).exp())])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let refi = DiscountCurve::builder("USD-REFI")
            .base_date(as_of)
            .knots([(0.0, 1.0), (40.0, (-0.05 * 40.0_f64).exp())])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("refi");
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(refi)
            .expect("refi");

        // Bump ONLY discount curve (leave USD-REFI unchanged).
        let bumped_disc_only = market
            .bump([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS"))
                .into_bump(BumpSpec::parallel_bp(50.0))])
            .expect("bump");
        let rebuilt = rate_risk_pool(&mbs, &market, &bumped_disc_only, as_of).expect("rebuilt");
        // Every month's SMM must remain equal to base SMM because USD-REFI did not move.
        for month in [1_u32, 12, 30, 60] {
            let base_smm = mbs.prepayment_spec.smm(month).expect("base");
            let rebuilt_smm = rebuilt.prepayment_spec.smm(month).expect("rebuilt");
            assert!(
                (base_smm - rebuilt_smm).abs() < 1e-14,
                "month {month}: base={base_smm}, rebuilt={rebuilt_smm}"
            );
        }
    }

    #[test]
    fn effective_convexity_is_negative_for_premium_responsive_pool() {
        let as_of = date!(2024 - 01 - 15);
        let mut mbs = AgencyMbsPassthrough::example().expect("mbs");
        mbs.wac = 0.075;
        mbs.coupon = 0.07;
        mbs.prepayment_spec = PrepaymentModelSpec::psa(2.0).expect("psa");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (5.0, 0.80),
                (10.0, 0.60),
                (40.0, 0.20),
            ])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new().insert(disc).expect("market");

        let res = duration_convexity(&mbs, &market, as_of, Some(50.0)).expect("effective");
        assert!(
            res.convexity < 0.0,
            "premium responsive MBS must have negative effective convexity, got {}",
            res.convexity
        );
    }

    #[test]
    fn omitted_prepayment_response_errors_with_live_prepayment_but_allows_zero_cpr() {
        let as_of = date!(2024 - 01 - 15);
        let mut mbs = AgencyMbsPassthrough::example().expect("mbs");
        mbs.prepayment_response = None;
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (40.0, (-0.04 * 40.0_f64).exp())])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new().insert(disc).expect("market");

        // With 100 PSA and no prepayment_response, rate risk must fail (no implicit doubling).
        assert!(duration_convexity(&mbs, &market, as_of, Some(25.0)).is_err());

        // With 0% CPR and no prepayment_response, refinance independence holds.
        mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("0 cpr");
        let res = duration_convexity(&mbs, &market, as_of, Some(25.0)).expect("0 cpr ok");
        assert!(res.duration > 0.0);
        assert!(res.convexity > 0.0);
    }
}
