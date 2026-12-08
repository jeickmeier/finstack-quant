//! Edge case and error handling tests for convertible bonds.
//!
//! Tests boundary conditions and error scenarios:
//! - Currency safety and mismatches
//! - Time mapping edge cases
//! - Matured bonds
//! - Missing/invalid market data
//! - Floating coupon handling
//! - Day count propagation
//! - Numerical stability

use super::fixtures::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;
use time::Month;

/// A convertible valued the day before issue. Its schedule opens with the
/// -1,000 purchase draw on the issue date, and the pre-issue PV includes it
/// (about 664.74 the day before issue against 1,664.71 on issue). The draw
/// leaves PV inside the one-day window, so it is period cash: theta is
/// PV(t1) - PV(t0) - 1,000, a roll of a few cents. Skipping the draw gave
/// 999.97, a notional-sized jump.
#[test]
fn pre_issue_theta_across_issue_date_counts_the_purchase_draw() {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;

    let mut bond = create_standard_convertible();
    bond.issue_date = Date::from_calendar_date(2025, Month::January, 3).unwrap();
    bond.maturity = Date::from_calendar_date(2030, Month::January, 3).unwrap();
    bond.metric_pricing_overrides.theta_period = Some(Tenor::parse("1D").expect("1D"));
    let market = create_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let result = bond
        .price_with_metrics(&market, as_of, &[MetricId::Theta], Default::default())
        .expect("pre-issue theta");
    let notional = bond.notional.amount();
    let (pv, theta) = (result.value.amount(), result.measures["theta"]);
    assert!(
        pv < 0.8 * notional,
        "pre-issue PV {pv} must include the -{notional} draw"
    );
    assert!(
        theta.abs() < 1.0,
        "one-day theta across issue {theta} on notional {notional}"
    );
}

#[test]
fn test_currency_safety_mismatch() {
    let bond = create_standard_convertible();
    let base_date = dates::base_date();

    // Create market with EUR instead of USD for equity
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (10.0, 0.741)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::new(150.0, Currency::EUR).expect("valid money fixture")),
        ) // EUR mismatch!
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        );

    // Should detect currency mismatch and fail
    let result = price_convertible_bond(&with_tree_steps(&bond, 20), &market, dates::base_date());
    assert!(
        result.is_err(),
        "Should fail on currency mismatch between bond and equity"
    );
}

#[test]
fn test_currency_consistency_with_unitless_spot() {
    let bond = create_standard_convertible();
    let market = create_market_context(); // Uses unitless spot

    let price =
        price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date()).unwrap();

    // Should work with unitless spot and return bond's currency
    assert_eq!(
        price.currency(),
        Currency::USD,
        "Should return bond's currency"
    );
}

#[test]
fn test_floating_coupon_with_reset_events() {
    let bond = create_floating_convertible();
    let market = create_floating_market_context();

    // Should handle floating coupons with reset events properly
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 20), &market, dates::base_date()).unwrap();

    assert!(
        price.amount().is_finite(),
        "Should handle floating coupons: {}",
        price.amount()
    );
}

#[test]
fn test_day_count_propagation_for_call_put() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};

    let issue = dates::issue();
    let maturity = dates::maturity_1y();
    let call_date = Date::from_calendar_date(2025, Month::July, 1).unwrap();

    let mut bond = create_standard_convertible();
    bond.issue_date = issue;
    bond.maturity = maturity;

    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: 101.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(call_put);

    let market = create_market_context();

    // Should use schedule day_count for mapping (not hardcoded)
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 10), &market, dates::base_date()).unwrap();
    assert!(
        price.amount().is_finite(),
        "Day count propagation should work"
    );
}

#[test]
fn test_short_maturity_bond() {
    let bond = create_floating_convertible(); // 1 year maturity
    let market = create_floating_market_context();

    let price =
        price_convertible_bond(&with_tree_steps(&bond, 20), &market, dates::base_date()).unwrap();

    assert!(
        price.amount() > 0.0 && price.amount().is_finite(),
        "Short maturity should work: {}",
        price.amount()
    );
}

