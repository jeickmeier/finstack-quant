//! Effective duration and convexity for agency MBS.
//!
//! Effective duration and convexity measure the price sensitivity of MBS
//! to parallel shifts in interest rates, accounting for the change in
//! prepayment behavior as rates change.

use crate::mbs_passthrough::AgencyMbsPassthrough;
use crate::mbs_passthrough::pricer::price_mbs;
use finstack_quant_cashflows::builder::{PrepaymentCurve, PrepaymentModelSpec};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, DayCountContext};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;

use super::PREPAY_RATE_SENSITIVITY;

/// Scale a prepayment model's speed by a rate-shift multiplier.
///
/// `rate_shift` is the parallel curve shift in decimal (e.g. `+0.0025` for a
/// +25 bp bump). The prepayment speed is multiplied by `exp(-β·rate_shift)`
/// with the module-shared β ([`PREPAY_RATE_SENSITIVITY`]): a positive shift
/// (rates up) slows prepayment, a negative shift speeds it up. For a PSA
/// model the `speed_multiplier` is scaled; for constant/lockout models the
/// annual `cpr` is scaled.
fn rate_shift_prepayment(
    model: &PrepaymentModelSpec,
    rate_shift: f64,
) -> Result<PrepaymentModelSpec> {
    let multiplier = (-PREPAY_RATE_SENSITIVITY * rate_shift).exp();
    // Apply the exact same SMM-space exponential multiplier and safety cap as `mc_oas::rate_adjusted_smm`.
    let shift_cpr = |cpr: f64| -> f64 {
        let base_smm = 1.0 - (1.0 - cpr.clamp(0.0, 1.0)).powf(1.0 / 12.0);
        let adj_smm = (base_smm * multiplier).clamp(0.0, super::mc_oas::SMM_SAFETY_CAP);
        1.0 - (1.0 - adj_smm).powi(12)
    };
    let shift_abs = |rate: f64| (rate * multiplier).clamp(0.0, super::mc_oas::SMM_SAFETY_CAP);
    match model.curve() {
        PrepaymentCurve::Psa { .. } => {
            // Expand the 30-month PSA ramp to a vector and apply the exact same
            // SMM-space exponential multiplier and safety cap as `mc_oas::rate_adjusted_smm`.
            let ramp = (1..=30_u32)
                .map(|month| Ok(shift_cpr(model.annual_cpr(month)?)))
                .collect::<Result<Vec<f64>>>()?;
            PrepaymentModelSpec::vector(ramp)
        }
        PrepaymentCurve::Abs { speed } => PrepaymentModelSpec::abs(shift_abs(*speed)),
        PrepaymentCurve::Vector { annual_cpr } => {
            PrepaymentModelSpec::vector(annual_cpr.iter().copied().map(shift_cpr).collect())
        }
        PrepaymentCurve::Constant { cpr } => PrepaymentModelSpec::constant_cpr(shift_cpr(*cpr)),
        PrepaymentCurve::Lockout {
            lockout_months,
            post_lockout_cpr,
        } => PrepaymentModelSpec::lockout(*lockout_months, shift_cpr(*post_lockout_cpr)),
    }
}

/// Reproject the pool's prepayment speed under a changed financing curve.
/// The refinancing proxy is the continuously compounded rate through current
/// WAM, measured from valuation date. Parallel and bucketed risk use this same
/// rate difference and the existing empirical prepayment multiplier.
#[doc(hidden)]
pub fn rate_risk_pool(
    mbs: &AgencyMbsPassthrough,
    base: &MarketContext,
    bumped: &MarketContext,
    as_of: Date,
) -> Result<AgencyMbsPassthrough> {
    let end = as_of.add_months(i32::try_from(mbs.wam_months).map_err(|_| {
        finstack_quant_core::Error::Validation("MBS WAM months exceed supported range".into())
    })?)?;
    let base_curve = base.get_discount(&mbs.discount_curve_id)?;
    let bumped_curve = bumped.get_discount(&mbs.discount_curve_id)?;
    let horizon = base_curve
        .day_count()
        .year_fraction(as_of, end, DayCountContext::default())?;
    if horizon <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "MBS rate risk requires positive remaining WAM".into(),
        ));
    }
    let shift = (base_curve.df_between_dates(as_of, end)?.ln()
        - bumped_curve.df_between_dates(as_of, end)?.ln())
        / horizon;
    let mut pool = mbs.clone();
    pool.prepayment_spec = rate_shift_prepayment(&mbs.prepayment_spec, shift)?;
    Ok(pool)
}

