//! Floating rate projections, fixing policy, gearing, caps and floors.
//!
//! Forward controls use independently tabulated simple returns from continuous
//! deposits. A 1e-14 absolute rate budget covers factor and basis rounding.

use finstack_quant_cashflows::builder::{
    FloatingRateSpec, RateControls, calculate_floating_rate, observed_index_fixing,
    project_index_rate,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use time::Month;

#[test]
fn index_fixing_policy_requires_history_and_ignores_future_observations() {
    let past = Date::from_calendar_date(2025, Month::January, 3).expect("past");
    let as_of = Date::from_calendar_date(2025, Month::January, 6).expect("valuation");
    let future = Date::from_calendar_date(2025, Month::January, 7).expect("future");
    let complete = ScalarTimeSeries::new(
        "FIXING:TEST",
        vec![(past, 0.041), (as_of, 0.042), (future, 0.99)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("complete series with a future observation");
    let incomplete = ScalarTimeSeries::new(
        "FIXING:TEST",
        vec![(future, 0.99)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("no historical or valuation-day observation");
    for history in [None, Some(&incomplete)] {
        assert!(matches!(
            observed_index_fixing(past, history, "TEST", as_of, false),
            Err(finstack_quant_core::Error::Validation(_))
        ));
    }
    assert_eq!(
        observed_index_fixing(past, Some(&complete), "TEST", as_of, false).unwrap(),
        Some(0.041)
    );
    for history in [None, Some(&incomplete), Some(&complete)] {
        assert_eq!(
            observed_index_fixing(as_of, history, "TEST", as_of, false).expect("same-day policy"),
            None,
        );
        assert_eq!(
            observed_index_fixing(future, history, "TEST", as_of, false)
                .expect("future projection"),
            None,
        );
    }
}

/// Index projection followed by the coupon terms, as a builder's term coupon applies them.
fn project_coupon(
    fwd: &ForwardCurve,
    params: &RateControls,
    start: Date,
    end: Date,
    accrual: f64,
) -> Result<f64> {
    params.validate()?;
    let index_rate = project_index_rate(fwd, start, end, accrual)?;
    Ok(calculate_floating_rate(index_rate, params)?.as_f64())
}

fn project_floating_rate_from_market(
    reset_date: Date,
    forward_curve_id: &str,
    params: &RateControls,
    market: &MarketContext,
) -> Result<f64> {
    let fwd = market.get_forward(forward_curve_id)?;
    // Jan 15 to Apr 15, 2025 is a 90-day ACT/360 quarter.
    let period_end = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    let accrual = 0.25;
    project_coupon(fwd.as_ref(), params, reset_date, period_end, accrual)
}

fn create_test_market(base_date: Date) -> MarketContext {
    let fwd_curve = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base_date,
        &[(0.0, 0.03), (1.0, 0.035), (5.0, 0.04)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("ForwardCurve builder should succeed with valid test data");
    MarketContext::new()
        .insert(fwd_curve)
        .expect("insert market curve")
}

#[test]
fn test_project_floating_rate_no_floor_no_cap() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");
    let market = create_test_market(reset);

    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(2000, 1),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    }; // 200 bp
    let rate = project_floating_rate_from_market(reset, "USD-SOFR-3M", &params, &market)
        .expect("Rate projection should succeed in test");

    // The first log-linear segment has a 3.5% continuous slope.
    assert!((rate - 0.055153572593264935).abs() < 1e-14);
}

#[test]
fn test_project_floating_rate_with_floor() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("USD-LIBOR-3M", reset, 0.001, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");
    let market = MarketContext::new()
        .insert(fwd_curve)
        .expect("insert market curve");

    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        index_floor_bp: Some(rust_decimal::Decimal::new(1000, 1)),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    }; // 100 bp spread, 1% floor
    let rate = project_floating_rate_from_market(reset, "USD-LIBOR-3M", &params, &market)
        .expect("Rate projection should succeed in test");

    // Floor lifts index to 1%, plus 1% spread = 2%
    assert!(
        (rate - 0.02).abs() < 1e-14,
        "Rate should be ~2% (floor + spread): {}",
        rate
    );
}

#[test]
fn test_project_floating_rate_with_cap() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("USD-LIBOR-3M", reset, 0.08, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");
    let market = MarketContext::new()
        .insert(fwd_curve)
        .expect("insert market curve");

    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(2000, 1),
        all_in_cap_bp: Some(rust_decimal::Decimal::new(5000, 1)),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
    }; // 200 bp spread, 5% cap
    let rate = project_floating_rate_from_market(reset, "USD-LIBOR-3M", &params, &market)
        .expect("Rate projection should succeed in test");

    // 8% index + 2% spread = 10%, capped at 5%
    assert!(
        (rate - 0.05).abs() < 1e-14,
        "Rate should be capped at 5%: {}",
        rate
    );
}

#[test]
fn test_floor_applied_before_spread() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("TEST-INDEX", reset, 0.0001, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");
    let market = MarketContext::new()
        .insert(fwd_curve)
        .expect("insert market curve");

    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        index_floor_bp: Some(rust_decimal::Decimal::new(1000, 1)),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    }; // 100 bp spread, 1% floor
    let rate = project_floating_rate_from_market(reset, "TEST-INDEX", &params, &market)
        .expect("Rate projection should succeed in test");

    // Floor lifts index from 0.01% to 1%, then add 1% spread = 2%
    assert!(
        (rate - 0.02).abs() < 1e-14,
        "Rate should be 2% (floored index + spread): {}",
        rate
    );
}

#[test]
fn test_cap_applied_after_gearing() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("TEST-INDEX", reset, 0.03, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");
    let market = MarketContext::new()
        .insert(fwd_curve)
        .expect("insert market curve");

    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        gearing: rust_decimal::Decimal::new(20, 1),
        all_in_cap_bp: Some(rust_decimal::Decimal::new(6000, 1)),
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
    }; // 100 bp spread, 2x gearing, 6% cap
    let rate = project_floating_rate_from_market(reset, "TEST-INDEX", &params, &market)
        .expect("Rate projection should succeed in test");

    // (3% index + 1% spread) * 2 = 8%, capped at 6%
    assert!(
        (rate - 0.06).abs() < 1e-14,
        "Rate should be capped at 6% after gearing: {}",
        rate
    );
}

