//! Tree convergence tests for convertible bond pricing.
//!
//! Verifies that the binomial tree pricer converges to a stable value as
//! the number of tree steps increases.
//!
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;
use finstack_quant_valuations_fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use time::Month;

use super::fixtures::with_tree_steps;

/// Create a simple convertible bond for convergence testing.
///
/// Parameters chosen for numerical stability:
/// - 5Y maturity (sufficient for tree to demonstrate convergence)
/// - 5% coupon (typical for convertible)
/// - 10:1 conversion ratio (ATM conversion at $100 spot)
fn create_test_convertible() -> ConvertibleBond {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let conversion_spec = ConversionSpec {
        ratio: Some(10.0), // 10 shares per $1000 bond → conversion price = $100
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                // 5% coupon
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    ConvertibleBond {
        id: "CONV-TEST".to_string().into(),
        notional: Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        issue_date: issue,
        maturity,
        settlement_days: None,
        quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "EQUITY".into(),
        vol_surface_id: "EQUITY-VOL".into(),
        div_yield_id: Some("EQUITY-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
            fixed_coupon,
        ),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Create a market context with flat curves for deterministic testing.
///
/// Parameters:
/// - 5% discount rate (flat curve)
/// - $100 spot price (ATM for 10:1 conversion ratio)
/// - 25% implied volatility
/// - 2% dividend yield
fn create_test_market(base_date: Date) -> MarketContext {
    let discount_curve = DiscountCurve::flat("USD-OIS", base_date, 0.05, DayCount::Act365F)
        .expect("flat discount curve");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price(
            "EQUITY",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        ) // ATM
        .insert_price(
            "EQUITY-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        ) // 25% vol
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        ) // 2% div yield
}

#[test]
fn dated_coupons_preserve_the_minimum_aligned_resolution() {
    let bond = create_test_convertible();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = create_test_market(as_of);

    // Independent NumPy CRR with flat 5%, dated ACT/365F coupons and
    // zero-mean exercise correction. Coupons vest at accrual end and
    // retain Following payment dates. USD 1e-7 covers rollback roundoff.
    // The default requests 200 steps, which aligns to 1,826 daily nodes.
    let default_price = price_convertible_bond(&bond, &market, as_of)
        .expect("standard tree")
        .amount();
    assert!(
        (default_price - 1_252.668_223_267_179_7).abs() < 1e-7,
        "{default_price}"
    );
    for (steps, reference) in [
        (100, 1_252.668_223_267_179_7),
        (1_826, 1_252.668_223_267_179_7),
        (1_827, 1_252.665_747_156_991),
        (3_652, 1_252.665_747_156_991),
    ] {
        let actual = price_convertible_bond(&with_tree_steps(&bond, steps), &market, as_of)
            .expect("tree price")
            .amount();
        assert!(
            (actual - reference).abs() < 1e-7,
            "steps={steps}, price={actual}"
        );
    }
}

#[test]
fn zero_coupon_without_dividends_converges_to_the_european_limit() {
    let mut bond = create_test_convertible();
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");
    bond.div_yield_id = None;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = create_test_market(as_of);

    // Early conversion has no benefit with no dividends and positive rates.
    // Independent Black-Scholes call plus discounted redemption at 5%,
    // T=1826/365, spot and strike 100, vol 25%, scaled by ten shares.
    let limit = 1_103.840_779_582_712;
    for (steps, max_error) in [(100, 0.1), (200, 0.05), (400, 0.025), (1000, 0.01)] {
        let price = price_convertible_bond(&with_tree_steps(&bond, steps), &market, as_of)
            .expect("tree price")
            .amount();
        assert!((price - limit).abs() < max_error, "{steps}: {price}");
    }
}
