#[path = "../../../../tests/revolving_credit/capture.rs"]
mod capture;
use super::*;
use capture::captured;

use crate::revolving_credit::{
    CreditSpreadProcessSpec, DrawRepaySpec, McConfig, RevolvingCredit, RevolvingCreditFees,
    StochasticUtilizationSpec, UtilizationProcess,
};
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::dates::DayCount;

use finstack_quant_core::market_data::context::MarketContext;

use finstack_quant_core::market_data::term_structures::DiscountCurve;

use finstack_quant_core::money::Money;

use finstack_quant_core::{currency::Currency, dates::Tenor};
use time::Month;

/// Item 6 verification: the contractual leg (survival-weighted no-default
/// cashflows) plus the recovery leg must NOT double-count LGD on
/// principal.
///
/// The audit flagged a suspected double-count (PV overstated ≈ R·drawn·PD).
/// This test pins the exact decomposition: for a zero-coupon facility
/// (principal only) with flat DF = 1, flat hazard, and recovery R, the
/// correct risky PV of principal is `D·SP + R·D·(1-SP)` — full repayment
/// if the borrower survives, recovery if it defaults. The priced PV must
/// equal that exactly, NOT the double-counted `D·SP + 2·R·D·(1-SP)`.
///
/// Conclusion (recorded as a regression guard): the current implementation
/// is correct — the survival-weighted contractual leg represents the
/// no-default state and the recovery leg adds the disjoint default-state
/// value, exactly as a risky-cashflow decomposition should.
#[test]
fn recovery_leg_does_not_double_count_lgd_on_principal() {
    use crate::revolving_credit::RevolvingCreditFees;
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");

    let facility = RevolvingCredit::builder()
        .id("RC-RECOVERY-NODBL".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(start)
        .maturity(end)
        // Zero coupon isolates the principal leg.
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("USD-HZ".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility");

    // Flat DF = 1 everywhere → arithmetic is exact (no discounting noise).
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    // Flat hazard 20% → SP(1y) = exp(-0.2).
    let hz = HazardCurve::builder("USD-HZ")
        .base_date(start)
        .knots([(1.0, 0.20), (5.0, 0.20)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hz)
        .expect("insert market curve");

    let pv = RevolvingCreditPricer::price(&facility, &market, start)
        .expect("price")
        .amount();

    // USD, 20% hazard over one year at 40% recovery.
    let correct = 891_238.451_846_789_1;
    let double_counted = 963_746.150_615_596_4;
    assert!(
        (pv - correct).abs() < 1.0,
        "risky PV {pv} should equal D·SP + R·D·(1-SP) = {correct}, not the \
         double-counted {double_counted}"
    );
    assert!(
        (pv - double_counted).abs() > 1.0,
        "risky PV {pv} must NOT equal the double-counted value {double_counted}"
    );
}

/// M2.10: survival weighting must be conditioned on survival to `as_of`.
///
/// A seasoned zero-coupon facility (flat DF = 1, flat hazard λ = 20%)
/// priced one year into a two-year life must be worth
/// `D·SP(as_of→T) + R·D·(1−SP(as_of→T))` with `SP(as_of→T) = e^{-0.2}`,
/// NOT the unconditional `D·SP(0→T)/1 + …` which understates PV by the
/// factor S(0→as_of) = e^{-0.2}.
#[test]
fn seasoned_facility_survival_is_conditioned_on_as_of() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let start = Date::from_calendar_date(2024, Month::January, 1).expect("date");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");

    let facility = RevolvingCredit::builder()
        .id("RC-SEASONED".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(start)
        .maturity(end)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("USD-HZ".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility");

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let hz = HazardCurve::builder("USD-HZ")
        .base_date(start)
        .knots([(1.0, 0.20), (5.0, 0.20)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hz)
        .expect("insert market curve");

    let pv = RevolvingCreditPricer::price(&facility, &market, as_of)
        .expect("price")
        .amount();

    // The remaining year carries 20% hazard. The two-year control
    // uses the extra year's survival factor on both legs.
    let correct = 891_238.451_846_789_1;
    let unconditional = 729_684.328_852_576_3;
    assert!(
        (pv - correct).abs() < 1.0,
        "seasoned PV {pv} should equal conditional value {correct} \
         (unconditional would be {unconditional})"
    );
    assert!(
        (pv - unconditional).abs() > 1.0,
        "seasoned PV {pv} must NOT equal the unconditional value {unconditional}"
    );
}

#[test]
fn test_compute_dynamic_survival() {
    let spreads = vec![0.01, 0.02, 0.015, 0.018];
    let times = vec![0.0, 0.25, 0.5, 0.75];
    let recovery = 0.4;
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let cashflow_dates = vec![
        start,
        Date::from_calendar_date(2025, Month::April, 1).expect("valid date"),
        Date::from_calendar_date(2025, Month::July, 1).expect("valid date"),
        Date::from_calendar_date(2025, Month::October, 1).expect("valid date"),
    ];

    let survivals = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
        &spreads,
        &times,
        &cashflow_dates,
        recovery,
        start,
        DayCount::Act365F,
    )
    .expect("should succeed");

    assert_eq!(survivals.len(), 4);
    // Survival at t=0 should be 1.0
    assert!((survivals[0] - 1.0).abs() < 1e-10);
    // Survival should generally decrease over time (with positive spreads)
    // All survivals should be in (0, 1]
    for &s in &survivals {
        assert!(s > 0.0 && s <= 1.0);
    }
}

#[test]
fn spread_conversion_retains_small_losses_and_rejects_full_recovery() {
    let survival = |recovery| {
        RevolvingCreditPricer::compute_dynamic_survival_at_dates(
            &[1.192_092_895_507_812_5e-9; 2],
            &[0., 1.],
            &[time::macros::date!(2026 - 01 - 01)],
            recovery,
            time::macros::date!(2025 - 01 - 01),
            DayCount::Act365F,
        )
    };
    // Exact loss fraction 2^-24, flat 2% intensity for one year.
    // Independent Decimal exponential of -0.02.
    let actual = survival(0.999_999_940_395_355_2).unwrap();
    assert!((actual[0] - 0.980_198_673_306_755_3).abs() < 1e-15);
    assert!(matches!(
        survival(1.0),
        Err(finstack_quant_core::Error::Validation(reason)) if reason.contains("recovery_rate")
    ));
}

#[test]
fn dynamic_survival_uses_trapezoidal_hazard_integration() {
    // A rising spread path distinguishes trapezoidal integration from the
    // left-Riemann sum (which would understate cumulative hazard and
    // overstate survival). Pin the exact trapezoid value.
    let day_count = DayCount::Act365F;
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    // July 1 after 181 days, then December 31 close.
    let times = vec![0.0, 0.495_890_410_958_904_1, 1.0];
    let spreads = vec![0.01, 0.03, 0.05];
    let recovery = 0.0; // hazard = spread

    let survivals = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
        &spreads,
        &times,
        &[end],
        recovery,
        start,
        day_count,
    )
    .expect("should succeed");

    // Survival under average hazards 2% for 181 days and 4% for 184.
    let expected = 0.970_365_774_179_742_3;
    assert!(
        (survivals[0] - expected).abs() < 1e-12,
        "trapezoidal survival mismatch: got {}, expected {expected}",
        survivals[0]
    );
    let err = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
        &spreads,
        &times,
        &[time::macros::date!(2026 - 01 - 02)],
        recovery,
        start,
        day_count,
    )
    .expect_err("a delayed payment must have spread coverage");
    assert!(err.to_string().contains("spread path does not cover"));
}

#[test]
fn test_day_count_consistency() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    let dc_act360 = DayCount::Act360;

    // Create time points using Act360 (approx 1.0139 for 1 year)
    let time_points = vec![0.0, 1.013_888_888_888_888_8];

    // Spread path: 100bps constant
    let spreads = vec![0.01, 0.01];
    let recovery = 0.0; // Simple hazard = spread

    // We want to look up survival at 'end' date
    let cashflow_dates = vec![end];

    // 1. Correct: Pass Act360
    let survivals_correct = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
        &spreads,
        &time_points,
        &cashflow_dates,
        recovery,
        start,
        dc_act360,
    )
    .expect("should succeed");

    // Survival over 365 Act/360 days at 100 bp.
    let expected = 0.989_912_336_376_463_7;
    assert!(
        (survivals_correct[0] - expected).abs() < 1e-10,
        "Correct day count should yield exact match. Got {}, expected {}",
        survivals_correct[0],
        expected
    );

    // 2. Incorrect: Pass Act365F (simulating the bug)
    let survivals_mismatch = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
        &spreads,
        &time_points,
        &cashflow_dates,
        recovery,
        start,
        DayCount::Act365F,
    )
    .expect("should succeed");

    assert!(
        (survivals_mismatch[0] - survivals_correct[0]).abs() > 1e-5,
        "Mismatching day counts should yield different results"
    );
}

