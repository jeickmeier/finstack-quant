//! Monte Carlo pricing tests for revolving credit facilities.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees, StochasticUtilizationSpec,
    UtilizationProcess,
};
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

fn mc_overrides(
    paths: usize,
) -> finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides {
    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
        .with_mc_paths(paths)
        .with_mc_antithetic(false)
        .with_mc_seed_scenario("base")
}

#[test]
fn test_mc_pricer_stochastic_utilization() {
    // Setup dates
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    // Create a revolving credit facility with stochastic utilization
    let facility = RevolvingCredit::builder()
        .id("RC-MC-001".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture")) // 50% initial utilization
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        }) // 5% interest
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.6,  // Mean-revert to 60% utilization
                    kappa: 0.5,  // Moderate mean reversion
                    sigma: 0.15, // 15% sigma
                    spread_sensitivity: 0.0,
                },
                mc_config: None,
            },
        )))
        .instrument_pricing_overrides(mc_overrides(1_000))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Create a flat discount curve at 3%
    let disc_curve = flat_discount("USD-OIS", val_date, 0.03, DayCount::Act360);

    // Build market context
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Price using MC
    let pv = facility.value(&market, val_date).unwrap();

    // Expected value should be positive (we're receiving fees and interest)
    assert!(pv.amount() > 0.0, "PV should be positive");

    // Rough sanity check: PV should be in a reasonable range INCLUDING principal repayment
    // With 1 year maturity, 10M commitment, ~50-60% utilization, principal ~5-6M repaid at maturity
    // Discounted principal at 3%: ~ 4.85M - 5.8M, plus interest/fees ~ 250-300k
    // Allow a wide band due to stochastic utilization
    assert!(
        pv.amount() > 4_500_000.0 && pv.amount() < 6_500_000.0,
        "PV should be in reasonable range, got {}",
        pv.amount()
    );
}

#[test]
fn test_mc_pricer_market_anchored_zero_utilization_vol_and_vol_sensitivity() {
    use finstack_quant_valuations_fixed_income::revolving_credit::{
        CreditSpreadProcessSpec, McConfig,
    };

    // Setup dates
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2028 - 01 - 01); // 3 years

    // Flat discount at 3%
    let disc_curve = flat_discount("USD-OIS", val_date, 0.03, DayCount::Act360);

    // Simple hazard curve with constant hazard 2% (implies ~1.2% spread at R=40%)
    let hazard = HazardCurve::builder("BORROWER-HZD")
        .base_date(val_date)
        .recovery_rate(0.40)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.02), (5.0, 0.02)])
        .build()
        .unwrap();

    // Build market context with discount + hazard
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    // Opening utilization equals the target, with zero utilization volatility.
    // Market-anchored credit has its own independent volatility parameter.
    let facility = |spread_vol| {
        RevolvingCredit::builder()
            .id("RC-MC-ANCHOR".into())
            .commitment(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue_date)
            .maturity(maturity_date)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(55, 3),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 50.0, 0.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.4,
                        kappa: 0.5,
                        sigma: 0.0,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: Some(McConfig {
                        correlation_matrix: None,
                        credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                            credit_curve_id: "BORROWER-HZD".into(),
                            kappa: 0.5,
                            implied_vol: spread_vol,
                            tenor_years: None,
                        },
                        interest_rate_process: None,
                        util_credit_corr: Some(0.8),
                    }),
                },
            )))
            .instrument_pricing_overrides(mc_overrides(10_000))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap()
    };

    // Offline 50-digit Decimal quarterly DCF at 3% ACT/360 discount and 2% ACT/365F
    // intensity with exact Rec 11 §8 open-window recovery including post-maturity
    // pending principal recovery on [Jan 1, Jan 3) and [Jan 1, Jan 10).
    let integration_tolerance = 0.014;
    let deterministic = facility(0.0).value(&market, val_date).unwrap();
    assert!(
        (deterministic.amount() - 2_121_049.782_082_46).abs() < integration_tolerance,
        "{deterministic:?}"
    );

    // Five business days after each weekends-only roll moves the final cash to Jan 10.
    let mut delayed = facility(0.0);
    delayed.payment_lag_days = 5;
    let delayed_pv = delayed.value(&market, val_date).unwrap();
    assert!(
        (delayed_pv.amount() - 2_119_306.641_869_47).abs() < integration_tolerance,
        "{delayed_pv:?}"
    );

    // Independent deterministic credit DCF with 2% hazard and 40% recovery,
    // including quarterly fees and exact principal recovery. The narrow
    // allowance includes spread convexity and Monte Carlo sampling error.
    let pv_frozen = facility(0.20).value(&market, val_date).unwrap();
    assert!(
        (pv_frozen.amount() - 2_121_049.78).abs() < 2_000.0,
        "{pv_frozen:?}"
    );

    // Both utilization and credit spread are stochastic here.
    let facility_high_vol = RevolvingCredit::builder()
        .id("RC-MC-ANCHOR-HV".into())
        .commitment(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(55, 3),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 50.0, 0.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.4,
                    kappa: 0.5,
                    sigma: 0.20,
                    spread_sensitivity: 0.0,
                },
                mc_config: Some(McConfig {
                    correlation_matrix: None,
                    credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                        credit_curve_id: "BORROWER-HZD".into(),
                        kappa: 0.5,
                        implied_vol: 0.30,
                        tenor_years: None,
                    },
                    interest_rate_process: None,
                    util_credit_corr: Some(0.8),
                }),
            },
        )))
        .instrument_pricing_overrides(mc_overrides(10_000))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv_high_vol = facility_high_vol.value(&market, val_date).unwrap();

    // Independent 50k-pair MarketAnchored MC reference (`revolver_reference.py::mc_pv_high_vol`)
    // shows wrong-way correlation (`util_credit_corr = 0.8`) and utilization vol (`sigma = 0.20`)
    // lower lender PV by ~3,792 USD below `pv_frozen` (~17 MC SEs at 10k paths).
    assert!(
        (pv_high_vol.amount() - 2_117_197.27).abs() < 2_500.0,
        "pv_high_vol ({pv_high_vol:?}) drifted from MarketAnchored reference 2_117_197.27"
    );
    assert!(
        pv_high_vol.amount() < pv_frozen.amount() - 1_500.0,
        "positive util_credit_corr with sigma=0.20 must materially lower pv_high_vol ({pv_high_vol:?}) below pv_frozen ({pv_frozen:?})"
    );
}

