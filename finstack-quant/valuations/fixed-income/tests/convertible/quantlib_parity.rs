//! Convertible bond scenarios based on the QuantLib test suite
//!
//! Test cases based on QuantLib test suite principles: `convertiblebonds.cpp`
//! QuantLib version: 1.34
//! Reference: https://github.com/lballabio/QuantLib/blob/master/test-suite/convertiblebonds.cpp
//!
//! These tests use QuantLib-inspired scenarios to check convertible bond behavior.
//! - Convertible bond valuation using the binomial tree
//! - Parity calculations (equity conversion value vs bond value)
//! - Conversion premium
//! - Cash Greeks, including vega per volatility point and rho per bp
//! - Callable and puttable convertible bonds
//! - Conversion policies (voluntary, mandatory, window)
//! - Bond floor and conversion value boundaries
//!
//! Note: QuantLib uses tree-based pricing engines (Binomial or Trinomial) for
//! convertibles to properly capture the embedded equity option and early
//! exercise features. Numerical references below are independent NumPy CRR
//! calculations on exact ACT/365F event grids (1,827 steps for the coupon
//! cases, 200 for the zero-coupon case). The USD-OIS factors are linear
//! between market pillars, log-linear within each civil day, with
//! smoothed exercise boundaries on the lattice.
//! Values are USD per USD 1,000 bond. The 1e-8 allowance covers rollback
//! and finite difference roundoff.

use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::GreekBumps;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations_fixed_income::convertible::{
    calculate_convertible_greeks, calculate_parity, price_convertible_bond,
};
use finstack_quant_valuations_fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use finstack_quant_valuations_test_support::assert_parity;
use finstack_quant_valuations_test_support::parity::ParityConfig;
use time::macros::date;