#[test]
fn captured_distribution_keeps_full_run_estimator() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let facility = RevolvingCredit::builder()
        .id("RC-UNIFIED-PATHS".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((400_000_i64, Currency::USD)))
        .issue_date(start)
        .maturity(end)
        .rate(RateSpec::Fixed { rate: rust_decimal::Decimal::new(5, 2) })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 0.75,
                    sigma: 0.05,
                    spread_sensitivity: 0.0,
                },
                mc_config: Some(McConfig {
                    credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
                    interest_rate_process: None,
                    correlation_matrix: None,
                    util_credit_corr: None,
                }),
            },
        )))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(8)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
        .build()
        .expect("facility should build");

    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.970_445_533_548_508_2),
            (5.0, 0.860_707_976_425_057_8),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve should build");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let (details, paths) = captured(&facility, &market, start);
    assert_eq!(details.pv.num_paths, 8);
    assert_eq!(paths.paths.len(), 8);
    assert!(details.pv.std_dev.is_some());
    let summary = paths.distribution.expect("captured distribution");
    assert!(summary.min <= summary.median && summary.median <= summary.max);
    let plain = RevolvingCreditPricer::price_monte_carlo(&facility, &market, start)
        .expect("ordinary price");
    assert_eq!(plain.pv.mean, details.pv.mean);
    assert_eq!(plain.pv.stderr, details.pv.stderr);
    assert_eq!(
        plain.draw_spread_attribution.mean,
        details.draw_spread_attribution.mean
    );
    assert_eq!(
        plain.draw_spread_attribution.stderr,
        details.draw_spread_attribution.stderr
    );
}

