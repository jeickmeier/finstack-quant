//! Unit tests for TRS shared pricing engine logic.
//!
//! Tests the common TrsEngine methods used by both equity and FI index TRS.

use crate::support::trs::*;
use crate::support::trs_market::*;
use finstack_quant_core::currency::Currency::USD;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::TrsEngine;

// Financing Leg PV Tests

#[test]
fn test_financing_leg_pv_increases_with_spread() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_low = TestEquityTrsBuilder::new().spread_bp(10.0).build();

    let trs_high = TestEquityTrsBuilder::new().spread_bp(100.0).build();

    // Act
    let pv_low = TrsEngine::pv_financing_leg(
        &trs_low.financing_leg,
        &trs_low.schedule,
        trs_low.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let pv_high = TrsEngine::pv_financing_leg(
        &trs_high.financing_leg,
        &trs_high.schedule,
        trs_high.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Assert
    assert!(
        pv_high.amount() > pv_low.amount(),
        "Higher spread should result in higher financing leg PV"
    );
}

#[test]
fn test_financing_leg_pv_scales_with_notional() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_1m = TestEquityTrsBuilder::new()
        .notional(Money::new(1_000_000.0, USD).expect("valid money fixture"))
        .build();

    let trs_5m = TestEquityTrsBuilder::new()
        .notional(Money::new(5_000_000.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let pv_1m = TrsEngine::pv_financing_leg(
        &trs_1m.financing_leg,
        &trs_1m.schedule,
        trs_1m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let pv_5m = TrsEngine::pv_financing_leg(
        &trs_5m.financing_leg,
        &trs_5m.schedule,
        trs_5m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // QuantLib 1.43 log-linear forwards and discounts for quarterly
    // ACT/360 term financing with a 25 bp spread.
    approx_eq(pv_1m.amount(), 23920.2027156975, TOLERANCE_CENTS, "USD 1m");
    approx_eq(pv_5m.amount(), 119601.013578487, TOLERANCE_CENTS, "USD 5m");
}

#[test]
fn test_financing_leg_pv_increases_with_tenor() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_6m = TestEquityTrsBuilder::new().tenor_months(6).build();

    let trs_24m = TestEquityTrsBuilder::new().tenor_months(24).build();

    // Act
    let pv_6m = TrsEngine::pv_financing_leg(
        &trs_6m.financing_leg,
        &trs_6m.schedule,
        trs_6m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let pv_24m = TrsEngine::pv_financing_leg(
        &trs_24m.financing_leg,
        &trs_24m.schedule,
        trs_24m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Assert
    assert!(
        pv_24m.amount() > pv_6m.amount(),
        "Longer tenor should result in higher financing leg PV"
    );
}

// Financing Annuity Tests

#[test]
fn test_financing_annuity_scales_with_notional() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_1m = TestEquityTrsBuilder::new()
        .notional(Money::new(1_000_000.0, USD).expect("valid money fixture"))
        .build();

    let trs_10m = TestEquityTrsBuilder::new()
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let annuity_1m = TrsEngine::financing_annuity(
        &trs_1m.financing_leg,
        &trs_1m.schedule,
        trs_1m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let annuity_10m = TrsEngine::financing_annuity(
        &trs_10m.financing_leg,
        &trs_10m.schedule,
        trs_10m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    assert!(annuity_10m > 0.0, "Financing annuity should be positive");
    approx_eq(
        annuity_1m,
        995683.574475514,
        TOLERANCE_CENTS,
        "USD 1m annuity",
    );
    approx_eq(
        annuity_10m,
        9956835.74475515,
        TOLERANCE_CENTS,
        "USD 10m annuity",
    );
}

#[test]
fn test_financing_annuity_independent_of_spread() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_low = TestEquityTrsBuilder::new().spread_bp(10.0).build();

    let trs_high = TestEquityTrsBuilder::new().spread_bp(200.0).build();

    // Act
    let annuity_low = TrsEngine::financing_annuity(
        &trs_low.financing_leg,
        &trs_low.schedule,
        trs_low.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let annuity_high = TrsEngine::financing_annuity(
        &trs_high.financing_leg,
        &trs_high.schedule,
        trs_high.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Assert - Annuity should not depend on spread (only on schedule and discounting)
    approx_eq(
        annuity_low,
        annuity_high,
        TOLERANCE_CENTS,
        "Annuity should be independent of financing spread",
    );
}

#[test]
fn test_financing_annuity_increases_with_tenor() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_3m = TestEquityTrsBuilder::new().tenor_months(3).build();

    let trs_12m = TestEquityTrsBuilder::new().tenor_months(12).build();

    let trs_36m = TestEquityTrsBuilder::new().tenor_months(36).build();

    // Act
    let annuity_3m = TrsEngine::financing_annuity(
        &trs_3m.financing_leg,
        &trs_3m.schedule,
        trs_3m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let annuity_12m = TrsEngine::financing_annuity(
        &trs_12m.financing_leg,
        &trs_12m.schedule,
        trs_12m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let annuity_36m = TrsEngine::financing_annuity(
        &trs_36m.financing_leg,
        &trs_36m.schedule,
        trs_36m.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let notional = trs_12m.notional.amount();
    assert_eq!(notional, 10_000_000.0);
    assert!(
        annuity_12m > 0.0 && annuity_12m <= 10_500_000.0,
        "One-year annuity {annuity_12m} should be in (0, {}]",
        10_500_000.0
    );

    // Assert - Should be monotonically increasing with tenor
    assert!(annuity_12m > annuity_3m);
    assert!(annuity_36m > annuity_12m);
}

// Relationship Tests: Annuity and Financing Leg PV

#[test]
fn test_financing_leg_pv_equals_annuity_times_rate_plus_spread() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let spread_bp = 50.0;

    let trs = TestEquityTrsBuilder::new().spread_bp(spread_bp).build();

    // Act
    let fin_pv = TrsEngine::pv_financing_leg(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    let annuity = TrsEngine::financing_annuity(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Also compute PV with zero spread to get forward rate component
    let trs_zero = TestEquityTrsBuilder::new().spread_bp(0.0).build();

    let fin_pv_zero = TrsEngine::pv_financing_leg(
        &trs_zero.financing_leg,
        &trs_zero.schedule,
        trs_zero.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    assert_eq!(fin_pv_zero.currency(), USD);
    assert!(
        fin_pv_zero.amount() > 0.0,
        "Zero-spread financing leg should have positive PV"
    );

    // USD 10m quarterly ACT/360. QuantLib 1.43 log-linear discounts
    // and term forwards, with the Jan 6 to Apr 7 rate on the front stub.
    // Values are USD per unit spread and USD at 0 and 50 bp.
    approx_eq(annuity, 9956835.74475515, TOLERANCE_CENTS, "annuity");
    approx_eq(
        fin_pv_zero.amount(),
        214309.937795087,
        0.5,
        "zero-spread PV",
    );
    approx_eq(fin_pv.amount(), 264094.116518862, 0.5, "50 bp PV");
}

// Edge Case Tests for Pricing Engine

#[test]
fn test_financing_leg_with_very_small_notional() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .notional(Money::new(100.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let fin_pv = TrsEngine::pv_financing_leg(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Assert
    assert!(fin_pv.amount() > 0.0);
    assert!(
        fin_pv.amount() < 10.0,
        "PV should be small for tiny notional"
    );
}

#[test]
fn test_financing_leg_with_large_notional() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .notional(Money::new(1_000_000_000.0, USD).expect("valid money fixture")) // $1B
        .build();

    // Act
    let fin_pv = TrsEngine::pv_financing_leg(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Assert
    assert!(fin_pv.amount().is_finite());
    assert!(
        fin_pv.amount() > 1_000_000.0,
        "PV should be significant for large notional"
    );
}

#[test]
fn test_financing_annuity_with_short_tenor() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().tenor_months(1).build();

    // Act
    let annuity = TrsEngine::financing_annuity(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Assert
    assert!(annuity > 0.0);
    assert!(annuity < 1_000_000.0, "Short tenor annuity should be small");
}

#[test]
fn test_financing_annuity_with_long_tenor() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .tenor_months(60) // 5 years
        .build();

    // Act
    let annuity = TrsEngine::financing_annuity(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        &market,
        as_of,
        false,
    )
    .unwrap();

    // Assert
    assert!(annuity > 0.0);
    assert!(
        annuity <= 55_000_000.0,
        "Long tenor annuity should be bounded"
    );
}