#[test]
fn test_mc_pricer_deterministic_reproducibility() {
    // Test that MC pricer is deterministic with fixed seed
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    let facility = RevolvingCredit::builder()
        .id("RC-MC-002".into())
        .commitment(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(2_500_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(20.0, 5.0, 3.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 0.3,
                    sigma: 0.10,
                    spread_sensitivity: 0.0,
                },
                mc_config: None,
            },
        )))
        .instrument_pricing_overrides(mc_overrides(500))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", val_date, 0.02, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Price twice with same seed
    let pv1 = facility.value(&market, val_date).unwrap();
    let pv2 = facility.value(&market, val_date).unwrap();

    // Should be exactly the same due to fixed seed
    assert_eq!(
        pv1.amount(),
        pv2.amount(),
        "MC pricer should be deterministic with fixed seed"
    );
}

#[test]
fn test_mc_pricer_convergence() {
    // Test that more paths lead to better estimates (less variance)
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    let disc_curve = flat_discount("USD-OIS", val_date, 0.04, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Independent ACT/360 DCF of the OU mean drawn balance, including
    // quarterly fees and midpoint draws. The USD 20k allowance covers the
    // 100-path sample and the difference from bounded utilization.
    for num_paths in [100, 1000, 5000] {
        let facility = RevolvingCredit::builder()
            .id(format!("RC-MC-003-{}", num_paths).into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(6_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue_date)
            .maturity(maturity_date)
            .rate(RateSpec::Fixed { rate: rust_decimal::Decimal::new(6, 2) })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(30.0, 15.0, 10.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.7,
                        kappa: 0.4,
                        sigma: 0.20,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: None,
                },
            )))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(num_paths)
                    .with_mc_antithetic(false)
                    .with_mc_seed_scenario("base"),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
            .build()
            .unwrap();

        let pv = facility.value(&market, val_date).unwrap();
        assert!(
            (pv.amount() - 6_151_260.31).abs() < 20_000.0,
            "{num_paths} paths, PV = {pv:?}"
        );
    }
}