/// Explicit adverse selection (`util_credit_corr > 0`) lowers lender PV relative
/// to zero correlation under common random numbers, while `mc_config: None`
/// with a hazard curve uses Frozen Hazard (Record 11 §5) without synthesizing
/// unauthored spread volatility or correlation.
#[test]
fn explicit_adverse_selection_prices_below_zero_corr_and_none_uses_frozen_hazard() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let end = Date::from_calendar_date(2027, Month::January, 1).expect("date");

    // All facilities share one id and seed scenario for common random numbers.
    let make_facility = |mc_config: Option<McConfig>| {
        RevolvingCredit::builder()
            .id("RC-ADVSEL".into())
            .commitment(Money::from((10_000_000_i64, Currency::USD)))
            .drawn(Money::from((5_000_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: rust_decimal::Decimal::new(6, 2) })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.6,
                        kappa: 0.5,
                        sigma: 0.25,
                        spread_sensitivity: 0.0,
                    },
                    mc_config,
                },
            )))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(256)
                    .with_mc_antithetic(true)
                    .with_mc_seed_scenario("base"),
            )
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("BORROWER-HZ".into())
            .recovery_rate(0.4)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
            .build()
            .expect("facility")
    };

    let positive_corr_config = McConfig {
        correlation_matrix: None,
        credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: "BORROWER-HZ".into(),
            kappa: 0.1,
            implied_vol: 0.30,
            tenor_years: None,
        },
        interest_rate_process: None,
        util_credit_corr: Some(0.50),
    };
    let zero_corr_config = McConfig {
        correlation_matrix: None,
        credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: "BORROWER-HZ".into(),
            kappa: 0.1,
            implied_vol: 0.30,
            tenor_years: None,
        },
        interest_rate_process: None,
        util_credit_corr: Some(0.0),
    };

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.970_445_533_548_508_2),
            (5.0, 0.860_707_976_425_057_8),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    // Risky borrower: flat 5% hazard.
    let hz = HazardCurve::builder("BORROWER-HZ")
        .base_date(start)
        .recovery_rate(0.4)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.05), (5.0, 0.05)])
        .build()
        .expect("hazard");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hz)
        .expect("insert market curve");

    let pv_pos_corr = RevolvingCreditPricer::price_monte_carlo(
        &make_facility(Some(positive_corr_config)),
        &market,
        start,
    )
    .expect("positive-corr pricing")
    .pv
    .mean
    .amount();
    let pv_zero_corr = RevolvingCreditPricer::price_monte_carlo(
        &make_facility(Some(zero_corr_config)),
        &market,
        start,
    )
    .expect("zero-corr pricing")
    .pv
    .mean
    .amount();
    let frozen_res = RevolvingCreditPricer::price_monte_carlo(&make_facility(None), &market, start)
        .expect("frozen-hazard pricing");

    // Adverse selection increases expected drawn exposure at default, so
    // the lender's PV must be strictly lower under positive correlation.
    assert!(
        pv_pos_corr < pv_zero_corr,
        "positive util_credit_corr must embed adverse selection and price BELOW \
         zero-correlation config: pos = {pv_pos_corr}, zero = {pv_zero_corr}"
    );
    // Under Frozen Hazard (`mc_config: None` + `credit_curve_id`), spreads are
    // not simulated so draw spread attribution is identically zero.
    assert_eq!(frozen_res.draw_spread_attribution.mean.amount(), 0.0);
    assert!(frozen_res.pv.mean.amount().is_finite());
}

