//! Floating rate projections, fixing policy, gearing, caps and floors.

use finstack_quant_cashflows::builder::{
    FloatingRateParams, FloatingRateSpec, OvernightIndexConstraintApplication,
    calculate_floating_rate, observed_index_fixing, project_floating_rate, project_index_rate,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext};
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
    for history in [None, Some(&incomplete), Some(&complete)] {
        let past_result = observed_index_fixing(past, history, "TEST", as_of, false);
        if history.is_some_and(|series| series.get_value_exact(past).is_ok()) {
            assert_eq!(past_result.expect("recorded fixing"), Some(0.041));
        } else {
            assert!(matches!(
                past_result,
                Err(finstack_quant_core::Error::Validation(_))
            ));
        }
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

fn project_floating_rate_from_market(
    reset_date: Date,
    forward_curve_id: &str,
    params: &FloatingRateParams,
    market: &MarketContext,
) -> Result<f64> {
    let fwd = market.get_forward(forward_curve_id)?;
    // Fixtures project a quarterly ACT/360 coupon; parameter constraints
    // are quoted on that contractual basis.
    let period_end = reset_date.add_months(3)?;
    let accrual =
        DayCount::Act360.year_fraction(reset_date, period_end, DayCountContext::default())?;
    project_floating_rate(fwd.as_ref(), params, reset_date, period_end, accrual)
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

    let params = FloatingRateParams {
        spread_bp: 200.0,
        ..Default::default()
    }; // 200 bp
    let rate = project_floating_rate_from_market(reset, "USD-SOFR-3M", &params, &market)
        .expect("Rate projection should succeed in test");

    assert!(rate > 0.04 && rate < 0.06, "Rate should be ~5%: {}", rate);
}

#[test]
fn test_project_floating_rate_with_floor() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("USD-LIBOR-3M", reset, 0.001, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");
    let market = MarketContext::new()
        .insert(fwd_curve)
        .expect("insert market curve");

    let params = FloatingRateParams {
        spread_bp: 100.0,
        index_floor_bp: Some(100.0),
        ..Default::default()
    }; // 100 bp spread, 1% floor
    let rate = project_floating_rate_from_market(reset, "USD-LIBOR-3M", &params, &market)
        .expect("Rate projection should succeed in test");

    // Floor lifts index to 1%, plus 1% spread = 2%
    assert!(
        (rate - 0.02).abs() < 0.001,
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

    let params = FloatingRateParams {
        spread_bp: 200.0,
        all_in_cap_bp: Some(500.0),
        ..Default::default()
    }; // 200 bp spread, 5% cap
    let rate = project_floating_rate_from_market(reset, "USD-LIBOR-3M", &params, &market)
        .expect("Rate projection should succeed in test");

    // 8% index + 2% spread = 10%, capped at 5%
    assert!(
        (rate - 0.05).abs() < 0.001,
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

    let params = FloatingRateParams {
        spread_bp: 100.0,
        index_floor_bp: Some(100.0),
        ..Default::default()
    }; // 100 bp spread, 1% floor
    let rate = project_floating_rate_from_market(reset, "TEST-INDEX", &params, &market)
        .expect("Rate projection should succeed in test");

    // Floor lifts index from 0.01% to 1%, then add 1% spread = 2%
    assert!(
        (rate - 0.02).abs() < 0.001,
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

    let params = FloatingRateParams {
        spread_bp: 100.0,
        gearing: 2.0,
        all_in_cap_bp: Some(600.0),
        ..Default::default()
    }; // 100 bp spread, 2x gearing, 6% cap
    let rate = project_floating_rate_from_market(reset, "TEST-INDEX", &params, &market)
        .expect("Rate projection should succeed in test");

    // (3% index + 1% spread) * 2 = 8%, capped at 6%
    assert!(
        (rate - 0.06).abs() < 0.001,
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

    let params = FloatingRateParams {
        spread_bp: 100.0,
        gearing: 1.5,
        ..Default::default()
    }; // 100 bp spread, 1.5x gearing
    let rate = project_floating_rate_from_market(reset, "TEST-INDEX", &params, &market)
        .expect("Rate projection should succeed in test");

    // (2% + 1%) * 1.5 = 4.5%
    assert!(
        (rate - 0.045).abs() < 0.001,
        "Rate should be 4.5% with gearing: {}",
        rate
    );
}

#[test]
fn test_direct_curve_projection() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("TEST-INDEX", reset, 0.03, DayCount::Act360)
        .expect("ForwardCurve flat should succeed with valid test data");

    let params = FloatingRateParams {
        spread_bp: 150.0,
        ..Default::default()
    }; // 150 bp
    let period_end = reset.add_months(3).expect("quarter end");
    let accrual = (period_end - reset).whole_days() as f64 / 360.0;
    let rate = project_floating_rate(&fwd_curve, &params, reset, period_end, accrual)
        .expect("Rate projection should succeed in test");

    assert!(
        rate > 0.03 && rate < 0.06,
        "Rate should be reasonable: {}",
        rate
    );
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
    let params = FloatingRateParams::default();
    let accrual = (period_end - reset).whole_days() as f64 / 360.0;
    let expected = fwd_curve
        .rate_between_dates(reset, period_end, accrual)
        .expect("factor interval rate");

    let projected = project_floating_rate(&fwd_curve, &params, reset, period_end, accrual)
        .expect("term projection should succeed");

    assert!((projected - expected).abs() < 1e-14);
}

#[test]
fn term_projection_converts_curve_basis_before_coupon_constraints() {
    let reset = Date::from_calendar_date(2025, Month::April, 2).expect("reset");
    let period_end = Date::from_calendar_date(2025, Month::July, 2).expect("period end");
    let days = (period_end - reset).whole_days() as f64;
    let t_period = days / 365.0;
    let simple_365_cont_equiv = (0.04 * t_period).ln_1p() / t_period;
    let fwd = ForwardCurve::flat("USD-TERM", reset, simple_365_cont_equiv, DayCount::Act365F)
        .expect("curve");
    let accrual = days / 360.0;
    let index =
        project_index_rate(&fwd, reset, period_end, accrual).expect("contractual index rate");
    assert!((index - 0.04 * 360.0 / 365.0).abs() < 1e-14);

    // The contractual 3.98% floor binds after converting the 4% curve quote.
    let params = FloatingRateParams {
        spread_bp: 100.0,
        gearing: 1.5,
        index_floor_bp: Some(398.0),
        ..Default::default()
    };
    let all_in = project_floating_rate(&fwd, &params, reset, period_end, accrual)
        .expect("floored contractual coupon");
    assert!((all_in - (0.0398 + 0.01) * 1.5).abs() < 1e-14);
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
fn test_params_validate_default_succeeds() {
    let params = FloatingRateParams::default();
    assert!(params.validate().is_ok());
}

#[test]
fn test_standard_gearing_applies_to_spread() {
    // Standard: (Index + Spread) * Gearing
    let params = FloatingRateParams {
        spread_bp: 100.0,
        gearing: 2.0,
        gearing_includes_spread: true,
        ..Default::default()
    };
    assert!(params.gearing_includes_spread);
    assert_eq!(params.spread_bp, 100.0);
    assert_eq!(params.gearing, 2.0);

    // 3% index + 1% spread = 4%, then * 2 = 8%
    let rate = calculate_floating_rate(0.03, &params);
    assert!(
        (rate - 0.08).abs() < 0.0001,
        "Standard: (3% + 1%) * 2 = 8%, got {}",
        rate
    );
}

#[test]
fn test_affine_gearing_applies_only_to_index() {
    // Affine: (Index * Gearing) + Spread
    let params = FloatingRateParams {
        spread_bp: 100.0,
        gearing: 2.0,
        gearing_includes_spread: false,
        ..Default::default()
    };
    assert!(!params.gearing_includes_spread);
    assert_eq!(params.spread_bp, 100.0);
    assert_eq!(params.gearing, 2.0);

    // (3% * 2) + 1% = 6% + 1% = 7%
    let rate = calculate_floating_rate(0.03, &params);
    assert!(
        (rate - 0.07).abs() < 0.0001,
        "Affine: (3% * 2) + 1% = 7%, got {}",
        rate
    );
}

#[test]
fn test_standard_vs_affine_difference() {
    // The difference between standard and affine is: Spread * (Gearing - 1)
    // With 100 bp spread and 2x gearing: 100 * (2 - 1) = 100 bp = 1%
    let standard = FloatingRateParams {
        spread_bp: 100.0,
        gearing: 2.0,
        gearing_includes_spread: true,
        ..Default::default()
    };
    let affine = FloatingRateParams {
        spread_bp: 100.0,
        gearing: 2.0,
        gearing_includes_spread: false,
        ..Default::default()
    };

    let rate_standard = calculate_floating_rate(0.03, &standard);
    let rate_affine = calculate_floating_rate(0.03, &affine);

    // Standard is higher by exactly Spread * (Gearing - 1) = 1%
    let diff = rate_standard - rate_affine;
    assert!(
        (diff - 0.01).abs() < 0.0001,
        "Difference should be 1%, got {}",
        diff
    );
}

#[test]
fn test_params_validate_valid_floor_cap() {
    let params = FloatingRateParams {
        all_in_floor_bp: Some(100.0),
        all_in_cap_bp: Some(500.0),
        ..Default::default()
    };
    assert!(params.validate().is_ok());
}

#[test]
fn test_params_validate_contradictory_all_in_floor_cap() {
    let params = FloatingRateParams {
        all_in_floor_bp: Some(500.0), // 5% floor
        all_in_cap_bp: Some(300.0),   // 3% cap < floor!
        ..Default::default()
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_params_validate_contradictory_index_floor_cap() {
    let params = FloatingRateParams {
        index_floor_bp: Some(200.0),
        index_cap_bp: Some(100.0), // cap < floor!
        ..Default::default()
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_params_validate_nan_spread() {
    let params = FloatingRateParams {
        spread_bp: f64::NAN,
        ..Default::default()
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_params_validate_zero_gearing() {
    let params = FloatingRateParams {
        gearing: 0.0,
        ..Default::default()
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_params_validate_negative_gearing() {
    let params = FloatingRateParams {
        gearing: -1.0,
        ..Default::default()
    };
    assert!(params.validate().is_err());
}

#[test]
fn test_projection_fails_on_invalid_params() {
    let reset = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");

    let fwd_curve = ForwardCurve::flat("TEST-INDEX", reset, 0.03, DayCount::Act360)
        .expect("ForwardCurve flat should succeed");

    let params = FloatingRateParams {
        all_in_floor_bp: Some(500.0),
        all_in_cap_bp: Some(300.0),
        ..Default::default()
    };

    let period_end = reset.add_months(3).expect("quarter end");
    let accrual = (period_end - reset).whole_days() as f64 / 360.0;
    let result = project_floating_rate(&fwd_curve, &params, reset, period_end, accrual);
    assert!(result.is_err(), "Should fail with contradictory floor/cap");
}

#[test]
fn try_from_floating_rate_spec_round_trips_all_fields() {
    use finstack_quant_core::dates::Tenor;
    use rust_decimal_macros::dec;

    let spec = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: "USD-SOFR-3M".into(),
        spread_bp: dec!(200.0),
        gearing: dec!(1.5),
        gearing_includes_spread: false,
        index_floor_bp: Some(dec!(25.0)),
        all_in_floor_bp: Some(dec!(50.0)),
        all_in_cap_bp: Some(dec!(1500.0)),
        index_cap_bp: Some(dec!(1200.0)),
        overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: None,
        overnight_basis: None,
        index_day_count: None,
    };

    let params = FloatingRateParams::try_from(&spec).expect("conversion should succeed");

    assert!((params.spread_bp - 200.0).abs() < 1e-12);
    assert!((params.gearing - 1.5).abs() < 1e-12);
    assert!(!params.gearing_includes_spread);
    assert_eq!(params.index_floor_bp, Some(25.0));
    assert_eq!(params.all_in_floor_bp, Some(50.0));
    assert_eq!(params.all_in_cap_bp, Some(1500.0));
    assert_eq!(params.index_cap_bp, Some(1200.0));
}

#[test]
fn try_from_floating_rate_spec_maps_none_constraints() {
    use finstack_quant_core::dates::Tenor;
    use rust_decimal_macros::dec;

    let spec = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: "USD-SOFR-3M".into(),
        spread_bp: dec!(100.0),
        gearing: dec!(1.0),
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: None,
        overnight_basis: None,
        index_day_count: None,
    };

    let params = FloatingRateParams::try_from(&spec).expect("conversion should succeed");
    assert_eq!(params.index_floor_bp, None);
    assert_eq!(params.index_cap_bp, None);
    assert_eq!(params.all_in_floor_bp, None);
    assert_eq!(params.all_in_cap_bp, None);
}

#[test]
fn try_from_floating_rate_spec_rejects_contradictory_caps_and_floors() {
    use finstack_quant_core::dates::Tenor;
    use rust_decimal_macros::dec;

    let spec = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: "USD-SOFR-3M".into(),
        spread_bp: dec!(100.0),
        gearing: dec!(1.0),
        gearing_includes_spread: true,
        index_floor_bp: Some(dec!(200.0)),
        all_in_floor_bp: Some(dec!(600.0)),
        all_in_cap_bp: Some(dec!(500.0)),
        index_cap_bp: Some(dec!(100.0)),
        overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: None,
        overnight_basis: None,
        index_day_count: None,
    };

    assert!(
        FloatingRateParams::try_from(&spec).is_err(),
        "runtime conversion should reject contradictory floating-rate constraints"
    );
}
