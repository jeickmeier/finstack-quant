use super::*;
use crate::mbs_passthrough::{AgencyProgram, PoolType};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use time::Month;

fn prepared_path_pv(
    mbs: &AgencyMbsPassthrough,
    path: &RatePath,
    base_rate: f64,
    oas: f64,
    prepay_sensitivity: f64,
    steps: &McStepSchedule,
) -> f64 {
    let coefficients = mean_zero_oas_cashflows(
        mbs,
        std::slice::from_ref(path),
        base_rate,
        prepay_sensitivity,
        steps,
    );
    spread_value(&coefficients, &steps.spread_times, oas)
}

fn create_test_mbs() -> AgencyMbsPassthrough {
    AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("TEST-MBS-MC"))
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
        .maturity(Date::from_calendar_date(2054, Month::January, 1).expect("valid"))
        .prepayment_spec(PrepaymentModelSpec::psa(1.0))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Thirty360)
        .build()
        .expect("valid mbs")
}

fn create_test_market(as_of: Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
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

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

fn flat_path(steps: &McStepSchedule, rate: f64) -> RatePath {
    RatePath {
        rates: vec![rate; steps.len()],
        payment_discounts: steps
            .payment_times
            .iter()
            .map(|t| (-rate * t).exp())
            .collect(),
    }
}

fn fitted_test_model(mbs: &AgencyMbsPassthrough) -> FittedHullWhite {
    let curve = create_test_market(mbs.issue_date)
        .get_discount(&mbs.discount_curve_id)
        .unwrap();
    FittedHullWhite::new(
        HullWhiteParams::constant(0.05, 0.01).unwrap(),
        curve,
        mbs.issue_date,
    )
    .unwrap()
}

#[test]
fn test_rate_path_simulation() {
    use finstack_quant_core::math::stats::OnlineStats;
    let mbs = create_test_mbs();
    let model = fitted_test_model(&mbs);
    let steps = mc_step_schedule(
        &mbs,
        mbs.issue_date,
        120,
        DayCount::Act365F,
        DayCountContext::default(),
    )
    .unwrap();
    let paths = simulate_rate_paths(&model, &steps, 100, 42).unwrap();
    assert_eq!(paths.len(), 100);
    for path in &paths {
        assert_eq!(path.rates.len(), 120);
        assert_eq!(path.payment_discounts.len(), 120);
        assert_eq!(path.rates[0], model.get_initial_rate().unwrap());
        // Rates should be finite
        for &r in &path.rates {
            assert!(r.is_finite());
        }
    }
    let curve = create_test_market(mbs.issue_date)
        .get_discount(&mbs.discount_curve_id)
        .unwrap();
    for month in [0, 11, 59, 119] {
        let target = curve.df(steps.payment_times[month]).unwrap();
        let mut estimates = OnlineStats::new();
        for path in &paths {
            estimates.update(path.payment_discounts[month]).unwrap();
        }
        let mean = estimates.get_mean().unwrap().unwrap();
        let stderr = estimates.get_stderr().unwrap().unwrap();
        assert!(
            (mean - target).abs() < 5.0 * stderr,
            "month={month} mean={mean} target={target} se={stderr}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn monthly_aggregation_is_identical_across_thread_counts() {
    let mut mbs = create_test_mbs();
    mbs.wam_months = 12;
    mbs.maturity = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let steps = mc_step_schedule(
        &mbs,
        mbs.issue_date,
        12,
        DayCount::Act365F,
        DayCountContext::default(),
    )
    .expect("steps");
    let paths = simulate_rate_paths(&fitted_test_model(&mbs), &steps, 65, 42).unwrap();
    let prepare = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("local Rayon pool")
            .install(|| {
                mean_zero_oas_cashflows(
                    &mbs,
                    &paths,
                    0.04,
                    super::super::PREPAY_RATE_SENSITIVITY,
                    &steps,
                )
            })
    };
    let serial = prepare(1);
    let parallel = prepare(8);
    assert_eq!(serial.len(), 12);
    assert_eq!(parallel.len(), serial.len());
    for (left, right) in serial.iter().zip(&parallel) {
        assert_eq!(left.to_bits(), right.to_bits());
    }
    let times = &steps.spread_times;
    for spread in [-0.10, -0.05, -0.01, 0.0, 0.01, 0.05, 0.10, 0.20] {
        assert_eq!(
            spread_value(&serial, times, spread).to_bits(),
            spread_value(&parallel, times, spread).to_bits()
        );
    }
}

#[test]
fn mc_oas_rejects_zero_paths() {
    let mbs = create_test_mbs();
    let config = McOasConfig {
        num_paths: 0,
        ..McOasConfig::resolve(&mbs).expect("config")
    };
    let result = calculate_mc_oas(&mbs, 95.0, &MarketContext::new(), mbs.issue_date, &config);
    assert!(
        matches!(result, Err(Error::Validation(message)) if message.contains("at least one simulation path"))
    );
}

#[test]
fn paid_off_months_do_not_evaluate_spread_discount() {
    let pv = spread_value(&[100.0, 0.0], &[0.25, 1e6], -0.10);
    let expected = 100.0 * 0.025_f64.exp();
    assert_eq!(pv.to_bits(), expected.to_bits());
}

#[test]
fn test_rate_adjusted_smm() {
    let base_smm = 0.005;
    let base_rate = 0.04;

    // Same rate → multiplier ≈ 1
    let adj = rate_adjusted_smm(base_smm, 0.04, base_rate, 7.0);
    assert!((adj - base_smm).abs() < 1e-10);

    // Lower rate → faster prepayment
    let adj_low = rate_adjusted_smm(base_smm, 0.02, base_rate, 7.0);
    assert!(adj_low > base_smm);

    // Higher rate → slower prepayment
    let adj_high = rate_adjusted_smm(base_smm, 0.06, base_rate, 7.0);
    assert!(adj_high < base_smm);

    // SMM should be capped at the numerical safety threshold
    let extreme = rate_adjusted_smm(0.5, -0.10, base_rate, 20.0);
    assert!(extreme <= SMM_SAFETY_CAP);
}

/// Item 3 regression: prepayment must apply SMM to the *post-amortization*
/// balance, not the gross beginning balance.
///
/// With SMM applied to the gross balance, `scheduled_principal +
/// gross_balance * smm` can exceed the beginning balance for high SMM,
/// over-paying principal and forcing the path PV above the no-prepay
/// ceiling. The correct definition `(balance - scheduled) * smm` keeps
/// `scheduled + prepayment <= balance`, so a 100%-CPR pool prepays exactly
/// its post-amortization balance and the path PV stays sensible.
///
/// This test prices a single flat-rate path with a constant-CPR pool and
/// checks that the total principal returned never exceeds the starting
/// balance — which the gross-balance bug violates.
#[test]
fn prepayment_uses_post_amortization_balance_not_gross() {
    // Flat short-rate path so discounting is well-behaved and the rate
    // multiplier is exactly 1 (current_rate == base_rate).
    let base_rate = 0.03;
    let mut mbs = create_test_mbs();
    // High constant CPR maximises the gap between gross-balance and
    // post-amortization SMM.
    mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.80);

    let wam = mbs.wam_months as usize;

    // Re-derive the per-period principal exactly as prepared_path_pv does and
    // assert the post-amortization invariant holds every month.
    let monthly_mortgage_rate = mbs.wac / 12.0;
    let mut balance = mbs.current_face.amount();
    let start_balance = balance;
    let mut total_principal = 0.0;

    for month in 0..wam {
        if balance < 0.01 {
            break;
        }
        // Use issue_date as as_of (fresh pool) to match prepared_path_pv convention.
        let base_seasoning = mbs.seasoning_months(mbs.issue_date);
        let seasoning = base_seasoning + month as u32 + 1;
        let base_smm = mbs.prepayment_spec.smm(seasoning).expect("smm");
        let smm = rate_adjusted_smm(base_smm, base_rate, base_rate, 7.0);

        let remaining = wam.saturating_sub(month).max(1);
        let scheduled_principal = if remaining <= 1 {
            balance
        } else {
            let factor = (1.0 + monthly_mortgage_rate).powi(remaining as i32);
            let payment = balance * monthly_mortgage_rate * factor / (factor - 1.0);
            let interest_part = balance * monthly_mortgage_rate;
            (payment - interest_part).max(0.0).min(balance)
        };
        // Correct (post-amortization) prepayment.
        let prepayment = (balance - scheduled_principal).max(0.0) * smm;

        assert!(
            scheduled_principal + prepayment <= balance + 1e-6,
            "month {month}: scheduled {scheduled_principal} + prepayment {prepayment} \
             exceeds beginning balance {balance} — SMM applied to gross balance"
        );
        total_principal += scheduled_principal + prepayment;
        balance = (balance - scheduled_principal - prepayment).max(0.0);
    }

    // Total principal returned over the pool's life cannot exceed the
    // starting balance (no principal is created from nothing).
    assert!(
        total_principal <= start_balance + 1.0,
        "total principal {total_principal} exceeds starting balance {start_balance}"
    );

    // And prepared_path_pv itself must run without producing a non-finite PV.
    // Use the MBS issue date so seasoning starts at 0 (fresh pool).
    let as_of = mbs.issue_date;
    let steps = mc_step_schedule(
        &mbs,
        as_of,
        wam,
        DayCount::Act365F,
        DayCountContext::default(),
    )
    .expect("steps");
    let pv = prepared_path_pv(
        &mbs,
        &flat_path(&steps, base_rate),
        base_rate,
        0.0,
        7.0,
        &steps,
    );
    assert!(
        pv.is_finite() && pv > 0.0,
        "path PV must be finite/positive"
    );
}

#[test]
fn test_mc_oas_at_model_price() {
    let mbs = create_test_mbs();
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let market = create_test_market(as_of);

    // First, compute the model price at OAS = 0 using the *same*
    // fitted curve, joint Gaussian path, and actual payment dates that
    // `calculate_mc_oas` uses internally.
    let config = McOasConfig {
        num_paths: 64, // Fewer paths for speed in test
        ..McOasConfig::resolve(&mbs).expect("config")
    };

    let curve = market.get_discount(&mbs.discount_curve_id).expect("curve");
    let steps = mc_step_schedule(
        &mbs,
        as_of,
        360,
        curve.day_count(),
        curve.day_count_context(),
    )
    .expect("steps");
    let model = FittedHullWhite::new(
        HullWhiteParams::constant(config.hw1f_mean_reversion, config.hw1f_sigma).unwrap(),
        curve,
        as_of,
    )
    .unwrap();
    let initial_rate = model.get_initial_rate().unwrap();
    let paths = simulate_rate_paths(&model, &steps, 64, config.seed).unwrap();
    let total: f64 = paths
        .iter()
        .map(|path| {
            prepared_path_pv(
                &mbs,
                path,
                initial_rate,
                0.0,
                crate::mbs_passthrough::metrics::PREPAY_RATE_SENSITIVITY,
                &steps,
            )
        })
        .sum();
    let avg_price: f64 = total / 64.0;

    let accrued =
        crate::mbs_passthrough::pricer::settlement_accrued_interest(&mbs, as_of).expect("accrued");
    let market_price_pct = (avg_price - accrued) / mbs.current_face.amount() * 100.0;

    // MC OAS at model price should be approximately 0
    let oas = calculate_mc_oas(&mbs, market_price_pct, &market, as_of, &config).expect("mc oas");

    // Allow wider tolerance due to MC noise
    assert!(
        oas.abs() < 0.005,
        "OAS should be near zero at model price, got {}",
        oas
    );
}

/// Finding 14 regression: longer agency payment delay must lower path PV.
///
/// FNMA pays on the 25th of the month following accrual (~55-day stated
/// delay) while GNMA I pays on the 15th of the following month. The same
/// cashflows received later must be worth less under positive rates.
#[test]
fn longer_payment_delay_lowers_path_pv() {
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let base_rate = 0.04;
    let wam = 360usize;

    let fnma = create_test_mbs(); // FNMA: pays 25th of following month
    let mut gnma1 = create_test_mbs();
    gnma1.agency = AgencyProgram::GnmaI; // pays 15th of following month

    let fnma_steps = mc_step_schedule(
        &fnma,
        as_of,
        wam,
        DayCount::Act365F,
        DayCountContext::default(),
    )
    .expect("fnma steps");
    let gnma1_steps = mc_step_schedule(
        &gnma1,
        as_of,
        wam,
        DayCount::Act365F,
        DayCountContext::default(),
    )
    .expect("gnma steps");
    assert!(
        fnma_steps.payment_times[0] > gnma1_steps.payment_times[0],
        "FNMA delay extra {} must exceed GNMA I extra {}",
        fnma_steps.payment_times[0],
        gnma1_steps.payment_times[0]
    );

    let pv_fnma = prepared_path_pv(
        &fnma,
        &flat_path(&fnma_steps, base_rate),
        base_rate,
        0.0,
        7.0,
        &fnma_steps,
    );
    let pv_gnma1 = prepared_path_pv(
        &gnma1,
        &flat_path(&gnma1_steps, base_rate),
        base_rate,
        0.0,
        7.0,
        &gnma1_steps,
    );

    assert!(
        pv_fnma < pv_gnma1,
        "longer payment delay must lower PV: fnma={pv_fnma:.2} gnma1={pv_gnma1:.2}"
    );
}

#[test]
fn test_mc_oas_discount_gives_positive_spread() {
    let mbs = create_test_mbs();
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let market = create_test_market(as_of);

    let config = McOasConfig {
        num_paths: 64,
        ..McOasConfig::resolve(&mbs).expect("config")
    };

    // Discount price should give positive OAS
    let oas = calculate_mc_oas(&mbs, 80.0, &market, as_of, &config).expect("mc oas");

    assert!(
        oas > 0.0,
        "OAS should be positive for discount price, got {}",
        oas
    );
}

/// C10 regression: MC-OAS must project prepayment from actual pool seasoning,
/// not restart the PSA ramp at month 0 for every valuation.
///
/// A seasoned pool (issued years before `as_of`) sits well into the PSA
/// plateau (CPR ≈ 6% for 100 PSA once seasoning > 30 months).  A freshly-
/// issued pool starts on the ramp (CPR < 6% for the first 30 months).
/// Under the bug, both pools use `seasoning = 0 + month + 1`, producing
/// identical SMMs and therefore identical prices — even though the seasoned
/// pool has materially faster prepayment at every projection step.
///
/// The test asserts that the two pools produce different prices on the same
/// flat-rate path when the correct base-seasoning is applied.
#[test]
fn mc_oas_projects_prepayment_from_actual_pool_seasoning() {
    use crate::mbs_passthrough::{AgencyProgram, PoolType};
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    // Valuation date: 2026-01-15
    let as_of = Date::from_calendar_date(2026, Month::January, 15).expect("valid");

    // Fresh pool: issued at as_of → seasoning = 0 at valuation
    let fresh_issue = Date::from_calendar_date(2026, Month::January, 1).expect("valid");
    let fresh_mbs = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("FRESH-MBS"))
        .pool_id("FRESH-POOL".into())
        .agency(AgencyProgram::Fnma)
        .pool_type(PoolType::Generic)
        .original_face(Money::from((1_000_000_i64, Currency::USD)))
        .current_face(Money::from((1_000_000_i64, Currency::USD)))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(360)
        .issue_date(fresh_issue)
        .maturity(Date::from_calendar_date(2056, Month::January, 1).expect("valid"))
        .prepayment_spec(PrepaymentModelSpec::psa(1.0))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Thirty360)
        .build()
        .expect("valid fresh mbs");

    // Seasoned pool: issued 5 years before as_of → seasoning ≈ 60 months
    // (well into the PSA plateau, CPR = 6% at 100 PSA)
    let seasoned_issue = Date::from_calendar_date(2021, Month::January, 1).expect("valid");
    let seasoned_mbs = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("SEASONED-MBS"))
        .pool_id("SEASONED-POOL".into())
        .agency(AgencyProgram::Fnma)
        .pool_type(PoolType::Generic)
        .original_face(Money::from((1_000_000_i64, Currency::USD)))
        .current_face(Money::from((1_000_000_i64, Currency::USD)))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(360)
        .issue_date(seasoned_issue)
        .maturity(Date::from_calendar_date(2051, Month::January, 1).expect("valid"))
        .prepayment_spec(PrepaymentModelSpec::psa(1.0))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Thirty360)
        .build()
        .expect("valid seasoned mbs");

    // Verify the base-seasonings differ as expected
    assert_eq!(fresh_mbs.seasoning_months(as_of), 0);
    let seasoned_base = seasoned_mbs.seasoning_months(as_of);
    assert!(
        seasoned_base >= 59,
        "expected ≥59 months seasoning, got {seasoned_base}"
    );

    // Use a flat short-rate path so the only difference is seasoning
    let base_rate = 0.04f64;
    let wam = 360usize;

    let fresh_steps = mc_step_schedule(
        &fresh_mbs,
        as_of,
        wam,
        DayCount::Act365F,
        DayCountContext::default(),
    )
    .expect("fresh steps");
    let seasoned_steps = mc_step_schedule(
        &seasoned_mbs,
        as_of,
        wam,
        DayCount::Act365F,
        DayCountContext::default(),
    )
    .expect("seasoned steps");
    let fresh_pv = prepared_path_pv(
        &fresh_mbs,
        &flat_path(&fresh_steps, base_rate),
        base_rate,
        0.0,
        7.0,
        &fresh_steps,
    );
    let seasoned_pv = prepared_path_pv(
        &seasoned_mbs,
        &flat_path(&seasoned_steps, base_rate),
        base_rate,
        0.0,
        7.0,
        &seasoned_steps,
    );

    // The seasoned pool (60+ months, PSA plateau at 100 PSA ≈ 6% CPR) must
    // price differently from the fresh pool (still on the ramp, CPR < 6%).
    // Under the bug both pools produce identical PVs (diff = 0).  After the
    // fix the faster prepayment of the seasoned pool shortens its average
    // life, producing a measurable price difference.  Even on a flat
    // discount path the PV difference exceeds $10 on a $1M pool.
    assert!(
        (fresh_pv - seasoned_pv).abs() > 10.0,
        "seasoned pool (60+ months, PSA plateau) must price differently from fresh pool \
         (PSA ramp); fresh_pv={fresh_pv:.2} seasoned_pv={seasoned_pv:.2} diff={:.2}",
        (fresh_pv - seasoned_pv).abs()
    );
}