#[test]
fn test_gearing_multiplies_all_in_rate() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("TEST-INDEX", reset, 0.02, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");
    let market = MarketContext::new()
        .insert(fwd_curve)
        .expect("insert market curve");

    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        gearing: rust_decimal::Decimal::new(15, 1),
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    }; // 100 bp spread, 1.5x gearing
    let rate = project_floating_rate_from_market(reset, "TEST-INDEX", &params, &market)
        .expect("Rate projection should succeed in test");

    // 2% continuous deposit plus 100 bp, both geared.
    assert!((rate - 0.04507512515640638).abs() < 1e-14);
}

#[test]
fn test_direct_curve_projection() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("TEST-INDEX", reset, 0.03, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");

    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(1500, 1),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    }; // 150 bp
    let period_end = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    let accrual = 0.25;
    let rate = project_coupon(&fwd_curve, &params, reset, period_end, accrual)
        .expect("Rate projection should succeed in test");

    assert!((rate - 0.045112781778135755).abs() < 1e-14);
}

#[test]
fn term_projection_projects_factor_growth_over_contractual_period() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let reset = Date::from_calendar_date(2025, Month::April, 1).expect("Valid test date");
    let period_end = Date::from_calendar_date(2025, Month::July, 1).expect("Valid test date");
    let fwd_curve = ForwardCurve::from_zero_rates(
        "TEST-INDEX",
        base,
        &[(0.0, 0.01), (1.0, 0.05)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("ForwardCurve should build with valid test data");
    let params = RateControls {
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    let accrual = 0.25277777777777777;
    let direct = fwd_curve
        .rate_between_dates(reset, period_end, accrual)
        .expect("factor interval rate");

    let projected = project_coupon(&fwd_curve, &params, reset, period_end, accrual)
        .expect("term projection should succeed");

    // 91-day return along a log-linear factor curve with 5% slope.
    assert!((projected - 0.05031730761830316).abs() < 1e-14);
    assert!((projected - direct).abs() < 1e-14);
}

#[test]
fn term_projection_converts_curve_basis_before_coupon_constraints() {
    let reset = Date::from_calendar_date(2025, Month::April, 2).expect("reset");
    let period_end = Date::from_calendar_date(2025, Month::July, 2).expect("period end");
    let fwd = ForwardCurve::flat("USD-TERM", reset, 0.04, DayCount::Act365F).expect("curve");
    let accrual = 0.25277777777777777;
    let index =
        project_index_rate(&fwd, reset, period_end, accrual).expect("contractual index rate");
    assert!((index - 0.039649430199259914).abs() < 1e-14);

    // The contractual 3.98% floor binds after converting the 4% curve quote.
    let params = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        gearing: rust_decimal::Decimal::new(15, 1),
        index_floor_bp: Some(rust_decimal::Decimal::new(3980, 1)),
        gearing_includes_spread: true,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    let all_in = project_coupon(&fwd, &params, reset, period_end, accrual)
        .expect("floored contractual coupon");
    assert!((all_in - 0.0747).abs() < 1e-14);
}

#[test]
fn term_projection_rejects_invalid_contractual_periods() {
    let reset = Date::from_calendar_date(2025, Month::April, 2).expect("reset");
    let period_end = Date::from_calendar_date(2025, Month::July, 2).expect("period end");
    let fwd = ForwardCurve::flat("USD-TERM", reset, 0.04, DayCount::Act360).expect("curve");
    for accrual in [0.0, -0.25, f64::NAN, f64::INFINITY] {
        assert!(project_index_rate(&fwd, reset, period_end, accrual).is_err());
    }
    assert!(project_index_rate(&fwd, period_end, reset, 0.25).is_err());
    assert!(project_index_rate(&fwd, reset, reset, 0.25).is_err());
}

#[test]
fn test_params_validate_unit_gearing_succeeds() {
    let params = RateControls {
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    assert!(params.validate().is_ok());
}

#[test]
fn test_standard_vs_affine_difference() {
    // The difference between standard and affine is: Spread * (Gearing - 1)
    // With 100 bp spread and 2x gearing: 100 * (2 - 1) = 100 bp = 1%
    let standard = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        gearing: rust_decimal::Decimal::new(20, 1),
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    let affine = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        gearing: rust_decimal::Decimal::new(20, 1),
        gearing_includes_spread: false,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };

    let rate_standard = calculate_floating_rate(0.03, &standard)
        .expect("contractual rate")
        .as_f64();
    let rate_affine = calculate_floating_rate(0.03, &affine)
        .expect("contractual rate")
        .as_f64();
    assert!(
        (rate_standard - 0.08).abs() < 1e-14,
        "Expected (3% + 1%) × 2 = 8%, got {rate_standard}"
    );
    assert!(
        (rate_affine - 0.07).abs() < 1e-14,
        "Expected (3% × 2) + 1% = 7%, got {rate_affine}"
    );

    assert!(rate_standard > rate_affine);
}

#[test]
fn test_params_validate_valid_floor_cap() {
    let params = RateControls {
        all_in_floor_bp: Some(rust_decimal::Decimal::new(1000, 1)),
        all_in_cap_bp: Some(rust_decimal::Decimal::new(5000, 1)),
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
    };
    assert!(params.validate().is_ok());
}

#[test]
fn test_params_validate_contradictory_all_in_floor_cap() {
    let params = RateControls {
        all_in_floor_bp: Some(rust_decimal::Decimal::new(5000, 1)), // 5% floor
        all_in_cap_bp: Some(rust_decimal::Decimal::new(3000, 1)),   // 3% cap < floor!
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_params_validate_contradictory_index_floor_cap() {
    let params = RateControls {
        index_floor_bp: Some(rust_decimal::Decimal::new(2000, 1)),
        index_cap_bp: Some(rust_decimal::Decimal::new(1000, 1)), // cap < floor!
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    assert!(params.validate().is_err());
}

#[test]
fn rejects_non_finite_index_before_clipping() {
    let params = RateControls {
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: false,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: Some(rust_decimal::Decimal::ONE),
    };
    assert!(calculate_floating_rate(f64::NAN, &params).is_err());
}

#[test]
fn test_params_validate_zero_gearing() {
    let params = RateControls {
        gearing: rust_decimal::Decimal::new(0, 1),
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_params_validate_negative_gearing() {
    let params = RateControls {
        gearing: rust_decimal::Decimal::new(-10, 1),
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_projection_fails_on_invalid_params() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("TEST-INDEX", reset, 0.03, DayCount::Act360)
        .expect("ForwardCurve flat should succeed");

    let params = RateControls {
        all_in_floor_bp: Some(rust_decimal::Decimal::new(5000, 1)),
        all_in_cap_bp: Some(rust_decimal::Decimal::new(3000, 1)),
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
    };

    let period_end = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    let accrual = 0.25;
    let result = project_coupon(&fwd_curve, &params, reset, period_end, accrual);
    assert!(result.is_err(), "Should fail with contradictory floor/cap");
}

#[test]
fn try_from_floating_rate_spec_round_trips_all_fields() {
    use rust_decimal_macros::dec;

    let spec = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: dec!(200.0),
        gearing: dec!(1.5),
        gearing_includes_spread: false,
        index_floor_bp: Some(dec!(25.0)),
        all_in_floor_bp: Some(dec!(50.0)),
        all_in_cap_bp: Some(dec!(1500.0)),
        index_cap_bp: Some(dec!(1200.0)),
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    };

    let params = RateControls::try_from(&spec).expect("conversion should succeed");

    assert_eq!(params.spread_bp, dec!(200.0));
    assert_eq!(params.gearing, dec!(1.5));
    assert!(!params.gearing_includes_spread);
    assert_eq!(params.index_floor_bp, Some(dec!(25.0)));
    assert_eq!(params.all_in_floor_bp, Some(dec!(50.0)));
    assert_eq!(params.all_in_cap_bp, Some(dec!(1500.0)));
    assert_eq!(params.index_cap_bp, Some(dec!(1200.0)));
}

#[test]
fn try_from_floating_rate_spec_maps_none_constraints() {
    use rust_decimal_macros::dec;

    let spec = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: dec!(100.0),
        gearing: dec!(1.0),
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    };

    let params = RateControls::try_from(&spec).expect("conversion should succeed");
    assert_eq!(params.index_floor_bp, None);
    assert_eq!(params.index_cap_bp, None);
    assert_eq!(params.all_in_floor_bp, None);
    assert_eq!(params.all_in_cap_bp, None);
}

#[test]
fn try_from_floating_rate_spec_rejects_contradictory_caps_and_floors() {
    use rust_decimal_macros::dec;

    let spec = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: dec!(100.0),
        gearing: dec!(1.0),
        gearing_includes_spread: true,
        index_floor_bp: Some(dec!(200.0)),
        all_in_floor_bp: Some(dec!(600.0)),
        all_in_cap_bp: Some(dec!(500.0)),
        index_cap_bp: Some(dec!(100.0)),
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    };

    assert!(
        RateControls::try_from(&spec).is_err(),
        "runtime conversion should reject contradictory floating-rate constraints"
    );
}

#[test]
fn exact_controls_restore_only_the_final_rate() {
    use rust_decimal_macros::dec;
    // Rational examples in CASHFLOWS-006, calculated independently of this evaluator.
    let plain = RateControls {
        spread_bp: dec!(0),
        gearing: dec!(1),
        gearing_includes_spread: false,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    };
    let cancellation = RateControls {
        gearing: dec!(0.99999999999999),
        spread_bp: dec!(-10000),
        ..plain
    };
    assert_eq!(
        calculate_floating_rate(1.00000000000001, &cancellation).unwrap(),
        dec!(-0.0000000000000000000000000001)
    );
    let wide = RateControls {
        gearing: dec!(100000000000000000000),
        all_in_cap_bp: Some(dec!(10000)),
        ..plain
    };
    assert_eq!(calculate_floating_rate(1e20, &wide).unwrap(), dec!(1));
    assert!(calculate_floating_rate(1e30, &wide).is_err());
    let tiny = RateControls {
        index_floor_bp: Some(dec!(0.0000000000000000000000000001)),
        ..plain
    };
    assert!(calculate_floating_rate(0.0, &tiny).is_err());
    let scaled = RateControls {
        gearing: dec!(10000000000000000000000000000),
        ..tiny
    };
    assert_eq!(calculate_floating_rate(0.0, &scaled).unwrap(), dec!(0.0001));
}