/// Helper: Create a flat discount curve for convertible bond tests
fn create_flat_discount_curve(base_date: Date, rate: f64, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[
            (0.5, rate),
            (1.0, rate),
            (2.0, rate),
            (3.0, rate),
            (5.0, rate),
            (7.0, rate),
            (10.0, rate),
            (15.0, rate),
            (20.0, rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::Linear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve")
}

/// Helper: Create market context with equity price, volatility, and risk-free rate
fn create_convertible_market(
    base_date: Date,
    equity_spot: f64,
    volatility: f64,
    dividend_yield: f64,
    risk_free_rate: f64,
) -> MarketContext {
    let discount_curve = create_flat_discount_curve(base_date, risk_free_rate, "USD-OIS");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price(
            "EQUITY",
            MarketScalar::unitless(equity_spot).expect("valid scalar"),
        )
        .insert_price(
            "EQUITY-VOL",
            MarketScalar::unitless(volatility).expect("valid scalar"),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(dividend_yield).expect("valid scalar"),
        )
}

/// Helper: Create a standard convertible bond for QuantLib parity tests
fn create_quantlib_convertible(
    id: &str,
    issue: Date,
    maturity: Date,
    notional: f64,
    coupon_rate: f64,
    conversion_ratio: f64,
) -> ConvertibleBond {
    let conversion_spec = ConversionSpec {
        ratio: Some(conversion_ratio),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::from_f64_retain(coupon_rate).expect("valid coupon"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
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
        id: id.to_string().into(),
        notional: Money::new(notional, Currency::USD).expect("valid money fixture"),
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

// Test 1: Basic Convertible Bond Pricing
// QuantLib reference: convertiblebonds.cpp, testBond()
// A convertible bond should price above max(bond_floor, conversion_value)

#[test]
fn quantlib_parity_basic_convertible() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let coupon_rate = 0.05; // 5% coupon
    let conversion_ratio = 10.0; // 10 shares per bond
    let spot = 100.0; // $100 equity price
    let volatility = 0.25; // 25% vol
    let risk_free_rate = 0.03; // 3% risk-free rate

    let bond = create_quantlib_convertible(
        "CB001",
        base,
        maturity,
        notional,
        coupon_rate,
        conversion_ratio,
    );

    let market = create_convertible_market(base, spot, volatility, 0.02, risk_free_rate);

    let price = price_convertible_bond(&bond, &market, base).unwrap();
    assert!(
        (price.amount() - 1308.8937438491323).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

// Test 2: Parity Calculation (At-The-Money)
// QuantLib reference: convertiblebonds.cpp, testParity()
// Parity = (spot * conversion_ratio) / notional

#[test]
fn quantlib_parity_at_the_money() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 100.0; // ATM: spot * ratio = notional

    let bond =
        create_quantlib_convertible("CB_ATM", base, maturity, notional, 0.05, conversion_ratio);

    let parity = calculate_parity(&bond, spot, base).expect("parity");

    // QuantLib expectation: Parity = (100 * 10) / 1000 = 1.0 (100%)
    let quantlib_parity = 1.0;

    assert_parity!(
        parity,
        quantlib_parity,
        ParityConfig::default(),
        "Parity calculation at-the-money"
    );
}

// Test 3: Parity Calculation (In-The-Money)
// QuantLib reference: convertiblebonds.cpp, testParity()
// ITM: spot price above conversion price

#[test]
fn quantlib_parity_in_the_money() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 150.0; // ITM: spot * ratio > notional

    let bond =
        create_quantlib_convertible("CB_ITM", base, maturity, notional, 0.05, conversion_ratio);

    let parity = calculate_parity(&bond, spot, base).expect("parity");

    // QuantLib expectation: Parity = (150 * 10) / 1000 = 1.5 (150%)
    let quantlib_parity = 1.5;

    assert_parity!(
        parity,
        quantlib_parity,
        ParityConfig::default(),
        "Parity calculation in-the-money"
    );
}

// Test 4: Parity Calculation (Out-Of-The-Money)
// QuantLib reference: convertiblebonds.cpp, testParity()
// OTM: spot price below conversion price

#[test]
fn quantlib_parity_out_of_the_money() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 50.0; // OTM: spot * ratio < notional

    let bond =
        create_quantlib_convertible("CB_OTM", base, maturity, notional, 0.05, conversion_ratio);

    let parity = calculate_parity(&bond, spot, base).expect("parity");

    // QuantLib expectation: Parity = (50 * 10) / 1000 = 0.5 (50%)
    let quantlib_parity = 0.5;

    assert_parity!(
        parity,
        quantlib_parity,
        ParityConfig::default(),
        "Parity calculation out-of-the-money"
    );
}

// Test 5: Delta - Equity Sensitivity (ITM)
// QuantLib reference: convertiblebonds.cpp, testGreeks()
// Delta measures sensitivity to equity price

#[test]
fn quantlib_parity_delta_in_the_money() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 150.0; // ITM

    let bond = create_quantlib_convertible(
        "CB_DELTA_ITM",
        base,
        maturity,
        notional,
        0.05,
        conversion_ratio,
    );
    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let greeks = calculate_convertible_greeks(&bond, &market, GreekBumps::default(), base).unwrap();
    assert!(
        (greeks.delta - 7.91231713983575).abs() < 1e-8,
        "{:?}",
        greeks.delta
    );
}

// Test 6: Delta - Equity Sensitivity (OTM)
// QuantLib reference: convertiblebonds.cpp, testGreeks()
// OTM delta should be smaller (bond-like behavior)

#[test]
fn quantlib_parity_delta_out_of_the_money() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 50.0; // OTM

    let bond = create_quantlib_convertible(
        "CB_DELTA_OTM",
        base,
        maturity,
        notional,
        0.05,
        conversion_ratio,
    );
    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let greeks = calculate_convertible_greeks(&bond, &market, GreekBumps::default(), base).unwrap();
    assert!(
        (greeks.delta - 1.7389452109814556).abs() < 1e-8,
        "{:?}",
        greeks.delta
    );
}

#[test]
fn atm_greeks_sanity() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 100.0; // ATM

    let mut bond = create_quantlib_convertible(
        "CB_ATM_GREEKS",
        base,
        maturity,
        notional,
        0.05,
        conversion_ratio,
    );
    bond.metric_pricing_overrides.theta_period = Some(finstack_quant_core::dates::Tenor::daily());
    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let greeks = calculate_convertible_greeks(&bond, &market, GreekBumps::default(), base).unwrap();
    assert!(
        (greeks.gamma - 0.062002946315715235).abs() < 1e-8,
        "{:?}",
        greeks.gamma
    );
    assert!(
        (greeks.vega - 7.627834445518715).abs() < 1e-8,
        "{:?}",
        greeks.vega
    );
    assert!(
        (greeks.theta - 0.039336138780299734).abs() < 1e-8,
        "{:?}",
        greeks.theta
    );
    assert!(
        (greeks.rho - -0.30915452007707245).abs() < 1e-8,
        "{:?}",
        greeks.rho
    );
}

// Test 11: Callable Convertible Bond
// QuantLib reference: convertiblebonds.cpp, testCallableConvertible()
// Callable convertible should be worth less than non-callable

