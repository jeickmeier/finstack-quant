//! Embedded options tests for convertible bonds.
//!
//! Tests call and put features:
//! - Issuer call options (early redemption)
//! - Holder put options (early redemption)
//! - Combined call/put schedules
//! - Multiple calls/puts
//! - Option impact on pricing
//!
//! Independent NumPy 2.5.5 rollback: 200 CRR steps, 25% volatility,
//! linear USD-OIS factors and QuantLib 1.44.1 ACT/365F coupons. Include
//! accrued in cash bounds and correct the remaining conversion crossing
//! after the cash cap and floor (records 02/17). USD 1e-8 covers roundoff.

use super::fixtures::*;
use finstack_quant_core::dates::Date;
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;
use time::Month;

#[test]
fn test_callable_caps_upside() {
    let call_date = dates::mid_date();
    let bond_callable = create_callable_convertible(call_date, 102.0);
    let bond_plain = create_standard_convertible();
    let market = create_market_context();

    let price_callable =
        price_convertible_bond(&bond_callable, &market, dates::base_date()).unwrap();

    let price_plain = price_convertible_bond(&bond_plain, &market, dates::base_date()).unwrap();
    assert!(
        (price_callable.amount() - 1_583.869_747_620_323_3).abs() < 1e-8,
        "{:?}",
        price_callable.amount()
    );
    assert!(
        (price_plain.amount() - 1664.7215143197268).abs() < 1e-8,
        "{:?}",
        price_plain.amount()
    );
}

#[test]
fn test_puttable_convertible_bond() {
    let put_date = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    let bond = create_puttable_convertible(put_date, 98.0);
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1664.7215143197268).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_puttable_increases_value() {
    let put_date = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    let put_price_pct = 98.0;
    let bond_puttable = create_puttable_convertible(put_date, put_price_pct);
    let bond_plain = create_standard_convertible();

    // At this spot the 98 put is inactive. The 108 put is active.
    let market = create_market_context_with_params(
        market_params::SPOT_LOW,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );

    let price_puttable =
        price_convertible_bond(&bond_puttable, &market, dates::base_date()).unwrap();

    let price_plain = price_convertible_bond(&bond_plain, &market, dates::base_date()).unwrap();
    assert!(
        (price_puttable.amount() - 1123.0841900606677).abs() < 1e-8,
        "{:?}",
        price_puttable.amount()
    );
    assert!(
        (price_plain.amount() - 1123.0841900606677).abs() < 1e-8,
        "{:?}",
        price_plain.amount()
    );
    // Friday settlement in 2027 versus Monday settlement after the Sunday
    // grid date in 2028. Each ACT/365F coupon enters the CRR strip once.
    for (year, expected) in [
        (2027, 1_133.158_044_354_458_5),
        (2028, 1_151.159_067_661_874_6),
    ] {
        let exercise = Date::from_calendar_date(year, Month::January, 1).unwrap();
        let active = create_puttable_convertible(exercise, 108.0);
        let price =
            price_convertible_bond(&active, &market, dates::base_date()).expect("active put");
        assert!(
            (price.amount() - expected).abs() < 1e-8,
            "{year}: {price:?}"
        );
    }
}

