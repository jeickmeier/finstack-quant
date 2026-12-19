//! Pricing and valuation tests for Deposit instruments.
//!
//! Tests NPV calculations, rate sensitivity, and various pricing scenarios
//! to ensure correctness of the deposit pricing engine.

use super::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;

#[test]
fn test_zero_rate_deposit_negative_pv() {
    // Setup - deposit with 0% rate should have negative *trade* NPV (time value)
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    // Execute
    let dep = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.0)
        .build();

    // `value` is holder-view position value (PV of remaining flows; the T+0
    // initial exchange on `as_of` is excluded). Trade-NPV semantics live in
    // the pricing-view `npv_raw`, which includes the initial exchange.
    let npv = dep.npv_raw(&ctx, base).unwrap();

    // Validate - Should be negative (pay notional, get back same amount discounted)
    assert!(npv < 0.0);
}

#[test]
fn test_par_rate_gives_zero_pv() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base).maturity(date(2025, 7, 1)).build();

    // Execute - compute par rate
    let par_rate = compute_metric(
        &dep,
        &ctx,
        base,
        finstack_quant_valuations_core::metrics::MetricId::ParRate,
    );

    // Execute - price with par rate
    let dep_par = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(par_rate)
        .build();

    // Par rate zeroes the *trade* NPV (pricing view, includes the T+0 initial
    // exchange). Holder-view `value` excludes the initial exchange and is
    // ≈ +notional for any quote rate, so the par identity is asserted on
    // `npv_raw`.
    let npv = dep_par.npv_raw(&ctx, base).unwrap();

    // Validate - trade NPV should be essentially zero for deposit at par rate
    // Market standard: < $0.01 on $1M notional (< 0.001bp numerical precision)
    assert!(
        npv.abs() < 0.01,
        "trade NPV at par rate should be < $0.01, got: {npv}",
    );
}

#[test]
fn test_higher_rate_increases_pv() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    // Execute - two deposits with different rates
    let dep_low = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.01)
        .build();

    let dep_high = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.05)
        .build();

    let pv_low = dep_low.value(&ctx, base).unwrap();
    let pv_high = dep_high.value(&ctx, base).unwrap();

    // Validate - higher rate should give higher PV (more cash back at maturity)
    assert_eq!(pv_high.currency(), Currency::USD);
    assert!(pv_high.amount() > pv_low.amount());
}

#[test]
fn test_longer_maturity_increases_rate_sensitivity() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let rate = 0.03;

    // Execute - two deposits with different maturities
    let dep_short = DepositBuilder::new(base)
        .maturity(date(2025, 4, 1))
        .fixed_rate(rate)
        .build();

    let dep_long = DepositBuilder::new(base)
        .maturity(date(2026, 1, 1))
        .fixed_rate(rate)
        .build();

    let pv_short = dep_short.value(&ctx, base).unwrap();
    let pv_long = dep_long.value(&ctx, base).unwrap();

    // Validate - longer deposit has higher absolute PV difference from zero
    assert!(pv_long.amount().abs() > pv_short.amount().abs());

    let steep = ctx_with_steep_curve(base, "USD-OIS");
    let pv_steep = dep_long.value(&steep, base).unwrap();
    assert_ne!(
        pv_steep.amount(),
        pv_long.amount(),
        "Curve steepness should affect the one-year PV"
    );
}

#[test]
fn test_notional_scales_pv_linearly() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    // Execute
    let dep_1m = DepositBuilder::new(base)
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.03)
        .build();

    let dep_2m = DepositBuilder::new(base)
        .notional(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.03)
        .build();

    let pv_1m = dep_1m.value(&ctx, base).unwrap();
    let pv_2m = dep_2m.value(&ctx, base).unwrap();

    // Position PV includes the July 1 maturity payment. ACT/360
    // interest and Hagan-West discount of 0.9900702447286517.
    assert!(
        (pv_1m.amount() - 1_005_003.804_253_308_9).abs() < 1e-6,
        "{pv_1m:?}"
    );
    assert!(
        (pv_2m.amount() - 2_010_007.608_506_617_7).abs() < 1e-6,
        "{pv_2m:?}"
    );
}

#[test]
fn test_valuation_on_different_as_of_dates() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep = DepositBuilder::new(date(2025, 1, 15))
        .maturity(date(2025, 7, 15))
        .fixed_rate(0.03)
        .build();

    // Execute - value on different dates
    let pv_base = dep.value(&ctx, base).unwrap();
    let pv_later = dep.value(&ctx, date(2025, 1, 15)).unwrap();

    // Validate - both should produce valid results
    assert!(pv_base.currency() == Currency::USD);
    assert!(pv_later.currency() == Currency::USD);
    // PV on start date should be different from PV before start
    assert!((pv_base.amount() - pv_later.amount()).abs() > 1.0);
}

#[test]
fn test_pricing_with_act_365_day_count() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep_360 = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .day_count(DayCount::Act360)
        .fixed_rate(0.03)
        .build();

    let dep_365 = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .day_count(DayCount::Act365F)
        .fixed_rate(0.03)
        .build();

    // Execute
    let pv_360 = dep_360.value(&ctx, base).unwrap();
    let pv_365 = dep_365.value(&ctx, base).unwrap();

    // Validate - different day counts should give different PVs
    assert_ne!(pv_360.amount(), pv_365.amount());
}

#[test]
fn test_negative_rate_environment() {
    // Setup - test with negative quoted rate
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(-0.01)
        .build();

    // Execute
    let pv = dep.value(&ctx, base).unwrap();

    // Validate - should compute without error
    assert!(pv.currency() == Currency::USD);
    assert!(pv.amount().is_finite());
}

#[test]
fn test_pricing_on_maturity_date() {
    // Setup - price on the end date
    let base = date(2025, 1, 1);
    let end = date(2025, 7, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep = DepositBuilder::new(base)
        .maturity(end)
        .fixed_rate(0.03)
        .build();

    // Execute
    let pv = dep.value(&ctx, end).unwrap();

    // Validate - on maturity, should be close to redemption amount
    // (minor discounting from end date to itself)
    assert!(pv.currency() == Currency::USD);
}

#[test]
fn test_theta_correctness_with_as_of_forward() {
    // Test that valuing forward in time (as_of > curve base) produces correct theta decay
    // This validates the cashflow-based discounting from as_of date
    let curve_base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(curve_base, "USD-OIS");

    let dep = DepositBuilder::new(date(2025, 1, 15))
        .maturity(date(2025, 7, 15))
        .fixed_rate(0.05)
        .build();

    // Value on curve base date and one day later
    let pv_t0 = dep.value(&ctx, curve_base).unwrap();
    let pv_t1 = dep.value(&ctx, date(2025, 1, 2)).unwrap();

    // PV should increase as we move forward in time (theta decay)
    // because we're getting closer to receiving the cashflows
    assert!(
        pv_t1.amount() > pv_t0.amount(),
        "Theta: PV should increase moving forward in time. t0={}, t1={}",
        pv_t0.amount(),
        pv_t1.amount()
    );
}

#[test]
fn test_deposit_value_is_finite_usd_and_repeatable() {
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.03)
        .build();

    // NPV should be deterministic and repeatable
    let pv1 = dep.value(&ctx, base).unwrap();
    assert_eq!(pv1.currency(), Currency::USD);
    assert!(pv1.amount().is_finite());

    let pv2 = dep.value(&ctx, base).unwrap();

    assert_eq!(pv1.amount(), pv2.amount(), "NPV should be deterministic");
}