#[test]
fn test_very_few_tree_steps() {
    let bond = create_standard_convertible();
    let market = create_market_context();

    // Test with minimum reasonable steps
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 3), &market, dates::base_date()).unwrap();

    assert!(
        price.amount() > 0.0 && price.amount().is_finite(),
        "Should work with few steps: {}",
        price.amount()
    );
}

#[test]
fn test_time_mapping_with_quarterly_coupons() {
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let issue = dates::issue();
    let maturity = dates::maturity_1y();

    let conversion_spec = finstack_quant_valuations_fixed_income::ConversionSpec {
        ratio: Some(bond_params::CONVERSION_RATIO),
        price: None,
        policy: finstack_quant_valuations_fixed_income::ConversionPolicy::Voluntary,
        anti_dilution: finstack_quant_valuations_fixed_income::AntiDilutionPolicy::None,
        dividend_adjustment: finstack_quant_valuations_fixed_income::DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::try_from(0.06).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::quarterly(),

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

    let bond = finstack_quant_valuations_fixed_income::convertible::ConvertibleBond {
        id: "TEST_QUARTERLY".to_string().into(),
        notional: Money::new(bond_params::NOTIONAL, Currency::USD).expect("valid money fixture"),
        issue_date: issue,
        maturity,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        settlement_days: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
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
    };

    let market = create_market_context();
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 10), &market, dates::base_date()).unwrap();

    assert!(
        price.amount() > 0.0,
        "Quarterly coupons with time mapping should work: {}",
        price.amount()
    );
}

#[test]
fn test_narrow_conversion_window_with_few_steps() {
    use finstack_quant_valuations_fixed_income::ConversionPolicy;

    let window_start = Date::from_calendar_date(2027, Month::June, 1).unwrap();
    let window_end = Date::from_calendar_date(2027, Month::July, 1).unwrap();

    let bond = create_convertible_with_policy(ConversionPolicy::Window {
        start: window_start,
        end: window_end,
    });

    let market = create_market_context();

    // With few steps, window might map to single step
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 10), &market, dates::base_date()).unwrap();

    assert!(
        price.amount() > bond_params::NOTIONAL * 0.5,
        "Narrow window with few steps should work: {}",
        price.amount()
    );
}

#[test]
fn test_call_put_on_same_date() {
    use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};

    let option_date = dates::mid_date();

    let mut bond = create_standard_convertible();
    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: option_date,
        end: option_date,
        price_pct_of_par: 102.0,
        make_whole: None,
    });
    call_put.puts.push(CallPut {
        start: option_date,
        end: option_date,
        price_pct_of_par: 98.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(call_put);

    let market = create_market_context();

    // Should handle call and put on same date
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date()).unwrap();
    assert!(price.amount().is_finite(), "Same date call/put should work");
}

#[test]
fn test_call_put_at_maturity() {
    use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};

    let mut bond = create_standard_convertible();
    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: bond.maturity,
        end: bond.maturity,
        price_pct_of_par: 100.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(call_put);

    let market = create_market_context();

    // Call at maturity should work
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date()).unwrap();
    assert!(price.amount().is_finite(), "Call at maturity should work");
}

#[test]
fn test_call_put_before_issue() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};

    let mut bond = create_standard_convertible();
    let mut call_put = CallPutSchedule::default();

    // Call date before issue is an invalid economic contract.
    let before_issue = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    call_put.calls.push(CallPut {
        start: before_issue,
        end: before_issue,
        price_pct_of_par: 102.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(call_put);

    let market = create_market_context();

    let error = price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date())
        .expect_err("pre-issue call must be rejected");
    assert!(error.to_string().contains("outside instrument life"));
}

#[test]
fn test_call_put_after_maturity() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};

    let mut bond = create_standard_convertible();
    let mut call_put = CallPutSchedule::default();

    // Call date after maturity is an invalid economic contract.
    let after_maturity = Date::from_calendar_date(2031, Month::January, 1).unwrap();
    call_put.calls.push(CallPut {
        start: after_maturity,
        end: after_maturity,
        price_pct_of_par: 102.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(call_put);

    let market = create_market_context();

    let error = price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date())
        .expect_err("post-maturity call must be rejected");
    assert!(error.to_string().contains("outside instrument life"));
}

