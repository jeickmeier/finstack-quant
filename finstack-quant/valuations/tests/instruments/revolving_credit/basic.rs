//! Comprehensive integration tests for revolving credit facilities.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::UpfrontFee;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[
            (0.0, rate),
            (1.0, rate),
            (5.0, rate),
            (10.0, rate),
            (30.0, rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("valid discount fixture")
}

#[test]
fn test_revolving_credit_basic_pricing() {
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    let facility = RevolvingCredit::builder()
        .id("RC-001".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees({
            let mut fees = RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap();
            fees.upfront_fee = Some(UpfrontFee::Amount(
                Money::new(50_000.0, Currency::USD).expect("valid money fixture"),
            ));
            fees
        })
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .attributes(
            finstack_quant_core::types::Attributes::new()
                .with_meta("reporting_horizon_date", maturity_date.to_string()),
        )
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.03, val_date, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let pv = facility.value(&market, val_date).unwrap();

    // PV from lender's perspective includes:
    // - Interest and fees received (positive)
    // - Principal repaid at maturity (positive, ~5M)
    // The net PV should be close to the drawn amount plus net carry

    // Rough estimate:
    // Principal repaid: 5M @ 97% DF ~= 4.85M
    // Interest: 5M * 0.05 * 97% DF = 242.5k
    // Fees: ~22.5k * 97% DF = 21.8k
    // Upfront: 50k
    // Total ~= 5.16M
    assert!(
        pv.amount() > 4_800_000.0 && pv.amount() < 5_500_000.0,
        "PV should include principal repayment, got {}",
        pv.amount()
    );
}

#[test]
fn test_revolving_credit_with_draws_and_repayments() {
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    let facility = RevolvingCredit::builder()
        .id("RC-002".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(20.0, 0.0, 0.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![
            DrawRepayEvent {
                date: date!(2025 - 04 - 01),
                amount: Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"),
                is_draw: true, // Draw 2M
            },
            DrawRepayEvent {
                date: date!(2025 - 07 - 01),
                amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                is_draw: false, // Repay 1M
            },
        ]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .attributes(
            finstack_quant_core::types::Attributes::new()
                .with_meta("reporting_horizon_date", maturity_date.to_string()),
        )
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.03, val_date, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let pv = facility.value(&market, val_date).unwrap();

    // From lender's perspective: principal repaid + interest/fees
    // Net drawn balance at maturity after events: 3M + 2M - 1M = 4M
    // PV should include this principal repayment plus carry
    assert!(
        pv.amount() > 3_000_000.0,
        "PV should include principal repayment, got {}",
        pv.amount()
    );
}

#[test]
fn test_revolving_credit_utilization_metrics() {
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    let facility = RevolvingCredit::builder()
        .id("RC-003".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(6_000_000.0, Currency::USD).expect("valid money fixture")) // 60% utilization
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .attributes(
            finstack_quant_core::types::Attributes::new()
                .with_meta("reporting_horizon_date", maturity_date.to_string()),
        )
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.03, val_date, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Test utilization rate metric
    let result = facility
        .price_with_metrics(
            &market,
            val_date,
            &[
                MetricId::custom("utilization_rate"),
                MetricId::custom("available_capacity"),
                MetricId::custom("weighted_average_cost"),
            ],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Check utilization rate
    let utilization = result.get_measures().get("utilization_rate").unwrap();
    assert!(
        (utilization - 0.6).abs() < 1e-6,
        "Utilization should be 60%"
    );

    // Check available capacity
    let capacity = result.get_measures().get("available_capacity").unwrap();
    assert!(
        (capacity - 4_000_000.0).abs() < 1.0,
        "Available capacity should be 4M"
    );

    // Check weighted average cost is computed
    let wac = result.get_measures().get("weighted_average_cost").unwrap();
    assert!(*wac > 0.0, "Weighted average cost should be positive");
}

#[test]
fn test_revolving_credit_standard_metrics() {
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2027 - 01 - 01); // 2 years

    let facility = RevolvingCredit::builder()
        .id("RC-004".into())
        .commitment(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(30.0, 15.0, 10.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("BORROWER-A".into())
        .recovery_rate(0.40)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .instrument_pricing_overrides(
            finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(1_000)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.04, val_date, "USD-OIS");

    let source = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");
    let hazard_curve = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source,
        val_date,
        "BORROWER-A",
        "BORROWER-A-ENTITY",
        "USD-OIS",
    )
    .expect("hazard calibration should succeed");
    let market = source.insert(hazard_curve).expect("insert market curve");

    // Test rate, canonical par-spread, and time-decay metrics.
    let result = facility
        .price_with_metrics(
            &market,
            val_date,
            &[
                MetricId::Dv01,
                MetricId::Cs01,
                MetricId::BucketedCs01,
                MetricId::Theta,
            ],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    // DV01 should be negative for a lender position (PV decreases when rates rise)
    let dv01 = result.get_measures().get("dv01").unwrap();
    println!("DV01: {}", dv01);
    println!("Base PV: {}", result.value.amount());
    assert!(
        *dv01 < 0.0,
        "DV01 should be negative for lender position, got {}",
        dv01
    );
    assert!(
        dv01.abs() > 50.0,
        "DV01 magnitude should be significant, got {}",
        dv01
    );

    // Canonical CS01 reboots the hazard curve from bumped par spreads.
    let cs01 = result.get_measures().get("cs01").unwrap();
    assert!(cs01.is_finite(), "CS01 should be finite, got {}", cs01);
    assert!(
        *cs01 < -1e-6,
        "CS01 should be negative and non-zero for a lender position, got {}",
        cs01
    );
    let bucketed_cs01 = result.get_measures()["bucketed_cs01"];
    assert!(
        bucketed_cs01.is_finite() && bucketed_cs01 < -1e-6,
        "bucketed CS01 should be finite, negative, and non-zero, got {bucketed_cs01}"
    );
    assert!(result.get_measures().iter().any(|(key, value)| {
        key.as_str().starts_with("bucketed_cs01::BORROWER-A::") && value.abs() > 1e-6
    }));

    // Theta (1-day time decay) - for a lending position with positive carry,
    // theta can be positive (earning interest/fees) or negative depending on
    // the relationship between earned carry and discount rate effects
    let theta = result.get_measures().get("theta").unwrap();
    println!("Theta: {}", theta);
    // Just verify theta is computed
    assert!(theta.is_finite(), "Theta should be a finite number");
}

#[test]
fn test_revolving_credit_cs01_z_spread_fallback_without_credit_curve() {
    // A deterministic facility with NO credit curve previously reported
    // CS01 = 0.0 (the discounting pricer survival-weights cashflows only when a
    // hazard curve is present). It now reports the market-standard z-spread
    // bump, so CS01 is a real, negative credit-spread sensitivity for the
    // lender.
    let val_date = date!(2025 - 01 - 01);
    let facility = RevolvingCredit::builder()
        .id("RC-ZS-001".into())
        .commitment(Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(15_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(val_date)
        .maturity(date!(2030 - 01 - 01)) // 5y
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        // No credit_curve_id → explicit z-spread experiment path.
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .attributes(
            finstack_quant_core::types::Attributes::new().with_meta("cs01_experiment", "z_spread"),
        )
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.04, val_date, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = facility
        .price_with_metrics(
            &market,
            val_date,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let cs01 = *result.get_measures().get("cs01").unwrap();
    assert!(cs01.is_finite(), "CS01 should be finite, got {cs01}");
    assert!(
        cs01 < -1.0,
        "z-spread CS01 should be clearly negative for a lender with no credit curve, got {cs01}"
    );

    // Key-rate buckets must reconcile to the parallel z-spread CS01: PV is
    // additive over flows, so per-bucket spread bumps sum exactly.
    let bucketed_total = *result.get_measures().get("bucketed_cs01").unwrap();
    assert!(
        (bucketed_total - cs01).abs() <= 1e-6 * cs01.abs().max(1.0),
        "bucketed CS01 total {bucketed_total} should reconcile to parallel CS01 {cs01}"
    );
}

#[test]
fn test_revolving_credit_cs01_stochastic_without_credit_curve_errors() {
    // A stochastic facility with no credit curve has no deterministic schedule
    // to z-bump. CS01 must be a loud validation error, not a silent 0.0 that
    // masks unmonitored credit exposure.
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        StochasticUtilizationSpec, UtilizationProcess,
    };

    let val_date = date!(2025 - 01 - 01);
    let facility = RevolvingCredit::builder()
        .id("RC-ZS-STOCH".into())
        .commitment(Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(val_date)
        .maturity(date!(2028 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 1.0,
                    sigma: 0.1,
                    spread_sensitivity: 0.0,
                },
                mc_config: None,
            },
        )))
        .discount_curve_id("USD-OIS".into())
        // No credit_curve_id → CS01 must error, not read 0.0.
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .instrument_pricing_overrides(
            finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(1_000)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.04, val_date, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let err = facility
        .price_with_metrics(
            &market,
            val_date,
            &[MetricId::Cs01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect_err("stochastic CS01 without a credit curve must fail loudly");
    assert!(
        err.to_string().contains("credit_curve_id"),
        "error should direct the user to supply a credit curve, got: {err}"
    );
}

#[test]
fn test_revolving_credit_bucketed_dv01() {
    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2028 - 01 - 01); // 3 years

    let facility = RevolvingCredit::builder()
        .id("RC-005".into())
        .commitment(Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(55, 3),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .instrument_pricing_overrides(
            finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(1_000)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.04, val_date, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Test bucketed DV01
    let result = facility
        .price_with_metrics(
            &market,
            val_date,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Should have bucketed DV01 metric
    let bucketed_total = result.get_measures().get("bucketed_dv01").unwrap();
    println!("Bucketed DV01: {}", bucketed_total);
    // Bucketed DV01 total should be finite
    assert!(
        bucketed_total.is_finite(),
        "Total bucketed DV01 should be finite, got {}",
        bucketed_total
    );
}

#[test]
fn test_revolving_credit_helpers() {
    let val_date = date!(2025 - 01 - 01);
    let facility = RevolvingCredit::builder()
        .id("RC-006".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(7_500_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(val_date)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Test helper methods
    assert_eq!(facility.utilization_at(facility.issue_date), 0.75);
    assert!(facility.is_deterministic());
    assert!(!facility.is_stochastic());
}

#[test]
fn test_term_forward_with_floor() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2025 - 07 - 01);

    // Build forward curve with very low rates that will be affected by floor
    // Use small positive rates that become negative after subtracting margin
    let fwd_curve = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(val_date)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.999987500078125),
            (0.25, 0.999975000312497),
            (0.375, 0.999962500703116),
            (0.5, 0.999950001249979),
            (0.625, 0.999935939551958),
            (0.75, 0.999918753300692),
            (0.875, 0.999898442657296),
            (1.0, 0.999875007812175),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let disc_curve = build_flat_discount_curve(0.03, val_date, "USD-OIS");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(date!(2024 - 12 - 30), 0.0001)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        );

    // Facility with floor at 0 bp
    let facility_with_floor = RevolvingCredit::builder()
        .id("RC-FLOOR".into())
        .commitment(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Floating(
            finstack_quant_cashflows::builder::FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some("USD-SOFR-3M".into()),
                spread_bp: rust_decimal::Decimal::try_from(500.0).expect("valid"), // +500 bp margin = +5%
                gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
                gearing_includes_spread: true,
                index_floor_bp: Some(rust_decimal::Decimal::try_from(100.0).expect("valid")), // 1% floor on base rate (floors 1bp to 1%)
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: None,
            },
        ))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Facility without floor
    let facility_no_floor = RevolvingCredit::builder()
        .id("RC-NO-FLOOR".into())
        .commitment(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Floating(
            finstack_quant_cashflows::builder::FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some("USD-SOFR-3M".into()),
                spread_bp: rust_decimal::Decimal::try_from(500.0).expect("valid"), // +500 bp margin = +5%
                gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
                gearing_includes_spread: true,
                index_floor_bp: None, // No floor, so 1bp base passes through
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: None,
            },
        ))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv_with_floor = facility_with_floor.value(&market, val_date).unwrap();
    let pv_no_floor = facility_no_floor.value(&market, val_date).unwrap();

    // With floor: max(0.01%, 1%) + 5% margin = 1% + 5% = 6% (borrower pays 6%)
    // Without floor: 0.01% + 5% margin = 5.01% (borrower pays 5.01%)
    // With floor, the borrower pays more interest, so from lender perspective PV is higher
    assert!(
        pv_with_floor.amount() > pv_no_floor.amount(),
        "Floor should increase PV (lender receives more interest). With floor: {}, Without floor: {}",
        pv_with_floor.amount(),
        pv_no_floor.amount()
    );
}

#[test]
fn test_overdraw_validation() {
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2026 - 01 - 01);

    // Create a facility with a draw that would exceed commitment
    let result = RevolvingCredit::builder()
        .id("RC-OVERDRAW".into())
        .commitment(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(500_000.0, Currency::USD).expect("valid money fixture"))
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
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
            date: date!(2025 - 03 - 01),
            amount: Money::new(600_000.0, Currency::USD).expect("valid money fixture"), // This would take us to 1.1M > 1M commitment
            is_draw: true,
        }]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build();

    assert!(matches!(
        result,
        Err(finstack_quant_core::Error::Validation(message))
            if message.contains("Draw on 2025-03-01 would exceed commitment limit")
    ));
}

#[test]
fn test_deterministic_with_credit_risk() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2030 - 01 - 01); // 5 year term

    // Create facility WITH hazard curve
    let facility_risky = RevolvingCredit::builder()
        .id("RC-RISKY".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(3_000_000.0, Currency::USD).expect("valid money fixture")) // 30% utilization
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).unwrap()) // 50bp commitment fee
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id(finstack_quant_core::types::CurveId::from("BORROWER-A")) // Add credit risk
        .recovery_rate(0.40) // 40% recovery
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Create same facility WITHOUT hazard curve (risk-free)
    let facility_risk_free = RevolvingCredit::builder()
        .id("RC-RISK-FREE".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        // No hazard curve - risk-free pricing
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Create market with discount and hazard curves
    let disc_curve = build_flat_discount_curve(0.04, val_date, "USD-OIS");

    // Hazard curve: 99% survival at 1Y, 92% at 5Y (moderate credit quality)
    let hazard_curve = HazardCurve::from_survival_probs(
        "BORROWER-A",
        val_date,
        &[(1.0, 0.99), (2.0, 0.975), (3.0, 0.96), (5.0, 0.92)],
        0.40,
        DayCount::Act365F,
    )
    .expect("borrower survival quotes");

    let mut market = MarketContext::new();
    market = market.insert(disc_curve).expect("insert market curve");
    market = market.insert(hazard_curve).expect("insert market curve");

    // Price both facilities
    let npv_risky = facility_risky.value(&market, val_date).unwrap();
    let npv_risk_free = facility_risk_free.value(&market, val_date).unwrap();

    // Credit-risky NPV should be lower than risk-free NPV
    assert!(
        npv_risky.amount() < npv_risk_free.amount(),
        "Risky NPV ({}) should be less than risk-free NPV ({})",
        npv_risky.amount(),
        npv_risk_free.amount()
    );

    // Independent quarterly ACT/365F cash ledger with modified-following
    // weekend payments (QuantLib 1.43). Flat continuous 4% ACT/360, log-linear
    // survival and 40% of drawn principal integrated via exact piecewise
    // exponential recovery (60-digit Python Decimal). USD.
    assert!((npv_risk_free.amount() - 3_282_484.821_135_736).abs() < 1e-6);
    assert!((npv_risky.amount() - 3_142_511.143_754_782).abs() < 1e-6);
}

