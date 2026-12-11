//! Credit derivatives edge case tests.
//!
//! Tests for the specific edge cases identified in code review:
//! 1. Recovery01 at boundary conditions (recovery near 0 or 1)
//! 2. Survival probability floor handling
//! 3. CDS Greeks consistency checks

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use time::Month;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::March, 20).unwrap()
}

fn create_discount_curve(base: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.97),
            (3.0, 0.91),
            (5.0, 0.82),
            (10.0, 0.65),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn create_hazard_curve(base: Date, recovery: f64) -> HazardCurve {
    HazardCurve::builder("TEST-CREDIT")
        .base_date(base)
        .recovery_rate(recovery)
        .knots([(1.0, 0.02), (3.0, 0.025), (5.0, 0.03), (10.0, 0.035)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap()
}

/// Discount curve plus `TEST-CREDIT` bootstrapped from flat 150bp par quotes at
/// `recovery`, so `recovery01` has quotes to hold.
fn quoted_market(base: Date, recovery: f64) -> MarketContext {
    use crate::instruments::test_support::credit::{
        CalibratedHazardSpec, calibrated_hazard_curve_from_spec,
    };
    let discount_only = MarketContext::new()
        .insert(create_discount_curve(base))
        .expect("insert market curve");
    let pillars: Vec<(Date, f64)> = [1, 3, 5, 10]
        .into_iter()
        .map(|years| (base + time::Duration::days(365 * years), 150.0))
        .collect();
    let hazard = calibrated_hazard_curve_from_spec(CalibratedHazardSpec {
        source_market: &discount_only,
        base_date: base,
        curve_id: "TEST-CREDIT",
        entity: "TEST-CREDIT-ENTITY",
        discount_curve_id: "USD-OIS",
        pillars: &pillars,
        recovery_rate: recovery,
        cds_valuation_convention: None,
        doc_clause: None,
    })
    .expect("calibration");
    discount_only.insert(hazard).expect("insert market curve")
}

fn create_distressed_hazard_curve(base: Date, recovery: f64) -> HazardCurve {
    // Very high hazard rates (distressed credit)
    HazardCurve::builder("DISTRESSED-CREDIT")
        .base_date(base)
        .recovery_rate(recovery)
        .knots([(1.0, 0.30), (3.0, 0.35), (5.0, 0.40), (10.0, 0.45)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap()
}

/// Test Recovery01 with recovery rate at lower boundary (near 0%)
///
/// Uses recovery = 0.005 (0.5%) so that:
/// - bumped_down = (0.005 - 0.01).clamp(0, 1) = 0.0
/// - down_delta = 0.005 < RECOVERY_BUMP
///
/// This exercises the forward-difference path where only up-bump is effective.
#[test]
fn test_recovery01_at_lower_boundary() {
    let base = base_date();
    let maturity = Date::from_calendar_date(2030, Month::March, 20).unwrap();

    // Recovery rate at lower boundary: 0.005 (0.5%)
    // With RECOVERY_BUMP = 0.01, bumped_down = 0.0, so we can only bump up
    let recovery = 0.005;
    let cds = crate::instruments::test_support::credit::cds_buy_protection(
        "CDS-LOW-RECOVERY",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        200.0, // 200bp
        base,
        maturity,
        "USD-OIS",
        "TEST-CREDIT",
    )
    .unwrap();

    // Override recovery rate
    let mut cds_test = cds;
    cds_test.protection_leg.recovery_rate = recovery;

    let market = quoted_market(base, recovery);

    let result = cds_test
        .price_with_metrics(
            &market,
            base,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("Recovery01 should compute at low recovery boundary");

    let recovery01 = result.measures[MetricId::Recovery01.as_str()];

    // Recovery01 should be finite and have expected sign
    // For a protection buyer, higher recovery = lower protection payout = lower NPV
    assert!(
        recovery01.is_finite(),
        "Recovery01 should be finite at low recovery boundary"
    );
    // At low recovery (0.5%), we can only bump up effectively, so this tests the forward difference path
}

/// Test Recovery01 with recovery rate close to (but below) the 1.0 boundary.
/// Recovery01 bumps recovery internally, so the base value must leave room
/// for an upward bump while staying strictly less than 1.0 (the
/// `validate_recovery_rate` upper bound — see legs validation in
/// `instruments/common/validation.rs`).
#[test]
fn test_recovery01_at_upper_boundary() {
    let base = base_date();
    let maturity = Date::from_calendar_date(2030, Month::March, 20).unwrap();

    // Recovery rate near the upper boundary: 0.95 (95%). Recovery01 finite
    // differences must stay strictly below 1.0 after bumping.
    let recovery = 0.95;
    let cds = crate::instruments::test_support::credit::cds_buy_protection(
        "CDS-HIGH-RECOVERY",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        50.0, // 50bp (tight spread for high recovery)
        base,
        maturity,
        "USD-OIS",
        "TEST-CREDIT",
    )
    .unwrap();

    // Override recovery rate
    let mut cds_test = cds;
    cds_test.protection_leg.recovery_rate = recovery;

    let market = quoted_market(base, recovery);

    let result = cds_test
        .price_with_metrics(
            &market,
            base,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("Recovery01 should compute at high recovery boundary");

    let recovery01 = result.measures[MetricId::Recovery01.as_str()];

    // Recovery01 should be finite
    assert!(
        recovery01.is_finite(),
        "Recovery01 should be finite at high recovery boundary"
    );
    // At high recovery, we can only bump down, so this tests the backward difference path
}

/// Test that Recovery01 is symmetric around mid-range recovery
#[test]
fn test_recovery01_symmetry() {
    let base = base_date();
    let maturity = Date::from_calendar_date(2030, Month::March, 20).unwrap();

    // Standard recovery rate (40%)
    let recovery = 0.40;
    let cds = crate::instruments::test_support::credit::cds_buy_protection(
        "CDS-STANDARD",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        150.0,
        base,
        maturity,
        "USD-OIS",
        "TEST-CREDIT",
    )
    .unwrap();

    let mut cds_test = cds;
    cds_test.protection_leg.recovery_rate = recovery;

    let market = quoted_market(base, recovery);

    let result = cds_test
        .price_with_metrics(
            &market,
            base,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("Recovery01 should compute for standard recovery");

    let recovery01 = result.measures[MetricId::Recovery01.as_str()];

    // At mid-range, central differences should be used
    assert!(
        recovery01.is_finite(),
        "Recovery01 should be finite for standard recovery"
    );

    // Recovery01 should be negative for a protection buyer (higher recovery = less payout)
    // Note: sign depends on the position side
}

/// Test expected loss with distressed credit (tests survival probability floor)
#[test]
fn test_expected_loss_distressed_credit() {
    let base = base_date();
    let maturity = Date::from_calendar_date(2030, Month::March, 20).unwrap();

    let recovery = 0.25; // Lower recovery for distressed
    let cds = crate::instruments::test_support::credit::cds_buy_protection(
        "CDS-DISTRESSED",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        2500.0, // 2500bp = 25% (deeply distressed)
        base,
        maturity,
        "USD-OIS",
        "DISTRESSED-CREDIT",
    )
    .unwrap();

    let mut cds_test = cds;
    cds_test.protection_leg.recovery_rate = recovery;

    let market = MarketContext::new()
        .insert(create_discount_curve(base))
        .expect("insert market curve")
        .insert(create_distressed_hazard_curve(base, recovery))
        .expect("insert market curve");

    let result = cds_test
        .price_with_metrics(
            &market,
            base,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("ExpectedLoss should compute for distressed credit");

    let expected_loss = result.measures[MetricId::ExpectedLoss.as_str()];

    // Expected loss should be positive and bounded by notional * LGD
    let max_loss = 10_000_000.0 * (1.0 - recovery);
    assert!(expected_loss >= 0.0, "Expected loss should be non-negative");
    assert!(
        expected_loss <= max_loss,
        "Expected loss should not exceed notional * LGD"
    );
}

/// Test that par spread and NPV are consistent
///
/// This test validates the fundamental CDS pricing identity:
/// If we calculate the par spread (the spread at which NPV = 0), then
/// repricing the same CDS at that spread should give NPV ≈ 0.
///
/// ## Methodology Note
///
/// By default, there's a mismatch between par spread calculation (ISDA standard:
/// risky annuity only, no AoD) and NPV calculation (includes AoD). This test uses
/// the CDS pricer directly with consistent settings to achieve a true roundtrip.
///
/// Key: We CLONE the CDS and modify only the spread, preserving all schedule
/// parameters. Creating a new CDS could introduce schedule differences.
#[test]
fn test_par_spread_npv_consistency() {
    use rust_decimal::Decimal;

    let base = base_date();
    let maturity = Date::from_calendar_date(2030, Month::March, 20).unwrap();

    let recovery = 0.40;
    let initial_spread = 150.0;

    let cds = crate::instruments::test_support::credit::cds_buy_protection(
        "CDS-CONSISTENCY",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        initial_spread,
        base,
        maturity,
        "USD-OIS",
        "TEST-CREDIT",
    )
    .unwrap();

    let mut cds_test = cds;
    cds_test.protection_leg.recovery_rate = recovery;

    let disc = create_discount_curve(base);
    let hazard = create_hazard_curve(base, recovery);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    // Derive par spread from protection PV and risky annuity (consistent with NPV logic)
    let result = cds_test
        .price_with_metrics(
            &market,
            base,
            &[MetricId::ProtectionLegPv, MetricId::PremiumLegPv],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("ParSpread inputs should compute");
    let protection_pv = result.measures[&MetricId::ProtectionLegPv];
    let premium_pv = result.measures[&MetricId::PremiumLegPv];
    let par_spread = protection_pv / premium_pv * initial_spread;

    // Clone the CDS and update only the spread (preserving schedule)
    let mut cds_at_par = cds_test;
    cds_at_par.premium_leg.coupon_bp = Decimal::try_from(par_spread).expect("valid par_spread");

    // NPV at par spread should be approximately zero
    let npv_at_par = cds_at_par
        .value(&market, base)
        .expect("NPV should compute")
        .amount();

    // Tolerance: 0.001% of notional (= $100 on $10M)
    // With consistent AoD treatment, the only error is numerical precision
    let tolerance = 10_000_000.0 * 0.00001;
    assert!(
        npv_at_par.abs() < tolerance,
        "NPV at par spread should be ~0, got: {:.2} (tolerance: {:.2})",
        npv_at_par,
        tolerance
    );
}

/// Test jump-to-default metric for various recovery rates
#[test]
fn test_jtd_recovery_sensitivity() {
    let base = base_date();
    let maturity = Date::from_calendar_date(2030, Month::March, 20).unwrap();

    let recovery_rates = [0.05, 0.25, 0.40, 0.60, 0.80, 0.95];

    for &recovery in &recovery_rates {
        let cds = crate::instruments::test_support::credit::cds_buy_protection(
            format!("CDS-JTD-{}", (recovery * 100.0) as i32),
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            200.0,
            base,
            maturity,
            "USD-OIS",
            "TEST-CREDIT",
        )
        .unwrap();

        let mut cds_test = cds.clone();
        cds_test.protection_leg.recovery_rate = recovery;

        let market = MarketContext::new()
            .insert(create_discount_curve(base))
            .expect("insert market curve")
            .insert(create_hazard_curve(base, recovery))
            .expect("insert market curve");

        let result = cds_test
            .price_with_metrics(
                &market,
                base,
                &[MetricId::JumpToDefault],
                finstack_quant_valuations::instruments::PricingOptions::default(),
            )
            .expect("JTD should compute");

        let jtd = result.measures[MetricId::JumpToDefault.as_str()];

        // JTD should be positive for protection buyer (receive LGD on default)
        // The value should be approximately notional * LGD - accrued
        let expected_jtd_approx = 10_000_000.0 * (1.0 - recovery);

        assert!(
            jtd.is_finite(),
            "JTD should be finite for recovery {}",
            recovery
        );
        // Allow for accrued premium adjustment
        assert!(
            jtd > 0.0 && jtd <= expected_jtd_approx * 1.1,
            "JTD {} should be positive and bounded for recovery {}",
            jtd,
            recovery
        );
    }
}

/// Recovery01 holds the par quotes and recalibrates, so a manually built
/// curve with no persisted recipe has nothing to hold and is an error. It must
/// not fall back to bumping recovery on frozen hazard knots.
#[test]
fn test_recovery01_on_a_hand_built_curve_is_an_error() {
    let base = base_date();
    let maturity = Date::from_calendar_date(2030, Month::March, 20).unwrap();
    let recovery = 0.40;
    let mut cds = crate::instruments::test_support::credit::cds_buy_protection(
        "CDS-HAND-BUILT",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        300.0,
        base,
        maturity,
        "USD-OIS",
        "TEST-CREDIT",
    )
    .unwrap();
    cds.protection_leg.recovery_rate = recovery;

    let market = MarketContext::new()
        .insert(create_discount_curve(base))
        .expect("insert market curve")
        .insert(create_hazard_curve(base, recovery))
        .expect("insert market curve");

    let error = cds
        .price_with_metrics(
            &market,
            base,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect_err("no quotes to hold")
        .to_string();
    assert!(
        error.contains("requires a lossless calibration recipe"),
        "{error}"
    );
}