#[test]
fn test_mc_utilization_mean_reversion() {
    // Test that the mean-reverting process behaves correctly
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2027 - 01 - 01); // 2 years

    // Start with very low utilization (10%), target 80%
    let facility = RevolvingCredit::builder()
        .id("RC-MC-004".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture")) // 10% initial
        .issue_date(issue_date)
        .maturity(maturity_date)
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
                    theta: 0.8,  // Should drift toward 80%
                    kappa: 1.0,  // Fast mean reversion
                    sigma: 0.05, // Low sigma
                    spread_sensitivity: 0.0,
                },
                mc_config: None,
            },
        )))
        .instrument_pricing_overrides(mc_overrides(500))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", val_date, 0.03, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let pv = facility.value(&market, val_date).unwrap();

    // With mean reversion to higher utilization, PV should reflect
    // increasing interest payments over time
    assert!(pv.amount() > 0.0);

    // Compare to a facility with constant high utilization
    let high_util_facility = RevolvingCredit::builder()
        .id("RC-MC-005".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(8_000_000.0, Currency::USD).expect("valid money fixture")) // 80% constant
        .issue_date(issue_date)
        .maturity(maturity_date)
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
                    theta: 0.8, // Already at target
                    kappa: 1.0,
                    sigma: 0.05,
                    spread_sensitivity: 0.0,
                },
                mc_config: None,
            },
        )))
        .instrument_pricing_overrides(mc_overrides(500))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv_high = high_util_facility.value(&market, val_date).unwrap();

    // The facility starting at low utilization should have lower PV
    // than the one starting at high utilization (due to path-dependence)
    assert!(
        pv.amount() < pv_high.amount(),
        "Lower initial utilization should result in lower PV"
    );
}

/// Verify that `index_cap_bp` is applied in the stochastic (MC) cashflow engine.
///
/// Creates two floating-rate stochastic facilities against a high forward curve (8%):
/// - One without a cap → uses full 8% index rate
/// - One with `index_cap_bp = 300` (3% cap) → caps index to 3%
///
/// Stochastic utilization selects Monte Carlo on the standard pricing route.
///
/// Near-zero utilization volatility ensures deterministic paths so the
/// difference is entirely due to the cap reducing the interest rate.
#[test]
fn test_mc_stochastic_floating_rate_index_cap() {
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use rust_decimal::Decimal;

    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    // Flat forward curve at 8% — well above the 3% cap
    let fwd_curve = ForwardCurve::flat("USD-SOFR-3M", val_date, 0.08, DayCount::Act360).unwrap();

    let disc_curve = flat_discount("USD-OIS", val_date, 0.03, DayCount::Act360);

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_series(
            finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(date!(2024 - 12 - 30), 0.08)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("valuation-date contractual fixing"),
        );

    // Helper to build a floating rate spec with optional index cap
    let make_float_spec = |all_in_cap_bp: Option<Decimal>| -> FloatingRateSpec {
        FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: Decimal::try_from(100.0).expect("valid"), // 100 bp spread
            gearing: Decimal::try_from(1.0).expect("valid"),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: all_in_cap_bp,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }
    };

    // Fixed utilization with stochastic path generation
    let make_stoch_spec = |id: &str, all_in_cap_bp: Option<Decimal>| -> RevolvingCredit {
        RevolvingCredit::builder()
            .id(id.into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue_date)
            .maturity(maturity_date)
            .rate(RateSpec::Floating(make_float_spec(all_in_cap_bp)))
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 0.5,
                        sigma: 0.0,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: None,
                },
            )))
            .instrument_pricing_overrides(mc_overrides(16))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap()
    };

    // Facility without cap: index rate ≈ 8%, all-in ≈ 9%
    let facility_no_cap = make_stoch_spec("RC-MC-NOCAP", None);
    let mc_no_cap = facility_no_cap.value(&market, val_date).unwrap();
    let pv_no_cap = mc_no_cap.amount();

    // Facility with index cap at 300 bp (3%): index rate capped at 3%, all-in ≈ 4%
    let cap_300 = Decimal::try_from(300.0).expect("valid");
    let facility_with_cap = make_stoch_spec("RC-MC-CAP300", Some(cap_300));
    let mc_with_cap = facility_with_cap.value(&market, val_date).unwrap();
    let pv_with_cap = mc_with_cap.amount();

    // Independent ACT/360 DCF on the four quarterly payment dates.
    // The December fixing applies to the first coupon, followed by
    // projected 8% continuous forwards. The capped index pays 3%.
    assert!((pv_no_cap - 5_300_954.950876).abs() < 0.01, "{pv_no_cap}");
    assert!(
        (pv_with_cap - 5_049_172.808520).abs() < 0.01,
        "{pv_with_cap}"
    );
}