#[test]
fn test_zero_conversion_ratio() {
    use finstack_quant_valuations_fixed_income::{ConversionPolicy, ConversionSpec};

    let mut bond = create_standard_convertible();
    bond.conversion = ConversionSpec {
        ratio: Some(0.0),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: finstack_quant_valuations_fixed_income::AntiDilutionPolicy::None,
        dividend_adjustment: finstack_quant_valuations_fixed_income::DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let market = create_market_context();

    let error = price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date())
        .expect_err("zero conversion ratio must be rejected");
    assert!(error.to_string().contains("conversion ratio"));
}

#[test]
fn test_very_high_conversion_ratio() {
    use finstack_quant_valuations_fixed_income::{ConversionPolicy, ConversionSpec};

    let mut bond = create_standard_convertible();
    bond.conversion = ConversionSpec {
        ratio: Some(1000.0), // Very high conversion ratio
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: finstack_quant_valuations_fixed_income::AntiDilutionPolicy::None,
        dividend_adjustment: finstack_quant_valuations_fixed_income::DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let market = create_market_context();

    // Should handle high conversion ratio
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date()).unwrap();
    assert!(
        price.amount().is_finite() && price.amount() > 0.0,
        "Very high conversion ratio should work: {}",
        price.amount()
    );
}

#[test]
fn test_missing_underlying_equity() {
    let mut bond = create_standard_convertible();
    bond.spot_id = "".into(); // Empty spot id

    let market = create_market_context();

    // Should fail gracefully
    let result = price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date());
    assert!(result.is_err(), "Should fail with an empty spot_id");
}

#[test]
fn test_missing_volatility_data() {
    let bond = create_standard_convertible();

    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    let base_date = dates::base_date();
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (10.0, 0.741)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Market without volatility
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(150.0).expect("valid scalar"))
        // Missing volatility
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        );

    // Should fail due to missing volatility
    let result = price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date());
    assert!(result.is_err(), "Should fail with missing volatility data");
}

#[test]
fn test_missing_discount_curve() {
    let bond = create_standard_convertible();

    // Market without discount curve
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert_price("AAPL", MarketScalar::unitless(150.0).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        );

    // Should fail due to missing discount curve
    let result = price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date());
    assert!(result.is_err(), "Should fail with missing discount curve");
}

#[test]
fn test_numerical_stability_extreme_parameters() {
    let bond = create_standard_convertible();

    // Extreme but valid parameters
    let market = create_market_context_with_params(
        1000.0, // Very high spot
        0.90,   // Very high vol
        0.10,   // High dividend yield
    );

    let price =
        price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date()).unwrap();

    assert!(
        price.amount().is_finite() && !price.amount().is_nan(),
        "Should remain numerically stable with extreme parameters: {}",
        price.amount()
    );
}

#[test]
fn test_empty_call_put_schedule() {
    let mut bond = create_standard_convertible();
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(finstack_quant_valuations_fixed_income::bond::CallPutSchedule::default()); // Empty schedule

    let market = create_market_context();

    // Should work with empty call/put schedule
    let price =
        price_convertible_bond(&with_tree_steps(&bond, 50), &market, dates::base_date()).unwrap();
    assert!(price.amount() > 0.0, "Empty call/put schedule should work");
}

/// Theta's carry matches the tree's boundary: the tree leaves out a flow on the
/// valuation date, so carry does too, and buying the bond at issue is not income.
#[test]
fn test_theta_carry_leaves_out_issue_draw_and_coupon_on_valuation_date() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let bond = create_standard_convertible();
    let market = create_market_context();
    let carry = |as_of: Date| {
        bond.price_with_metrics(
            &market,
            as_of,
            &[MetricId::ThetaCarry],
            PricingOptions::default(),
        )
        .expect("theta carry")
        .measures["theta_carry"]
    };
    let coupon_date = Date::from_calendar_date(2025, Month::July, 1).expect("date");

    assert_eq!(carry(bond.issue_date), 0.0);
    assert_eq!(carry(coupon_date), 0.0);
    // The coupon falls inside the one-day horizon of the day before.
    assert!(carry(coupon_date.previous_day().expect("date")) > 0.0);
}
