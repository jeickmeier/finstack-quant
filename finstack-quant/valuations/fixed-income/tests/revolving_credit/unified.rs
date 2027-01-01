//! Revolving-credit pricing, path validation, and reproducible draws.

use super::captured;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, Pricer, PricerKey};
use finstack_quant_valuations_fixed_income::revolving_credit::cashflow_engine::ThreeFactorPathData;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    CreditSpreadProcessSpec, DrawRepaySpec, McConfig, RevolvingCredit, RevolvingCreditFees,
    RevolvingCreditPricer, StochasticUtilizationSpec, UtilizationProcess,
};
use time::Month;

#[test]
fn test_unified_pricer_key() {
    let pricer = RevolvingCreditPricer::new(ModelKey::Discounting);
    assert_eq!(
        pricer.key(),
        PricerKey::new(InstrumentType::RevolvingCredit, ModelKey::Discounting)
    );
}

#[test]
fn b3_forward_start_recovery_and_upfront_fee_condition_on_issue_date() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_fixed_income::loan_terms::UpfrontFee;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid as_of");
    let issue = Date::from_calendar_date(2026, Month::January, 1).expect("valid issue");
    let maturity = Date::from_calendar_date(2028, Month::January, 1).expect("valid maturity");

    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.970_445_533_548_508_2),
            (4.0, 0.886_920_436_717_157_5),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");

    let hazard = HazardCurve::builder("ACME-HZD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.5, 0.05), (5.0, 0.05)])
        .recovery_rate(0.40)
        .build()
        .expect("hazard");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("disc")
        .insert(hazard)
        .expect("hazard");

    let make_det = |upfront: Option<UpfrontFee>| {
        let fees = RevolvingCreditFees {
            upfront_fee: upfront,
            ..Default::default()
        };
        RevolvingCredit::builder()
            .id("RC-FWD-DET".into())
            .commitment(Money::from((10_000_000_i64, Currency::USD)))
            .drawn(Money::from((5_000_000_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(fees)
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("ACME-HZD".into())
            .recovery_rate(0.4)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("det facility")
    };

    let fee_amount = Money::from((100_000_i64, Currency::USD));
    let pv_no_fee = make_det(None).value(&market, as_of).expect("pv no fee");
    let pv_with_fee = make_det(Some(UpfrontFee::Amount(fee_amount)))
        .value(&market, as_of)
        .expect("pv with fee");

    // Offline 50-digit Decimal exact continuous recovery (Record 11 §8) and
    // eight quarterly Act/360 coupons on $5m. The initial $5m draw and $100k
    // upfront fee settle one year forward; 2028-01-01 (Sat) rolls to 2028-01-03
    // with 2 days of post-maturity pending principal recovery.
    assert!(
        (pv_no_fee.amount() - (-85_005.773_646_772_1)).abs() < 5e-7,
        "{pv_no_fee}"
    );
    assert!(
        (pv_with_fee.amount() - 7_305.860_991_891_481).abs() < 5e-7,
        "{pv_with_fee}"
    );

    // Stochastic forward-start must price cleanly without grid/range errors.
    let stoch = RevolvingCredit::builder()
        .id("RC-FWD-STOCH".into())
        .commitment(Money::from((10_000_000_i64, Currency::USD)))
        .drawn(Money::from((5_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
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
                    kappa: 1.0,
                    sigma: 0.1,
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
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(32)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("stoch facility");

    let pv_stoch = stoch.value(&market, as_of).expect("stoch forward-start PV");
    assert!(pv_stoch.amount().is_finite());
}

#[test]
fn h24_constant_spread_has_zero_diffusion_and_expected_loss_handles_mc_credit() {
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;

    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2027, Month::January, 1).expect("valid date");
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 0.941_764_533_584_248_7)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let mc_config = McConfig {
        credit_spread_process: CreditSpreadProcessSpec::Constant(0.02),
        interest_rate_process: None,
        correlation_matrix: None,
        util_credit_corr: None,
    };

    let facility = RevolvingCredit::builder()
        .id("RC-MC-EL".into())
        .commitment(Money::from((10_000_000_i64, Currency::USD)))
        .drawn(Money::from((5_000_000_i64, Currency::USD)))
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
                utilization_process:
                    UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 1.0,
                        sigma: 0.1,
                        spread_sensitivity: 0.0,
                    },
                mc_config: Some(mc_config),
            },
        )))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(64)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
        .build()
        .expect("mc el facility");

    let (_, mc_paths) = captured(&facility, &market, start);
    assert!(!mc_paths.paths.is_empty());
    for path in &mc_paths.paths {
        for s in path.states.iter().skip(2).step_by(3).copied() {
            assert!(
                (s - 0.02).abs() == 0.0,
                "constant spread must have zero diffusion across all paths/steps, got {s}"
            );
        }
    }

    assert!(facility.credit_curve_id.is_none());
    let priced = facility
        .price_with_metrics(
            &market,
            start,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("price with metrics");
    let el = *priced
        .get_measures()
        .get(&MetricId::ExpectedLoss)
        .expect("expected loss metric");
    assert!(
        el > 0.0,
        "stochastic MC credit spread must produce positive expected loss without credit_curve_id, got {el}"
    );

    // Regression: ExpectedLoss must succeed when spread_sensitivity != 0.0 and
    // preserve the exact utilization paths rather than zeroing spread_0.
    let mut linked = facility;
    if let DrawRepaySpec::Stochastic(spec) = &mut linked.draw_repay_spec {
        spec.utilization_process = UtilizationProcess::MeanReverting {
            theta: 0.5,
            kappa: 1.0,
            sigma: 0.1,
            spread_sensitivity: 0.5,
        };
    }
    let linked_priced = linked
        .price_with_metrics(
            &market,
            start,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("expected loss with spread_sensitivity != 0 must not error");
    let linked_el = *linked_priced
        .get_measures()
        .get(&MetricId::ExpectedLoss)
        .expect("linked expected loss metric");
    assert!(
        linked_el.is_finite() && linked_el > 0.0,
        "expected finite positive EL with spread_sensitivity != 0, got {linked_el}"
    );
}

/// M2.8: a deterministic draw/repay event dated on the commitment date is
/// rejected — the position at commitment is defined by `drawn`
/// and a commitment-date event double-counted principal (interest on 2X,
/// 2X terminal repayment).
#[test]
fn commitment_date_event_is_rejected() {
    use finstack_quant_valuations_fixed_income::revolving_credit::DrawRepayEvent;

    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");

    let result = RevolvingCredit::builder()
        .id("RC-COMMIT-EVENT".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((400_000_i64, Currency::USD)))
        .issue_date(start)
        .maturity(end)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
            date: start,
            amount: Money::from((400_000_i64, Currency::USD)),
            is_draw: true,
        }]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build();

    assert!(
        result.is_err(),
        "construction must reject a commitment-date event"
    );
}