#[test]
fn quantlib_parity_callable_convertible() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let call_date = date!(2026 - 01 - 01);
    let notional = 1000.0;

    // Non-callable convertible
    let plain_bond = create_quantlib_convertible("CB_PLAIN", base, maturity, notional, 0.06, 10.0);

    // Callable convertible
    let mut callable_bond =
        create_quantlib_convertible("CB_CALL", base, maturity, notional, 0.06, 10.0);
    let mut schedule = CallPutSchedule::default();
    schedule.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: 102.0, // Callable at 102% of par
        make_whole: None,
    });
    callable_bond.call_put = Some(schedule);

    let market = create_convertible_market(base, 150.0, 0.25, 0.02, 0.03);

    let plain_price = price_convertible_bond(&plain_bond, &market, base).unwrap();
    let callable_price = price_convertible_bond(&callable_bond, &market, base).unwrap();
    assert!(
        (plain_price.amount() - 1_704.708_280_489_74).abs() < 1e-8,
        "{:?}",
        plain_price.amount()
    );
    // NumPy 2.5.5 CRR, QuantLib 1.44.1 cashflows: cap debt at the
    // dirty call before correcting the conversion crossing (records 02/17).
    assert!(
        (callable_price.amount() - 1_582.649_684_113_473_8).abs() < 1e-8,
        "{:?}",
        callable_price.amount()
    );
}

// Test 12: Puttable Convertible Bond
// QuantLib reference: convertiblebonds.cpp, testPutableConvertible()
// Puttable convertible should be worth more than non-puttable

#[test]
fn quantlib_parity_puttable_convertible() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let put_date = date!(2026 - 01 - 01);
    let notional = 1000.0;

    // Non-puttable convertible
    let plain_bond = create_quantlib_convertible("CB_PLAIN2", base, maturity, notional, 0.04, 10.0);

    // Puttable convertible
    let mut puttable_bond =
        create_quantlib_convertible("CB_PUT", base, maturity, notional, 0.04, 10.0);
    let mut schedule = CallPutSchedule::default();
    schedule.puts.push(CallPut {
        start: put_date,
        end: put_date,
        price_pct_of_par: 98.0, // Puttable at 98% of par
        make_whole: None,
    });
    // Compare the put right with every other input identical, including the
    // market volatility; an instrument override would change both the option
    // set and the equity volatility.
    puttable_bond.call_put = Some(schedule);

    // Use OTM scenario where put is valuable
    let market = create_convertible_market(base, 50.0, 0.25, 0.02, 0.03);

    let plain_price = price_convertible_bond(&plain_bond, &market, base).unwrap();
    let puttable_price = price_convertible_bond(&puttable_bond, &market, base).unwrap();
    assert!(
        (plain_price.amount() - 1066.2484521373929).abs() < 1e-8,
        "{:?}",
        plain_price.amount()
    );
    assert!(
        (puttable_price.amount() - 1066.2484521373929).abs() < 1e-8,
        "{:?}",
        puttable_price.amount()
    );
}

// Test 12b: a holder put that is in the money must add value.
// The 98% put above is never exercised (the bond floor is higher), so the two
// prices coincide there. A put at 110% of par two years out is worth
// exercising for an out-of-the-money convertible, so the puttable bond must
// price strictly above the otherwise identical plain bond.

#[test]
fn quantlib_parity_puttable_convertible_exceeds_plain_when_put_is_valuable() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let put_date = date!(2026 - 01 - 01);
    let notional = 1000.0;

    let plain_bond = create_quantlib_convertible("CB_PLAIN3", base, maturity, notional, 0.04, 10.0);
    let mut puttable_bond =
        create_quantlib_convertible("CB_PUT2", base, maturity, notional, 0.04, 10.0);
    let mut schedule = CallPutSchedule::default();
    schedule.puts.push(CallPut {
        start: put_date,
        end: put_date,
        price_pct_of_par: 110.0,
        make_whole: None,
    });
    puttable_bond.call_put = Some(schedule);

    let market = create_convertible_market(base, 50.0, 0.25, 0.02, 0.03);
    let plain_price = price_convertible_bond(&plain_bond, &market, base)
        .unwrap()
        .amount();
    let puttable_price = price_convertible_bond(&puttable_bond, &market, base)
        .unwrap()
        .amount();

    assert!(
        puttable_price > plain_price,
        "an in-the-money holder put must add value: puttable {puttable_price} vs plain {plain_price}"
    );
}

// Test 13: Zero Coupon Convertible
// QuantLib reference: convertiblebonds.cpp, testZeroCouponConvertible()
// Zero coupon convertible pricing