#[test]
fn test_combined_call_put_bounded() {
    let call_date = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    let put_date = Date::from_calendar_date(2027, Month::January, 1).unwrap();

    let bond = create_callable_puttable_convertible(call_date, 103.0, put_date, 97.0);
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1_604.760_747_260_694_6).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_multiple_call_dates() {
    let mut bond = create_standard_convertible();

    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
        price_pct_of_par: 105.0,
        make_whole: None,
    });
    call_put.calls.push(CallPut {
        start: Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        price_pct_of_par: 103.0,
        make_whole: None,
    });
    call_put.calls.push(CallPut {
        start: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        price_pct_of_par: 101.0,
        make_whole: None,
    });

    bond.call_put = Some(call_put);

    let market = create_market_context();
    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1_570.060_971_657_118_4).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_overlapping_call_windows_order_invariant() {
    // Regression test: overlapping call windows (step-down calls) must be mapped
    // as the issuer's optimal call at each step (min call price), independent
    // of input ordering.
    let mut bond_a = create_standard_convertible();
    let mut bond_b = create_standard_convertible();

    let mut schedule_a = CallPutSchedule::default();
    // Higher call price window (starts earlier, overlaps later window)
    schedule_a.calls.push(CallPut {
        start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        price_pct_of_par: 105.0,
        make_whole: None,
    });
    // Step-down to cheaper call later, overlapping 2028-2029
    schedule_a.calls.push(CallPut {
        start: Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        price_pct_of_par: 101.0,
        make_whole: None,
    });
    bond_a.call_put = Some(schedule_a);

    let mut schedule_b = CallPutSchedule::default();
    // Same two windows but reversed insertion order
    schedule_b.calls.push(CallPut {
        start: Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        price_pct_of_par: 101.0,
        make_whole: None,
    });
    schedule_b.calls.push(CallPut {
        start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        price_pct_of_par: 105.0,
        make_whole: None,
    });
    bond_b.call_put = Some(schedule_b);

    // Use low spot so conversion is out-of-the-money and call price level matters.
    let market = create_market_context_with_params(
        market_params::SPOT_LOW,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );

    let price_a = price_convertible_bond(&bond_a, &market, dates::base_date()).unwrap();
    let price_b = price_convertible_bond(&bond_b, &market, dates::base_date()).unwrap();
    assert!(
        (price_a.amount() - 1_077.862_478_538_707_6).abs() < 1e-8,
        "{:?}",
        price_a.amount()
    );
    assert!(
        (price_b.amount() - 1_077.862_478_538_707_6).abs() < 1e-8,
        "{:?}",
        price_b.amount()
    );
}

#[test]
fn test_multiple_put_dates() {
    let mut bond = create_standard_convertible();

    let mut call_put = CallPutSchedule::default();
    call_put.puts.push(CallPut {
        start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
        price_pct_of_par: 98.0,
        make_whole: None,
    });
    call_put.puts.push(CallPut {
        start: Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        price_pct_of_par: 99.0,
        make_whole: None,
    });
    call_put.puts.push(CallPut {
        start: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        end: Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        price_pct_of_par: 100.0,
        make_whole: None,
    });

    bond.call_put = Some(call_put);

    let market = create_market_context();
    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1664.7215143197268).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_call_price_at_par() {
    let call_date = dates::mid_date();
    let bond = create_callable_convertible(call_date, 100.0); // At par
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1_580.111_495_041_134_7).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_call_price_at_premium() {
    let call_date = dates::mid_date();
    let bond = create_callable_convertible(call_date, 110.0); // At premium
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1_600.238_934_385_500_4).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_put_price_at_discount() {
    let put_date = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    let bond = create_puttable_convertible(put_date, 95.0); // At discount
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1664.7215143197268).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_call_before_conversion_window() {
    use finstack_quant_valuations_fixed_income::ConversionPolicy;

    let call_date = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    let window_start = Date::from_calendar_date(2027, Month::January, 1).unwrap();
    let window_end = Date::from_calendar_date(2029, Month::January, 1).unwrap();

    let mut bond = create_convertible_with_policy(ConversionPolicy::Window {
        start: window_start,
        end: window_end,
    });

    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: 102.0,
        make_whole: None,
    });
    bond.call_put = Some(call_put);

    let market = create_market_context();
    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1042.6107281291052).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_call_during_conversion_window() {
    use finstack_quant_valuations_fixed_income::ConversionPolicy;

    let call_date = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    let window_start = Date::from_calendar_date(2027, Month::January, 1).unwrap();
    let window_end = Date::from_calendar_date(2029, Month::January, 1).unwrap();

    let mut bond = create_convertible_with_policy(ConversionPolicy::Window {
        start: window_start,
        end: window_end,
    });

    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: 102.0,
        make_whole: None,
    });
    bond.call_put = Some(call_put);

    let market = create_market_context();
    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1_602.456_319_024_772_7).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}

#[test]
fn test_early_call_date() {
    let call_date = Date::from_calendar_date(2026, Month::January, 1).unwrap(); // Early call
    let bond = create_callable_convertible(call_date, 102.0);
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();

    // Early call should have more impact
    let bond_plain = create_standard_convertible();
    let price_plain = price_convertible_bond(&bond_plain, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1_526.778_751_024_911_6).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
    assert!(
        (price_plain.amount() - 1664.7215143197268).abs() < 1e-8,
        "{:?}",
        price_plain.amount()
    );
}

#[test]
fn test_late_put_date() {
    let put_date = Date::from_calendar_date(2029, Month::January, 1).unwrap(); // Late put
    let bond = create_puttable_convertible(put_date, 98.0);
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1664.7215143197268).abs() < 1e-8,
        "{:?}",
        price.amount()
    );
}