fn seed_test_facility(
    model_config: finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
) -> finstack_quant_core::Result<RevolvingCredit> {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");
    RevolvingCredit::builder()
        .id("RC-SEED-LABEL".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((400_000_i64, Currency::USD)))
        .issue_date(start)
        .maturity(end)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 0.75,
                    sigma: 0.25,
                    spread_sensitivity: 0.0,
                },
                mc_config: Some(McConfig {
                    credit_spread_process: CreditSpreadProcessSpec::Constant(0.02),
                    interest_rate_process: None,
                    correlation_matrix: None,
                    util_credit_corr: None,
                }),
            },
        )))
        .instrument_pricing_overrides(model_config)
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
}

fn seed_test_market() -> MarketContext {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(start)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (5.0, 0.860_707_976_425_057_8)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve")
}

/// The revolver seeds from `model_config.mc_seed_scenario` through
/// `derive_seed(facility_id, label)` instead of the former fixed seed 42.
/// Reference: the same estimator run with the former fixed seed (42) must
/// agree within four combined standard errors, and a different label must
/// select different random streams.
#[test]
fn revolver_seed_comes_from_model_config_scenario() {
    use crate::revolving_credit::RevolvingCreditMcRun;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let market = seed_test_market();
    let overrides = InstrumentPricingOverrides::default()
        .with_mc_paths(2_000)
        .with_mc_antithetic(false)
        .with_mc_seed_scenario("base");
    let base_facility = seed_test_facility(overrides.clone()).expect("facility");
    let alt_facility =
        seed_test_facility(overrides.with_mc_seed_scenario("alt")).expect("relabelled facility");

    let base = RevolvingCreditPricer::price_monte_carlo(&base_facility, &market, start)
        .expect("base")
        .pv;
    let alt = RevolvingCreditPricer::price_monte_carlo(&alt_facility, &market, start)
        .expect("relabelled")
        .pv;
    assert_ne!(
        base.mean.amount().to_bits(),
        alt.mean.amount().to_bits(),
        "mc_seed_scenario must select the random streams"
    );

    let fixed_seed = RevolvingCreditPricer::price_monte_carlo_with_run(
        &base_facility,
        &market,
        start,
        &RevolvingCreditMcRun {
            num_paths: 2_000,
            seed: 42,
            antithetic: false,
        },
    )
    .expect("fixed seed")
    .pv;
    assert_eq!(base.num_paths, 2_000);
    let tol = 4.0
        * base
            .stderr
            .expect("standard error")
            .hypot(fixed_seed.stderr.expect("standard error"));
    assert!(
        tol > 0.0,
        "the utilization process must be stochastic for this reference"
    );
    assert!(
        (base.mean.amount() - fixed_seed.mean.amount()).abs() <= tol,
        "derived-seed PV {} vs fixed-seed PV {} exceeds 4 standard errors {tol}",
        base.mean.amount(),
        fixed_seed.mean.amount()
    );
}