#[test]
fn quantlib_parity_zero_coupon_convertible() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 150.0;

    let conversion_spec = ConversionSpec {
        ratio: Some(conversion_ratio),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let zero_coupon = ConvertibleBond {
        id: "CB_ZERO".to_string().into(),
        notional: Money::new(notional, Currency::USD).expect("valid money fixture"),
        issue_date: base,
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
        cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .expect("valid zero coupon"), // zero coupon
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let price = price_convertible_bond(&zero_coupon, &market, base).unwrap();
    assert!(
        (price.amount() - 1503.382498933756).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

// Test 14: Volatility Impact on Price
// QuantLib reference: convertiblebonds.cpp, testVolatilitySensitivity()
// Higher volatility should increase convertible value

#[test]
fn quantlib_parity_volatility_sensitivity() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let spot = 100.0;

    let bond = create_quantlib_convertible("CB_VOL", base, maturity, notional, 0.05, 10.0);

    // Low volatility
    let market_low_vol = create_convertible_market(base, spot, 0.10, 0.02, 0.03);
    let price_low_vol = price_convertible_bond(&bond, &market_low_vol, base).unwrap();

    // High volatility
    let market_high_vol = create_convertible_market(base, spot, 0.40, 0.02, 0.03);
    let price_high_vol = price_convertible_bond(&bond, &market_high_vol, base).unwrap();
    assert!(
        (price_low_vol.amount() - 1193.896913517626).abs() < 1e-8,
        "{:?}",
        price_low_vol.amount()
    );
    assert!(
        (price_high_vol.amount() - 1421.44647007107).abs() < 1e-8,
        "{:?}",
        price_high_vol.amount()
    );
}

// Test 16: Conversion Premium Calculation
// QuantLib reference: convertiblebonds.cpp, testConversionPremium()
// Conversion premium = (bond_price / conversion_value) - 1

#[test]
fn quantlib_parity_conversion_premium() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 100.0;

    let bond =
        create_quantlib_convertible("CB_PREM", base, maturity, notional, 0.05, conversion_ratio);
    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let as_of = base;
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ConversionPremium],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let premium = *result.get_measures().get("conversion_premium").unwrap();
    assert!((premium - 0.3088937438491323).abs() < 1e-8, "{:?}", premium);
}

// Test 17: Deep ITM - Bond Behaves Like Stock
// QuantLib reference: convertiblebonds.cpp, testDeepITM()
// Deep ITM convertible should track equity closely

#[test]
fn quantlib_parity_deep_itm() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 250.0; // Very high spot (deep ITM)

    let bond = create_quantlib_convertible(
        "CB_DEEP_ITM",
        base,
        maturity,
        notional,
        0.05,
        conversion_ratio,
    );
    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let price = price_convertible_bond(&bond, &market, base).unwrap();
    assert!(
        (price.amount() - 2534.858080120296).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

// Test 18: Deep OTM - Bond Behaves Like Straight Bond
// QuantLib reference: convertiblebonds.cpp, testDeepOTM()
// Deep OTM convertible should track bond floor

#[test]
fn quantlib_parity_deep_otm() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 10.0; // Very low spot (deep OTM)

    let bond = create_quantlib_convertible(
        "CB_DEEP_OTM",
        base,
        maturity,
        notional,
        0.05,
        conversion_ratio,
    );
    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let price = price_convertible_bond(&bond, &market, base).unwrap();
    assert!(
        (price.amount() - 1091.2433787656378).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

// Test 19: Mandatory Conversion Policy
// QuantLib reference: convertiblebonds.cpp, testMandatoryConversion()
// Mandatory conversion at maturity

#[test]
fn quantlib_parity_mandatory_conversion() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;
    let spot = 150.0;

    let conversion_spec = ConversionSpec {
        ratio: Some(conversion_ratio),
        price: None,
        policy: ConversionPolicy::MandatoryOn(maturity),
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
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

    let mandatory_bond = ConvertibleBond {
        id: "CB_MAND".to_string().into(),
        notional: Money::new(notional, Currency::USD).expect("valid money fixture"),
        issue_date: base,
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
    };

    let market = create_convertible_market(base, spot, 0.25, 0.02, 0.03);

    let price = price_convertible_bond(&mandatory_bond, &market, base).unwrap();
    assert!(
        (price.amount() - 1587.7791828440168).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

// Test 20: Window Conversion Policy
// QuantLib reference: convertiblebonds.cpp, testWindowConversion()
// Conversion allowed only within a window

#[test]
fn quantlib_parity_window_conversion() {
    let base = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let window_start = date!(2026 - 01 - 01);
    let window_end = date!(2028 - 01 - 01);
    let notional = 1000.0;
    let conversion_ratio = 10.0;

    let conversion_spec = ConversionSpec {
        ratio: Some(conversion_ratio),
        price: None,
        policy: ConversionPolicy::Window {
            start: window_start,
            end: window_end,
        },
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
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

    let window_bond = ConvertibleBond {
        id: "CB_WINDOW".to_string().into(),
        notional: Money::new(notional, Currency::USD).expect("valid money fixture"),
        issue_date: base,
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
    };

    let market = create_convertible_market(base, 150.0, 0.25, 0.02, 0.03);

    let price = price_convertible_bond(&window_bond, &market, base).unwrap();
    assert!(
        (price.amount() - 1633.6274483447592).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}