/// Fewer than 2 estimators must be rejected: a single estimator has no
/// variance estimate (previously produced NaN std error downstream).
#[test]
fn single_path_mc_is_rejected() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let result = RevolvingCredit::builder()
        .id("RC-ONE-PATH".into())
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
                mc_config: None,
            },
        )))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(1)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
        .build();

    let err = result.expect_err("mc_paths = 1 must be rejected at construction");
    assert!(
        err.to_string().contains("2..=5000000"),
        "error should state the 2..=5000000 domain, got: {err}"
    );

    // Record 11 §9: > 5_000_000 and omitted mc_paths / mc_antithetic / mc_seed_scenario
    // are also rejected.
    let make_with_overrides = |ov| {
        RevolvingCredit::builder()
            .id("RC-MC-BOUNDS".into())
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
                        sigma: 0.05,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: None,
                },
            )))
            .instrument_pricing_overrides(ov)
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
    };
    type Overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    assert!(
        make_with_overrides(
            Overrides::default()
                .with_mc_paths(5_000_001)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .is_err(),
        "mc_paths > 5_000_000 must fail"
    );
    assert!(
        make_with_overrides(
            Overrides::default()
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .is_err(),
        "omitted mc_paths must fail"
    );
    assert!(
        make_with_overrides(
            Overrides::default()
                .with_mc_paths(16)
                .with_mc_seed_scenario("base"),
        )
        .is_err(),
        "omitted mc_antithetic must fail"
    );
    assert!(
        make_with_overrides(
            Overrides::default()
                .with_mc_paths(16)
                .with_mc_antithetic(false)
        )
        .is_err(),
        "omitted mc_seed_scenario must fail"
    );
}

/// Record MC 11 retains the OU drift at zero utilization volatility.
/// The spread diffusion has a separate innovation.
#[test]
fn zero_util_vol_preserves_deterministic_reversion_and_spread_diffusion() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let facility = RevolvingCredit::builder()
        .id("RC-ZEROVOL".into())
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
                    sigma: 0.0, // zero utilization vol
                    spread_sensitivity: 0.0,
                },
                mc_config: Some(McConfig {
                    // Genuinely stochastic credit spread.
                    credit_spread_process: CreditSpreadProcessSpec::Cir {
                        kappa: 0.5,
                        theta: 0.02,
                        sigma: 0.05,
                        initial: 0.02,
                    },
                    interest_rate_process: None,
                    correlation_matrix: None,
                    util_credit_corr: None,
                }),
            },
        )))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(4)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
        .build()
        .expect("facility");

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let (_, paths) = captured(&facility, &market, start);
    let path = &paths.paths[0];
    let utilization: Vec<_> = path
        .states
        .as_chunks::<3>()
        .0
        .iter()
        .map(|s| s[0])
        .collect();
    let spreads: Vec<_> = path
        .states
        .as_chunks::<3>()
        .0
        .iter()
        .map(|s| s[2])
        .collect();

    // Record 11 §3 retains weekly refined observations alongside contractual
    // quarter-ends. At the 4 open-window quarterly dates (days 0, 90, 181, 273),
    // utilization matches 60-digit Python Decimal `.5 - .1 exp(-.75 t)`. On
    // maturity 2026-01-01 (Record 11 §2 closing phase), discretionary updates
    // are suppressed so utilization holds the last pre-maturity weekly step
    // 2025-12-25 (day 358 => 0.4520790035495587).
    assert!(
        utilization.len() > 5,
        "weekly refined observations must be retained, got {}",
        utilization.len()
    );
    let quarterly_reference = [
        (
            Date::from_calendar_date(2025, Month::January, 1).expect("date"),
            0.4,
        ),
        (
            Date::from_calendar_date(2025, Month::April, 1).expect("date"),
            0.416_883_878_924_739_66,
        ),
        (
            Date::from_calendar_date(2025, Month::July, 1).expect("date"),
            0.431_058_909_589_444_1,
        ),
        (
            Date::from_calendar_date(2025, Month::October, 1).expect("date"),
            0.442_933_840_834_132_8,
        ),
        (
            Date::from_calendar_date(2026, Month::January, 1).expect("date"),
            0.452_079_003_549_558_7,
        ),
    ];
    for (qdate, expected) in quarterly_reference {
        let idx = path
            .dates
            .iter()
            .position(|&d| d == Some(qdate))
            .unwrap_or_else(|| panic!("quarterly date {qdate} missing from path.dates"));
        let level = utilization[idx];
        assert!(
            (level - expected).abs() < 1e-12,
            "{qdate}: utilization {level}, expected {expected}"
        );
    }
    // The credit spread still diffuses.
    let s0 = spreads[0];
    assert!(
        spreads.iter().any(|&s| (s - s0).abs() > 1e-6),
        "credit spread must keep stepping with zero util vol: {:?}",
        spreads
    );
}