/// `mc_paths` counts independent estimators: an antithetic run simulates
/// two mirrored paths per estimator and reports the estimator count.
#[test]
fn revolver_mc_paths_counts_independent_estimators() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let mut facility = seed_test_facility(
        InstrumentPricingOverrides::default()
            .with_mc_paths(16)
            .with_mc_antithetic(true)
            .with_mc_seed_scenario("base"),
    )
    .expect("facility");
    // Constant spread + fixed rate + zero fees is affine in utilization, so
    // exact antithetic pairs have zero true variance and sub-ULP roundoff
    // trips Estimate::validate()'s point-interval rejection. Use a CIR spread
    // so this path-labeling test has genuine cross-pair dispersion.
    if let DrawRepaySpec::Stochastic(spec) = &mut facility.draw_repay_spec {
        spec.mc_config = Some(McConfig {
            credit_spread_process: CreditSpreadProcessSpec::Cir {
                kappa: 0.5,
                theta: 0.02,
                sigma: 0.05,
                initial: 0.02,
            },
            interest_rate_process: None,
            correlation_matrix: None,
            util_credit_corr: None,
        });
    }
    let (details, paths) = captured(&facility, &seed_test_market(), start);
    assert_eq!(paths.paths.len(), 32);
    assert_eq!(details.pv.num_paths, 16);
    assert_eq!(details.pv.num_simulated_paths, 32);
    for (id, path) in paths.paths.iter().enumerate() {
        assert_eq!(path.path_id, id);
        assert_eq!(path.partner, Some(id ^ 1));
        assert_eq!(path.group, id / 2);
        assert_eq!(path.antithetic, Some(id % 2 == 1));
    }
}

#[test]
fn forward_start_stochastic_revolver_with_credit_curve_is_continuous_at_issue_date() {
    use crate::loan_terms::UpfrontFee;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let issue_date = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::July, 1).expect("date");
    let fee_amount = 100_000.0;

    let make_facility = |upfront_fee| {
        let mut facility = seed_test_facility(
            InstrumentPricingOverrides::default()
                .with_mc_paths(8)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .expect("facility");
        facility.issue_date = issue_date;
        facility.maturity = maturity;
        facility.credit_curve_id = Some("CORP-HZD".into());
        facility.fees.upfront_fee = upfront_fee;
        if let DrawRepaySpec::Stochastic(spec) = &mut facility.draw_repay_spec {
            spec.mc_config = Some(McConfig {
                credit_spread_process: CreditSpreadProcessSpec::Cir {
                    kappa: 0.5,
                    theta: 0.02,
                    sigma: 0.05,
                    initial: 0.02,
                },
                interest_rate_process: None,
                correlation_matrix: None,
                util_credit_corr: None,
            });
        }
        facility
    };

    let flat_disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let hazard = HazardCurve::builder("CORP-HZD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.25), (5.0, 0.25)])
        .recovery_rate(0.4)
        .build()
        .expect("hazard");
    let market = MarketContext::new()
        .insert(flat_disc)
        .expect("insert disc")
        .insert(hazard)
        .expect("insert hazard");

    let base_pv = RevolvingCreditPricer::price(&make_facility(None), &market, as_of)
        .expect("base pv")
        .amount();
    let fee_pv = RevolvingCreditPricer::price(
        &make_facility(Some(UpfrontFee::Amount(Money::from((
            100_000_i64,
            Currency::USD,
        ))))),
        &market,
        as_of,
    )
    .expect("fee pv")
    .amount();

    // Pathwise stochastic runs condition every leg (cashflows, default leg, draw
    // option cost, and upfront fee) on survival to issue_date, so S(as_of->issue) = 1.0.
    // With flat DF = 1.0, a $100,000 upfront fee paid on issue_date adds exactly $100,000.
    let expected_delta = fee_amount;
    assert!(
        (fee_pv - base_pv - expected_delta).abs() < 1e-6,
        "upfront fee delta {} must match undiscounted-for-pre-issue-default {} (hazard curve must not apply solely to upfront fee)",
        fee_pv - base_pv,
        expected_delta
    );
}

#[test]
fn forward_start_deterministic_revolver_applies_pre_issue_survival_with_curve_context() {
    use crate::loan_terms::UpfrontFee;
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let issue_date = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::July, 1).expect("date");

    let make_facility = |upfront_fee| {
        RevolvingCredit::builder()
            .id("RC-FWD-DET".into())
            .commitment(Money::from((10_000_000_i64, Currency::USD)))
            .drawn(Money::from((5_000_000_i64, Currency::USD)))
            .issue_date(issue_date)
            .maturity(maturity)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees {
                upfront_fee,
                ..RevolvingCreditFees::default()
            })
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("CORP-HZD".into())
            .recovery_rate(0.4)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("facility")
    };

    let flat_disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let hazard = HazardCurve::builder("CORP-HZD")
        .base_date(Date::from_calendar_date(2024, Month::January, 1).expect("date"))
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.25), (5.0, 0.25)])
        .recovery_rate(0.4)
        .build()
        .expect("hazard");
    let market = MarketContext::new()
        .insert(flat_disc)
        .expect("insert disc")
        .insert(hazard)
        .expect("insert hazard");

    let base_pv = RevolvingCreditPricer::price(&make_facility(None), &market, as_of)
        .expect("base pv")
        .amount();
    let fee_pv = RevolvingCreditPricer::price(
        &make_facility(Some(UpfrontFee::Amount(Money::from((
            100_000_i64,
            Currency::USD,
        ))))),
        &market,
        as_of,
    )
    .expect("fee pv")
    .amount();

    // Offline value: 100_000 * exp(-0.25 * 181 / 365) (181 Act/365F days, flat DF = 1.0).
    let expected_delta = 88_340.404_340_171_23;
    assert!(
        (fee_pv - base_pv - expected_delta).abs() < 1e-6,
        "deterministic upfront fee delta {} != expected {}",
        fee_pv - base_pv,
        expected_delta
    );
}