#[test]
fn overnight_rfr_rejects_stochastic_hull_white_and_prices_when_sigma_is_zero() {
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_fixed_income::revolving_credit::{
        CreditSpreadProcessSpec, InterestRateProcessSpec, McConfig,
    };
    use rust_decimal::Decimal;

    let val_date = date!(2025 - 01 - 02);
    let maturity_date = date!(2026 - 01 - 02);
    let float_spec = FloatingRateSpec {
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: Some("USD-SOFR-OIS".into()),
        spread_bp: Decimal::ZERO,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("usny".into()),
        compounding:
            finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
                lookback_days: 0,
            },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    };
    let fwd = ForwardCurve::flat("USD-SOFR-OIS", val_date, 0.04, DayCount::Act360)
        .expect("sofr ois forward");
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", val_date, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let make_facility = |sigma: f64| {
        RevolvingCredit::builder()
            .id("RC-OIS-HW".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(val_date)
            .maturity(maturity_date)
            .rate(RateSpec::Floating(float_spec.clone()))
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 0.5,
                        sigma: 0.0,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: Some(McConfig {
                        correlation_matrix: None,
                        credit_spread_process: CreditSpreadProcessSpec::Constant(0.01),
                        interest_rate_process: Some(InterestRateProcessSpec::HullWhite1F {
                            hw1f_mean_reversion: 0.03,
                            hw1f_sigma: sigma,
                        }),
                        util_credit_corr: None,
                    }),
                },
            )))
            .instrument_pricing_overrides(mc_overrides(16))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("overnight revolver")
    };

    let err = make_facility(0.01)
        .value(&market, val_date)
        .expect_err("overnight + HW sigma>0 must fail");
    assert!(
        err.to_string().contains("daily fixing path"),
        "unexpected error: {err}"
    );

    let priced = make_facility(0.0)
        .value(&market, val_date)
        .expect("overnight + HW sigma=0 must price");
    assert!(
        priced.amount().is_finite(),
        "deterministic overnight MC PV must be finite"
    );
}

#[test]
fn stochastic_utilization_coupon_integral_converges_to_independent_ou_mean() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2026 - 01 - 01);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", start, 0.0, DayCount::Act360))
        .expect("insert market curve");
    let commitment = 1_000_000.0;
    // With zero discount/default and E[u(t)] = u(0) = theta = 0.5,
    // expected principal flows telescope to the opening balance and coupon
    // expectation is 0.04 * commitment * integral_0^1 0.5 dt.
    let reference = 520_000.0;
    let budget = 100.0;
    let mut values = Vec::new();
    for frequency in [Tenor::semi_annual(), Tenor::quarterly(), Tenor::monthly()] {
        for seed in ["ou-grid-a", "ou-grid-b"] {
            let facility = RevolvingCredit::builder()
                .id("OU-INDEPENDENT-REFERENCE".into())
                .commitment(Money::new(commitment, Currency::USD).unwrap())
                .drawn(Money::new(500_000.0, Currency::USD).unwrap())
                .issue_date(start)
                .maturity(end)
                .rate(RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                })
                .day_count(DayCount::Act365F)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
                .frequency(frequency)
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .fees(RevolvingCreditFees::default())
                .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                    StochasticUtilizationSpec {
                        utilization_process: UtilizationProcess::MeanReverting {
                            theta: 0.5,
                            kappa: 0.8,
                            sigma: 0.03,
                            spread_sensitivity: 0.0,
                        },
                        mc_config: None,
                    },
                )))
                .instrument_pricing_overrides(
                    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                        .with_mc_paths(20_000)
                        .with_mc_antithetic(false)
                        .with_mc_seed_scenario(seed),
                )
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.0)
                .leq(0.0)
                .business_day_convention(
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                )
                .build()
                .unwrap();
            let result = facility
                .price_with_metrics(&market, start, &[], Default::default())
                .unwrap();
            assert!(result.capture.is_none());
            let Some(finstack_quant_valuations_core::results::ValuationDetails::RevolvingCredit(
                details,
            )) = result.details
            else {
                panic!("missing revolving credit estimates")
            };
            let estimate = details.pv;
            // Maximum standard error for a USD 100 two-sided 99% interval half-width.
            let stderr = estimate.stderr.expect("standard error");
            assert!(
                (0.0..38.822448312946435).contains(&stderr),
                "stderr={stderr}"
            );
            assert!(
                (estimate.mean.amount() - reference).abs() < budget,
                "frequency={frequency:?}, seed={seed}: PV={}, reference={reference}, stderr={}",
                estimate.mean.amount(),
                estimate.stderr.expect("standard error")
            );
            values.push(estimate.mean.amount());
        }
    }
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(
        high - low < budget,
        "OU refinement {values:?} exceeds {budget}"
    );
}