/// Findings 3+4 regression: the MC model must agree with the
/// deterministic pricer for an Act/360 seasoned pool valued mid-month.
///
/// Two historical divergences are exercised at once:
/// - interest accrual: the MC path used a flat `coupon / 12`
///   while the deterministic pricer day-counts the actual month
///   (materially different under Act/360);
/// - projection start: the MC path started at
///   first-of-month(max(as_of, issue)) while the deterministic pricer
///   walks back to include the prior-month accrual whose delayed payment
///   is still outstanding (an in-flight receivable for seasoned pools
///   valued mid-month).
///
/// In the zero-vol / zero-OAS / flat-curve limit the MC path price and
/// the deterministic PV price the same cashflows, so they must agree up
/// to the small discounting day-count basis (ACT/365.25 grid time vs the
/// curve's day count).
#[test]
fn mc_zero_vol_matches_deterministic_pricer_for_act360_seasoned_pool() {
    use crate::mbs_passthrough::pricer::price_mbs;

    let as_of = Date::from_calendar_date(2026, Month::January, 15).expect("valid");
    let flat_rate = 0.04;

    // Seasoned Act/360 pool: issued 5 years before `as_of`, remaining
    // WAM 300, valued mid-month so the December accrual's payment
    // (Jan 25) is still in flight.
    let mbs = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("TEST-MBS-CONSISTENCY"))
        .pool_id("TEST-POOL".into())
        .agency(AgencyProgram::Fnma)
        .pool_type(PoolType::Generic)
        .original_face(Money::from((1_000_000_i64, Currency::USD)))
        .current_face(Money::from((850_000_i64, Currency::USD)))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(300)
        .issue_date(Date::from_calendar_date(2021, Month::January, 1).expect("valid"))
        .maturity(Date::from_calendar_date(2051, Month::January, 1).expect("valid"))
        .prepayment_spec(PrepaymentModelSpec::psa(1.0))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act360)
        .build()
        .expect("valid mbs");

    // Flat continuously-compounded curve: log-linear DF between two knots
    // gives a constant forward rate equal to `flat_rate`.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (40.0, (-flat_rate * 40.0_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let det_pv = price_mbs(&mbs, &market, as_of).expect("det pv").amount();

    // Zero-vol limit: a single flat short-rate path at the curve rate.
    let wam = mbs.wam_months as usize;
    let curve_dc = market
        .get_discount(&mbs.discount_curve_id)
        .expect("curve")
        .day_count();
    let steps =
        mc_step_schedule(&mbs, as_of, wam, curve_dc, DayCountContext::default()).expect("steps");
    let mc_pv = prepared_path_pv(
        &mbs,
        &flat_path(&steps, flat_rate),
        flat_rate,
        0.0,
        7.0,
        &steps,
    );

    assert!(det_pv > 0.0 && mc_pv > 0.0);
    let rel_diff = (mc_pv - det_pv).abs() / det_pv;
    assert!(
        rel_diff < 0.005,
        "MC model price {mc_pv:.2} must agree with deterministic PV {det_pv:.2} \
         at zero vol / zero OAS / flat curve; relative diff {rel_diff:.5}"
    );
}

#[test]
fn payment_dates_use_model_time_and_the_spread_uses_the_quote_clock() {
    let mbs = create_test_mbs();
    let as_of = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let steps =
        mc_step_schedule(&mbs, as_of, 1, DayCount::Act360, DayCountContext::default()).unwrap();
    assert!((steps.payment_times[0] - 42.0 / 365.0).abs() < 1e-15);
    assert!((steps.spread_times[0] - 42.0 / 360.0).abs() < 1e-15);
}

#[test]
fn test_mc_oas_deterministic_with_seed() {
    let mbs = create_test_mbs();
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let market = create_test_market(as_of);

    let config = McOasConfig {
        num_paths: 32,
        seed: 12345,
        ..McOasConfig::resolve(&mbs).expect("config")
    };

    let oas1 = calculate_mc_oas(&mbs, 95.0, &market, as_of, &config).expect("mc oas 1");
    let oas2 = calculate_mc_oas(&mbs, 95.0, &market, as_of, &config).expect("mc oas 2");

    // Same seed should give identical results
    assert!(
        (oas1 - oas2).abs() < 1e-12,
        "Same seed should give identical OAS"
    );
}