#[test]
fn test_deterministic_stochastic_convergence_with_credit_risk() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        CreditSpreadProcessSpec, McConfig,
    };
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        StochasticUtilizationSpec, UtilizationProcess,
    };

    let val_date = date!(2025 - 01 - 01);
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2030 - 01 - 01); // 5 year term
    let commitment = Money::new(10_000_000.0, Currency::USD).expect("valid money fixture");
    let drawn = Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"); // 30% utilization

    // Create deterministic facility with hazard curve
    let facility_det = RevolvingCredit::builder()
        .id("RC-DET".into())
        .commitment(commitment)
        .drawn(drawn)
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(55, 3),
        }) // 5.5% fixed
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id(finstack_quant_core::types::CurveId::from("BORROWER-A"))
        .recovery_rate(0.40)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Create stochastic facility with near-zero volatility and same hazard curve
    let mc_config = McConfig {
        correlation_matrix: None,
        credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: "BORROWER-A".into(),
            kappa: 0.3,
            // Near-zero spread volatility is required for a deterministic
            // convergence test. A 50% implied volatility introduces genuine
            // CIR convexity even when utilization volatility is near zero.
            implied_vol: 1e-10,
            tenor_years: None,
        },
        interest_rate_process: None, // Use fixed rate (no stochastic dynamics)
        util_credit_corr: Some(0.6),
    };

    let stoch_spec = StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.30,
            kappa: 100.0, // Very high kappa = stays at target
            sigma: 1e-6,  // Near-zero sigma
            spread_sensitivity: 0.0,
        },
        mc_config: Some(mc_config),
    };

    let facility_stoch = RevolvingCredit::builder()
        .id("RC-STOCH".into())
        .commitment(commitment)
        .drawn(drawn)
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(55, 3),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(stoch_spec)))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .instrument_pricing_overrides(
            finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(1_000)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .build()
        .unwrap();

    // Create market
    let disc_curve = build_flat_discount_curve(0.04, val_date, "USD-OIS");
    let hazard_curve = HazardCurve::from_survival_probs(
        "BORROWER-A",
        val_date,
        &[(1.0, 0.99), (2.0, 0.975), (3.0, 0.96), (5.0, 0.92)],
        0.40,
        DayCount::Act365F,
    )
    .expect("borrower survival quotes");

    let mut market = MarketContext::new();
    market = market.insert(disc_curve).expect("insert market curve");
    market = market.insert(hazard_curve).expect("insert market curve");

    // Price both facilities
    let npv_det = facility_det.value(&market, val_date).unwrap();
    let npv_stoch = facility_stoch
        .value(&market, val_date)
        .expect("default stochastic pricing");
    // Same independently prepared 60-digit exact continuous-recovery ledger as above at 5.5%.
    // The 2.5% convergence bound allows the market-anchored CIR term structure
    // to differ from the piecewise deterministic survival curve.
    let expected = 3_207_668.727_376_5;
    assert!((npv_det.amount() - expected).abs() < 1e-6);
    assert!((npv_stoch.amount() - expected).abs() < 0.025 * expected);

    // Antithetic sampling is a separate validation case. At this volatility
    // it cancels the linear term and the positive-error interval rounds shut.
    let paired = facility_stoch.to_builder()
        .instrument_pricing_overrides(
            finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(1_000)
                .with_mc_antithetic(true)
                .with_mc_seed_scenario("base"),
        )
        .build().expect("paired estimator fixture");
    assert!(matches!(
        paired.value(&market, val_date),
        Err(finstack_quant_core::Error::Validation(message))
            if message.contains("interval must strictly bracket")
    ));
}

#[test]
fn subcent_interest_and_commitment_fee_are_cash() {
    // 90 ACT/360 days at 4% on USD 0.40 earns USD 0.004. The remaining
    // USD 0.60 earns a 40 bp commitment fee of USD 0.0006. With no
    // discounting the cash due including principal is USD 0.4046.
    let start = date!(2025 - 01 - 02);
    let facility = RevolvingCredit::builder()
        .id("SMALL".into())
        .commitment(Money::from((1_i64, Currency::USD)))
        .drawn(Money::from_decimal_str("0.40", Currency::USD).unwrap())
        .issue_date(start)
        .maturity(date!(2025 - 04 - 02))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(40.0, 0.0, 0.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.0, start, "USD-OIS"))
        .unwrap();
    let result = facility.value(&market, start).unwrap();
    // Absolute USD budget for binary64 conversion and the discounted sum.
    assert!((result.amount() - 0.4046).abs() < 1e-15);
}