#[test]
fn forward_start_deterministic_revolver_applies_pre_issue_survival_on_bus252_curve() {
    use crate::loan_terms::UpfrontFee;
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let issue_date = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::July, 1).expect("date");

    let make_facility = |upfront_fee| {
        RevolvingCredit::builder()
            .id("RC-FWD-BUS252".into())
            .commitment(Money::from((10_000_000_i64, Currency::USD)))
            .drawn(Money::from((5_000_000_i64, Currency::USD)))
            .issue_date(issue_date)
            .maturity(maturity)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees {
                upfront_fee,
                ..RevolvingCreditFees::default()
            })
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("CORP-HZD".into())
            .recovery_rate(0.4)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("facility")
    };

    let flat_disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let hazard = HazardCurve::builder("CORP-HZD")
        .base_date(Date::from_calendar_date(2024, Month::January, 1).expect("date"))
        .day_count(DayCount::Bus252)
        .calendar_id("weekends_only")
        .knots([(1.0, 0.25), (5.0, 0.25)])
        .recovery_rate(0.4)
        .build()
        .expect("hazard");
    let market = MarketContext::new()
        .insert(flat_disc)
        .expect("insert disc")
        .insert(hazard)
        .expect("insert hazard");

    let base_pv = RevolvingCreditPricer::price(&make_facility(None), &market, as_of)
        .expect("base pv")
        .amount();
    let fee_pv = RevolvingCreditPricer::price(
        &make_facility(Some(UpfrontFee::Amount(Money::from((
            100_000_i64,
            Currency::USD,
        ))))),
        &market,
        as_of,
    )
    .expect("fee pv")
    .amount();

    // Offline value: 100_000 * exp(-0.25 * 129 / 252) (129 weekdays, weekends_only, flat DF = 1.0).
    let expected_delta = 87_987.432_828_401_7;
    assert!(
        (fee_pv - base_pv - expected_delta).abs() < 1e-6,
        "Bus/252 deterministic upfront fee delta {} != expected {}",
        fee_pv - base_pv,
        expected_delta
    );
}