/// `ThreeFactorPathData::validate` must reject length mismatches with an
/// error instead of letting downstream indexing panic.
#[test]
fn path_data_validation_rejects_mismatched_lengths() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let d2 = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");

    let bad = ThreeFactorPathData {
        utilization_path: vec![0.4, 0.5],
        short_rate_path: vec![0.03], // wrong length
        credit_spread_path: vec![0.01, 0.01],
        time_points: vec![0.0, 0.5],
        payment_dates: vec![start, d2],
        bank_discounts: None,
    };
    let err = bad.validate().expect_err("length mismatch must error");
    assert!(err.to_string().contains("short_rate_path"), "got: {err}");

    let non_monotone = ThreeFactorPathData {
        utilization_path: vec![0.4, 0.5],
        short_rate_path: vec![0.03, 0.03],
        credit_spread_path: vec![0.01, 0.01],
        time_points: vec![0.5, 0.0],
        payment_dates: vec![start, d2],
        bank_discounts: None,
    };
    assert!(
        non_monotone.validate().is_err(),
        "non-increasing time_points must error"
    );
}

/// Regression test for parallel MC determinism.
///
/// After parallelizing the Philox path loop with rayon, two runs with the
/// same seed must produce bit-identical PVs and per-path values regardless
/// of how many cores rayon uses to execute. This guards against any RNG
/// substream initialization regressions or accidental order-dependence in
/// the parallel `collect()` pipeline.
#[test]
fn parallel_mc_is_deterministic_across_runs() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let make_facility = || {
        RevolvingCredit::builder()
            .id("RC-DETERMINISM".into())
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
                        // Exercise the utilization limits so antithetic averages
                        // retain measurable variation across independent groups.
                        sigma: 0.5,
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
                    .with_mc_paths(32)
                    .with_mc_antithetic(true)
                    .with_mc_seed_scenario("base"),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
            .build()
            .expect("facility should build")
    };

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

    let (r1, paths1) = captured(&make_facility(), &market, start);
    let (r2, paths2) = captured(&make_facility(), &market, start);
    assert_eq!(paths1.paths.len(), paths2.paths.len());
    assert!(r1.pv.stderr.is_some_and(|se| se > 0.0));
    assert_eq!(r1.pv.stderr, r2.pv.stderr);
    // Mean PV must be bit-identical (same seed → same paths → same PVs).
    let m1 = r1.pv.mean.amount();
    let m2 = r2.pv.mean.amount();
    assert_eq!(
        m1.to_bits(),
        m2.to_bits(),
        "parallel MC must be deterministic for fixed seed; got mean1={m1} mean2={m2}"
    );
    for (i, (p1, p2)) in paths1.paths.iter().zip(paths2.paths.iter()).enumerate() {
        let v1 = p1.pv;
        let v2 = p2.pv;
        assert_eq!(
            v1.to_bits(),
            v2.to_bits(),
            "path {i} PV diverges between runs: {v1} vs {v2}"
        );
    }
}

#[test]
fn stochastic_spec_rejects_retired_sampling_keys() {
    let spec = StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.5,
            kappa: 0.75,
            sigma: 0.25,
            spread_sensitivity: 0.0,
        },
        mc_config: None,
    };
    let canonical = serde_json::to_value(&spec).expect("serialize");
    for (key, value) in [
        // schema-rejection-test: `draw_repay_spec.stochastic.num_paths`
        ("num_paths", serde_json::json!(1000)),
        // schema-rejection-test: `draw_repay_spec.stochastic.seed`
        ("seed", serde_json::json!(42)),
        // schema-rejection-test: `draw_repay_spec.stochastic.antithetic`
        ("antithetic", serde_json::json!(true)),
    ] {
        let mut retired = canonical.clone();
        retired
            .as_object_mut()
            .expect("object")
            .insert(key.to_string(), value);
        let err = serde_json::from_value::<StochasticUtilizationSpec>(retired)
            .expect_err("retired sampling key must be rejected");
        assert!(err.to_string().contains(key), "{err}");
    }
}