/// Duration and convexity result.
#[derive(Debug, Clone)]
pub(crate) struct DurationResult {
    /// Effective duration (years)
    pub duration: f64,
    /// Effective convexity (years^2)
    pub convexity: f64,
}

/// Calculate both effective duration and convexity in one pass.
///
/// This is more efficient than calculating them separately as it
/// only requires three price calculations.
pub(crate) fn duration_convexity(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
    shock_bp: Option<f64>,
) -> Result<DurationResult> {
    let shock_bp = shock_bp.unwrap_or(25.0);
    if !shock_bp.is_finite() || shock_bp <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "MBS rate shock must be finite and positive in basis points".into(),
        ));
    }
    let shock = shock_bp / 10_000.0; // Convert to decimal

    let base_price = price_mbs(mbs, market, as_of)?.amount();

    if !base_price.is_finite() || base_price.abs() < 1e-10 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "MBS '{}': effective duration and convexity require a non-zero finite base price, got {base_price}",
            mbs.id
        )));
    }

    // Create bumped markets using shared calibration bump helpers (parallel bump in bp).
    let market_up =
        market.bump([
            MarketDataTarget::DiscountCurve(mbs.discount_curve_id.clone())
                .into_bump(BumpSpec::parallel_bp(shock_bp)),
        ])?;
    let market_down =
        market.bump([
            MarketDataTarget::DiscountCurve(mbs.discount_curve_id.clone())
                .into_bump(BumpSpec::parallel_bp(-shock_bp)),
        ])?;

    // Effective measures require the prepayment speed to respond to the rate
    // bump — otherwise the projected cashflows are identical up and down and
    // agency MBS cannot exhibit its characteristic negative convexity. We
    // re-shift the pool's prepayment model in each bumped scenario: rates up
    // slow prepayment, rates down speed it up. (A static PSA bump alone leaves
    // cashflows unchanged and yields near-zero convexity.)
    let mbs_up = rate_risk_pool(mbs, market, &market_up, as_of)?;
    let mbs_down = rate_risk_pool(mbs, market, &market_down, as_of)?;

    // Get bumped prices (curve bump + rate-dependent prepayment).
    let price_up = price_mbs(&mbs_up, &market_up, as_of)?.amount();
    let price_down = price_mbs(&mbs_down, &market_down, as_of)?.amount();

    // Calculate effective duration
    // Duration = -(dP/dY) / P.
    let duration = (price_down - price_up) / (2.0 * base_price * shock);

    // Calculate effective convexity
    // Convexity = (d²P/dY²) / P = (P_up + P_down - 2×P_base) / (P_base × shock²)
    let convexity = (price_up + price_down - 2.0 * base_price) / (base_price * shock * shock);

    Ok(DurationResult {
        duration,
        convexity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mbs_passthrough::{AgencyProgram, PoolType};
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::bumps::BumpSpec;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    fn create_test_mbs() -> AgencyMbsPassthrough {
        AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("TEST-MBS"))
            .pool_id("TEST-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(Date::from_calendar_date(2024, Month::January, 1).expect("valid"))
            .issue_loan_age_months(0)
            .maturity(Date::from_calendar_date(2054, Month::January, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("valid model"))
            .discount_curve_id(CurveId::new("USD-TSY"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs")
    }

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-TSY")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (5.0, 0.80),
                (10.0, 0.60),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        let fixings = ScalarTimeSeries::new(
            "FIXING:USD-TSY",
            vec![
                (
                    Date::from_calendar_date(2024, Month::January, 1).expect("valid"),
                    0.03,
                ),
                (
                    Date::from_calendar_date(2024, Month::January, 15).expect("valid"),
                    0.03,
                ),
            ],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixing series");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert_series(fixings)
    }

    #[test]
    fn test_effective_duration() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let duration = duration_convexity(&mbs, &market, as_of, Some(25.0))
            .expect("duration")
            .duration;

        // MBS duration can be positive or negative depending on rate environment
        // Just check it's a reasonable value
        assert!(duration.abs() < 30.0);
    }

    #[test]
    fn test_effective_convexity() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let convexity = duration_convexity(&mbs, &market, as_of, Some(25.0))
            .expect("convexity")
            .convexity;

        // MBS typically has negative convexity due to prepayment option
        // However, the sign depends on rate level and prepayment model
        // Just check it's a reasonable value
        assert!(convexity.abs() < 1000.0);
    }

    /// Item 9 regression: effective convexity must reflect rate-dependent
    /// prepayment.
    ///
    /// With a *static* PSA bump the projected cashflows are identical at the
    /// up and down shocks, so `P_up + P_down - 2*P_base ≈ 0` and the MBS shows
    /// essentially zero convexity — it can never exhibit the negative
    /// convexity that defines agency MBS. After the fix the prepayment speed
    /// re-shifts with the bump (rates down → faster prepay, rates up → slower),
    /// so a premium pool prices below the linear (duration-only) prediction in
    /// both directions and the effective convexity is materially negative.
    #[test]
    fn effective_convexity_is_negative_with_rate_dependent_prepayment() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        // Premium pool: pass-through well above the curve, so faster
        // prepayment (rates down) destroys value and slower prepayment
        // (rates up) extends a premium — the classic negative-convexity setup.
        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("TEST-MBS-NEGCVX"))
            .pool_id("TEST-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.075)
            .coupon(0.07)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(Date::from_calendar_date(2024, Month::January, 1).expect("valid"))
            .issue_loan_age_months(0)
            .maturity(Date::from_calendar_date(2054, Month::January, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(2.0).expect("valid model"))
            .discount_curve_id(CurveId::new("USD-TSY"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs");
        let market = create_test_market(as_of);

        let result = duration_convexity(&mbs, &market, as_of, Some(50.0)).expect("result");

        // Offline annuity-ratio projection with 200 PSA, SMM-space rate scaling
        // matching mc_oas::rate_adjusted_smm, the USNY payment calendar and
        // ±50 bp shocks; the accrual month starting on the issue date is PSA
        // month 1. Units are years squared.
        assert!((result.convexity - (-306.174_523_681_399)).abs() < 1e-6);
        // A premium agency MBS exhibits negative effective convexity.
        assert!(
            result.convexity < 0.0,
            "premium MBS should show negative effective convexity, got {}",
            result.convexity
        );
    }

    /// The rate-shift prepayment helper must speed up prepayment when rates
    /// fall and slow it when rates rise.
    #[test]
    fn rate_shift_prepayment_responds_to_rate_direction() {
        let base = PrepaymentModelSpec::psa(1.0).expect("valid model");

        // Rates up (+50 bp): prepayment slows → speed multiplier below base.
        let up = rate_shift_prepayment(&base, 0.005).expect("valid bump");
        let up_smm = up.smm(60).expect("smm");
        // Rates down (-50 bp): prepayment speeds up → above base.
        let down = rate_shift_prepayment(&base, -0.005).expect("valid bump");
        let down_smm = down.smm(60).expect("smm");
        let base_smm = base.smm(60).expect("smm");

        assert!(
            up_smm < base_smm,
            "rates up should slow prepayment: up SMM {up_smm} >= base {base_smm}"
        );
        assert!(
            down_smm > base_smm,
            "rates down should speed prepayment: down SMM {down_smm} <= base {base_smm}"
        );
    }

    #[test]
    fn test_duration_convexity_combined() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let result = duration_convexity(&mbs, &market, as_of, Some(25.0)).expect("result");

        // A par-area pass-through loses value when rates rise, and the pass is
        // deterministic.
        let again = duration_convexity(&mbs, &market, as_of, Some(25.0)).expect("result");
        assert_eq!(result.duration, again.duration);
        assert_eq!(result.convexity, again.convexity);
        assert!(result.duration > 0.0, "duration {}", result.duration);
    }

    #[test]
    fn test_bump_discount_curve() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);
        let curve_id = CurveId::new("USD-TSY");

        let mut bumped_market = market.clone();
        bumped_market
            .apply_curve_bump_in_place(&curve_id, BumpSpec::parallel_bp(100.0))
            .expect("bump");

        let original = market.get_discount(&curve_id).expect("original");
        let bumped = bumped_market.get_discount(&curve_id).expect("bumped");

        // Bumped curve should have lower discount factors (higher rates)
        let df_original = original.df(5.0).expect("df");
        let df_bumped = bumped.df(5.0).expect("df");

        assert!(df_bumped < df_original);
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    #[test]
    fn mbs_dv01_reprojects_the_same_prepayments_as_duration() {
        let as_of = date!(2024 - 01 - 15);
        let mbs = AgencyMbsPassthrough::example().expect("mbs");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (40.0, 0.201_896_517_994_655_38)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
        let dynamic = duration_convexity(&mbs, &market, as_of, Some(1.0)).expect("duration");
        let result = mbs
            .price_with_metrics(&market, as_of, &[MetricId::Dv01], PricingOptions::default())
            .expect("metrics");
        // Offline 348-month annuity-ratio projection on 950k face
        // including the December receivable and full principal at Jan 2052 maturity.
        // Pool age counts calendar months from the January 2022 issue month
        // to each accrual month's end.
        // A ±1 bp shift on the flat 4% curve scales monthly SMM by 2^(∓0.01),
        // matching mc_oas::rate_adjusted_smm.
        // Compare years and USD per bp separately, allowing only rounding
        // in the price differences.
        assert!((dynamic.duration - 7.516_485_993_034_288).abs() < 1e-9);
        assert!((result.get_measures()["dv01"] - (-715.138_521_147_775_5)).abs() < 1e-7);
    }

    #[test]
    fn mbs_bucketed_rate_risk_reconciles_with_parallel_projection_risk() {
        let as_of = date!(2024 - 01 - 15);
        let mbs = AgencyMbsPassthrough::example().expect("mbs");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (40.0, 0.201_896_517_994_655_38)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
        let result = mbs
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Dv01, MetricId::BucketedDv01],
                PricingOptions::default(),
            )
            .expect("metrics");
        let parallel = result.get_measures()["dv01"];
        let bucketed = result.get_measures()["bucketed_dv01"];
        assert!(
            (parallel - bucketed).abs() < 0.001 * parallel.abs(),
            "parallel {parallel} versus buckets {bucketed}"
        );
    }

    #[test]
    fn duration_is_positive_for_a_fixed_prepayment_pool() {
        let as_of = date!(2024 - 01 - 15);
        let mut mbs = AgencyMbsPassthrough::example().expect("mbs");
        mbs.prepayment_spec = PrepaymentModelSpec::psa(0.0).expect("valid model");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (40.0, 0.201_896_517_994_655_38)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
        assert!(
            duration_convexity(&mbs, &market, as_of, None)
                .expect("duration")
                .duration
                > 0.0
        );
    }

    #[test]
    fn psa_rate_shift_matches_mc_oas_smm_scaling() {
        let psa = PrepaymentModelSpec::psa(1.5).expect("psa");
        let rate_shift = -0.005;
        let shifted = rate_shift_prepayment(&psa, rate_shift).expect("shifted");
        let multiplier = (-PREPAY_RATE_SENSITIVITY * rate_shift).exp();
        for month in [1_u32, 10, 30, 60] {
            let base_cpr = psa.annual_cpr(month).expect("base cpr");
            let base_smm = 1.0 - (1.0 - base_cpr).powf(1.0 / 12.0);
            let expected_smm =
                (base_smm * multiplier).clamp(0.0, super::super::mc_oas::SMM_SAFETY_CAP);
            let actual_smm = shifted.smm(month).expect("shifted smm");
            assert!(
                (actual_smm - expected_smm).abs() < 1e-12,
                "month {month}: actual={actual_smm}, expected={expected_smm}"
            );
        }
    }
}
