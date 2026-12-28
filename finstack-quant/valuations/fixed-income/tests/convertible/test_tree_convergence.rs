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
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            // 5% coupon
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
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
fn test_tree_convergence_binomial() {
    let bond = create_test_convertible();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = create_test_market(as_of);

    // Offline NumPy 2.5.5 CRR with QuantLib 1.44.1 ACT/365F coupons,
    // flat 5%, calendar-rounded grid and zero-mean exercise correction.
    // Under records 02/17 the three weekend coupons vest at accrual end
    // (steps 600, 699, 899 at N=1000), discounted to Following payment.
    // USD 1e-7 covers floating-point rollback.
    // The standard tree has 200 steps. Check it without setting a grid.
    let default_price = price_convertible_bond(&bond, &market, as_of)
        .expect("standard tree")
        .amount();
    assert!(
        (default_price - 1_252.711_577_976_473).abs() < 1e-7,
        "{default_price}"
    );
    for (steps, reference) in [
        (100, 1_252.774_434_097_501),
        (200, 1_252.711_577_976_473),
        (400, 1_252.682_276_809_39),
        (500, 1_252.678_326_838_941),
        (1000, 1_252.672_913_571_298_3),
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

/// The lattice error shrinks as the grid refines, and the price settles.
///
/// Every quantity is a production tree price; the test only compares the
/// distances between them.
#[test]
fn test_tree_refinement_error_decreases_and_price_stabilizes() {
    let bond = create_test_convertible();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = create_test_market(as_of);
    let price = |steps| {
        price_convertible_bond(&with_tree_steps(&bond, steps), &market, as_of)
            .expect("tree price")
            .amount()
    };
    let (price_100, price_500, price_1000) = (price(100), price(500), price(1000));

    let error_100_500 = (price_500 - price_100).abs();
    let error_500_1000 = (price_1000 - price_500).abs();
    assert!(
        error_500_1000 < error_100_500,
        "refinement error should decrease: err(100->500)={error_100_500}, err(500->1000)={error_500_1000}"
    );
    // Asymptotic stability: the last refinement moves the price by under 0.1%.
    assert!(
        error_500_1000 < 0.001 * price_1000,
        "price should stabilize at N=1000: change={error_500_1000}, price={price_1000}"
    );
}

/// A binomial lattice converges at first order: halving the step size roughly
/// halves the distance to a finer reference price.
#[test]
fn test_convergence_rate_order_one() {
    let bond = create_test_convertible();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = create_test_market(as_of);
    let price = |steps| {
        price_convertible_bond(&with_tree_steps(&bond, steps), &market, as_of)
            .expect("tree price")
            .amount()
    };
    let (price_100, price_200, price_400) = (price(100), price(200), price(400));

    // The 400-step price is the reference for the two coarser grids.
    let error_100 = (price_100 - price_400).abs();
    let error_200 = (price_200 - price_400).abs();
    assert!(
        error_200 > 1e-6,
        "the 200-step error must be resolvable for the ratio to mean anything: {error_200}"
    );
    // O(1/N) gives a ratio of 3 against a 400-step reference (and 2 against
    // the limit); the band 1.2 to 6 rejects both stagnation and a wrong order.
    assert!(
        error_100 > 1.2 * error_200 && error_100 < 6.0 * error_200,
        "convergence ratio should be near 2 to 3 for O(1/N): err(100)={error_100}, err(200)={error_200}"
    );
}
