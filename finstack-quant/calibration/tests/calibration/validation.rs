//! Curve validation and sampled volatility-surface checks.

use finstack_quant_calibration::validation::{CurveValidator, ValidationConfig};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageReport, ArbitrageStatus, ArbitrageType, check_surface,
};
use time::Month;

const BLACK_GRID: VolGridOpts = VolGridOpts {
    secondary_axis: VolSurfaceAxis::Strike,
    quote_type: VolQuoteType::BlackLognormal,
    interpolation_mode: VolInterpolationMode::Vol,
};

fn call_price_report(surface: &VolSurface) -> Result<ArbitrageReport> {
    check_surface(
        surface,
        &ArbitrageCheckConfig {
            price_abs_tol: Some(ValidationConfig::default().tolerance),
            forward_prices: Some(vec![100.0; surface.expiries().len()]),
            ..Default::default()
        },
    )
}

#[test]
fn test_discount_curve_validation() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let config = ValidationConfig::default();

    // Valid curve - monotonically decreasing DFs
    let valid_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("TEST-VALID")
            .base_date(base_date)
            .knots(vec![
                (0.0, 1.0),
                (0.25, 0.9950),
                (0.5, 0.9900),
                (1.0, 0.9800),
                (2.0, 0.9600),
                (5.0, 0.9000),
            ])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should build valid curve");

    assert!(valid_curve.validate(&config).is_ok());

    // Invalid curve - increasing discount factors
    // NOTE: Must use allow_non_monotonic() since monotonicity is now enforced by default
    let invalid_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("TEST-INVALID")
            .base_date(base_date)
            .knots(vec![
                (0.0, 1.0),
                (0.25, 0.99), // Positive rates at short end
                (1.0, 0.95),
                (2.0, 0.96), // Increases! Violation.
                (5.0, 0.90),
            ])
            .interp(InterpStyle::Linear)
            // Allow construction of invalid curve for testing validation
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should build invalid curve for testing");

    // Default config now enforces monotonicity (allow_negative_rates = false)
    assert!(invalid_curve.validate_monotonicity(&config).is_err());
}

#[test]
fn test_hazard_curve_validation() {
    use finstack_quant_core::market_data::term_structures::{HazardCurve, Seniority};

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let config = ValidationConfig::default();

    // Valid hazard curve
    let valid_curve = HazardCurve::builder("TEST-HAZARD")
        .base_date(base_date)
        .recovery_rate(0.40)
        .seniority(Seniority::Senior)
        .knots(vec![(1.0, 0.01), (2.0, 0.015), (5.0, 0.02)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("should build valid hazard curve");

    assert!(valid_curve.validate(&config).is_ok());

    // Check survival probability monotonicity
    assert!(valid_curve.validate_monotonicity(&config).is_ok());
}

#[test]
fn test_forward_curve_validation() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let config = ValidationConfig::default();

    // Valid forward curve
    let valid_curve = ForwardCurve::from_zero_rates(
        "TEST-FWD",
        base_date,
        &[(0.25, 0.045), (0.5, 0.046), (1.0, 0.047), (2.0, 0.048)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("should build valid forward curve");

    assert!(valid_curve.validate(&config).is_ok());

    let negative_curve = ForwardCurve::flat("TEST-NEG-FWD", base_date, -0.08, DayCount::Act365F)
        .expect("negative rates are valid curve inputs");
    assert!(negative_curve.validate(&config).is_ok());
}

#[test]
fn test_base_correlation_validation() {
    use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;

    let config = ValidationConfig::default();
    // Valid base correlation curve - monotonically increasing
    let valid_curve = BaseCorrelationCurve::builder("TEST-CORR")
        .knots(vec![
            (3.0, 0.20),
            (7.0, 0.35),
            (10.0, 0.45),
            (15.0, 0.60),
            (30.0, 0.80),
        ])
        .build()
        .expect("should build valid base correlation curve");

    assert!(valid_curve.validate(&config).is_ok());

    // Structurally valid decreasing quotes violate the calibration shape policy.
    let invalid_curve = BaseCorrelationCurve::builder("TEST-INVALID-CORR")
        .knots(vec![(3.0, 0.40), (7.0, 0.30), (10.0, 0.50)])
        .build()
        .expect("should build invalid curve for testing");

    assert!(invalid_curve.validate_no_arbitrage(&config).is_err());
}

#[test]
fn test_non_monotone_positive_rate_curve_rejected() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let non_monotone_curve = DiscountCurve::builder("TEST-NON-MONOTONE")
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),
            (0.25, 0.99), // Positive rates (DF < 1)
            (0.5, 0.98),
            (1.0, 0.95),
            (2.0, 0.96), // DF(2Y) > DF(1Y) - violation!
            (5.0, 0.90),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should build non-monotone curve for testing");

    let short_rate = non_monotone_curve
        .zero_rate(0.25, finstack_quant_core::math::Compounding::Continuous)
        .expect("valid");
    assert!(
        short_rate > 0.0,
        "Expected positive short-end rate, got {}",
        short_rate
    );

    let default_config = ValidationConfig::default();
    let result = non_monotone_curve.validate_monotonicity(&default_config);
    assert!(result.is_err());
    let err_msg = result.expect_err("Expected validation error").to_string();
    assert!(err_msg.contains("not monotonically decreasing"));
}

#[test]
fn test_negative_rate_environment_opt_in() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let negative_rate_curve = DiscountCurve::builder("TEST-NEGATIVE-RATES")
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),
            (0.25, 1.005), // DF > 1.0 implies negative rates
            (0.5, 1.008),
            (1.0, 1.010),
            (2.0, 1.005),
            (5.0, 0.99),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should build negative rate curve for testing");

    let short_rate = negative_rate_curve
        .zero_rate(0.25, finstack_quant_core::math::Compounding::Continuous)
        .expect("valid");
    assert!(
        short_rate < 0.0,
        "Expected negative short-end rate, got {}",
        short_rate
    );

    let default_config = ValidationConfig::default();
    let strict_result = negative_rate_curve.validate_monotonicity(&default_config);
    assert!(strict_result.is_err());

    let permissive_config = ValidationConfig {
        allow_negative_rates: true,
        ..Default::default()
    };
    let permissive_result = negative_rate_curve.validate_monotonicity(&permissive_config);
    assert!(
        permissive_result.is_ok(),
        "expected ok: {:?}",
        permissive_result
    );
}

#[test]
fn negative_rate_opt_in_preserves_the_configured_forward_floor() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let config = ValidationConfig {
        allow_negative_rates: true,
        ..ValidationConfig::default()
    };
    // Independent continuous zero tables exp(-rt), including both short horizons.
    let cases: &[(&[(f64, f64)], bool)] = &[
        (&[(0.0, 1.0), (0.1, 1.003004504503377)], false),
        (&[(0.0, 1.0), (0.1, 1.0005001250208359)], true),
        (&[(0.0, 1.0), (0.1, 0.997004495503373)], true),
        (&[(0.0, 1.0), (0.25, 1.0075281954445339)], false),
        (&[(0.0, 1.0), (0.25, 1.0012507815756226)], true),
        (&[(0.0, 1.0), (0.25, 0.9925280548191384)], true),
        (
            &[
                (0.0, 1.0),
                (0.25, 1.0075281954445339),
                (0.5, 1.015113064615719),
                (1.0, 1.030454533953517),
            ],
            false,
        ),
        (
            &[
                (0.0, 1.0),
                (0.25, 1.0012507815756226),
                (0.5, 1.0025031276057952),
                (1.0, 1.005012520859401),
            ],
            true,
        ),
        (
            &[
                (0.0, 1.0),
                (0.25, 0.9925280548191384),
                (0.5, 0.9851119396030626),
                (1.0, 0.9704455335485082),
            ],
            true,
        ),
    ];
    for &(knots, accepted) in cases {
        let curve = DiscountCurve::builder("SIGNED-FORWARD-FLOOR")
            .base_date(base_date)
            .knots(knots.iter().copied())
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("structurally valid discount curve");

        // All fixtures pass the remaining curve checks. The -3% curve must
        // fail against the -1% forward floor, including before the first
        // standard sampling tenor and at a three-month-only horizon.
        curve
            .validate_monotonicity(&config)
            .expect("negative rates opted in");
        curve
            .validate_bounds(&config)
            .expect("zero-rate and DF bounds");
        let result = curve.validate(&config);
        assert_eq!(result.is_ok(), accepted, "knots={knots:?}: {result:?}");
        if let Err(error) = result {
            assert!(error.to_string().contains("Negative forward rate"));
        }
    }
}

#[test]
fn discount_forward_floor_checks_knots_between_standard_sampling_tenors() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let curve = DiscountCurve::builder("INTERIOR-FORWARD-FLOOR")
        .base_date(base_date)
        .knots([
            (0.0, 1.0),
            (0.5, 0.9851119396030626),
            (0.75, 0.9925280548191384),
            (1.0, 0.9704455335485082),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("structurally valid discount curve");
    let config = ValidationConfig {
        allow_negative_rates: true,
        ..ValidationConfig::default()
    };

    // The old 0.5-to-1.0 sample sees a +3% average forward, hiding the
    // -3% forward from the 0.5 knot to the actual 0.75 knot.
    let error = curve
        .validate(&config)
        .expect_err("interior forward below floor");
    assert!(error.to_string().contains("Negative forward rate"));
}

#[test]
fn test_butterfly_arbitrage_detected_and_fails() -> Result<()> {
    let surface = VolSurface::from_grid(
        "TEST-BUTTERFLY-ARB",
        &[0.25, 0.5, 1.0],
        &[90.0, 100.0, 110.0],
        &[
            0.20, 0.18, 0.20, 0.20, 0.50, 0.20, // Extreme butterfly at half a year.
            0.22, 0.20, 0.22,
        ],
        BLACK_GRID,
        None,
    )?;
    let report = call_price_report(&surface)?;
    assert_eq!(report.status, ArbitrageStatus::Failed);
    assert!(report.violations.iter().any(|v| {
        v.violation_type == ArbitrageType::Butterfly
            && v.location.expiry == 0.5
            && v.location.strike == 100.0
    }));
    Ok(())
}

#[test]
fn test_call_convexity_rejects_vertical_spread_above_strike_width() -> Result<()> {
    use finstack_quant_models::closed_form::black76_price;

    let strikes = [90.0, 100.0, 110.0];
    let vols = [0.80, 0.01, 0.01];
    // Black-76 at unit annuity and one year. The 90/100 spread costs
    // 34.37329150513755 and the 90/100/110 butterfly is positive.
    for (index, price) in [34.77223212328572, 0.39894061814816695, 8.39024876708887e-23]
        .into_iter()
        .enumerate()
    {
        let call = black76_price(
            100.0,
            strikes[index],
            vols[index],
            1.0,
            finstack_quant_models::types::OptionType::Call,
        )?;
        assert!((call - price).abs() < 1e-12);
    }
    // The low-strike spread exceeds its maximum payoff on both grids.
    for point_count in [2, 3] {
        let surface = VolSurface::from_grid(
            "TEST-VERTICAL-SPREAD-WIDTH",
            &[1.0],
            &strikes[..point_count],
            &vols[..point_count],
            BLACK_GRID,
            None,
        )?;
        let report = call_price_report(&surface)?;
        assert_eq!(report.status, ArbitrageStatus::Failed);
        let breach = report
            .violations
            .iter()
            .find(|v| v.violation_type == ArbitrageType::VerticalSpread)
            .expect("call spread must not cost more than its maximum payoff");
        assert!(breach.description.contains("strike width"));
        assert!(breach.description.contains("T=1, K=[90, 100]"));
        assert!((breach.magnitude - 24.37329150513755).abs() < 1e-12);
    }
    Ok(())
}

#[test]
fn test_call_convexity_checks_two_strike_monotonicity() -> Result<()> {
    let surface = VolSurface::from_grid(
        "TEST-NEGATIVE-VERTICAL-SPREAD",
        &[1.0],
        &[90.0, 100.0],
        &[0.01, 0.80],
        BLACK_GRID,
        None,
    )?;
    let report = call_price_report(&surface)?;
    assert_eq!(report.status, ArbitrageStatus::Failed);
    assert_eq!(report.counts_by_type[&ArbitrageType::VerticalSpread], 1);
    Ok(())
}

#[test]
fn test_call_convexity_accepts_valid_two_strike_spreads() -> Result<()> {
    // Zero volatility attains the width bound for two in-the-money calls.
    // A flat positive-volatility smile lies strictly within the bound.
    for vols in [[0.0, 0.0], [0.20, 0.20]] {
        let surface = VolSurface::from_grid(
            "TEST-VALID-VERTICAL-SPREAD",
            &[1.0],
            &[80.0, 90.0],
            &vols,
            BLACK_GRID,
            None,
        )?;
        assert_eq!(call_price_report(&surface)?.status, ArbitrageStatus::Passed);
    }
    Ok(())
}

#[test]
fn test_call_convexity_still_rejects_butterfly_with_valid_vertical_spreads() -> Result<()> {
    let surface = VolSurface::from_grid(
        "TEST-CALL-BUTTERFLY",
        &[1.0],
        &[90.0, 100.0, 110.0],
        &[0.20, 0.25, 0.20],
        BLACK_GRID,
        None,
    )?;
    let report = call_price_report(&surface)?;
    assert_eq!(report.status, ArbitrageStatus::Failed);
    assert_eq!(report.violations.len(), 1);
    let breach = &report.violations[0];
    assert_eq!(breach.violation_type, ArbitrageType::Butterfly);
    assert_eq!(breach.location.expiry, 1.0);
    assert_eq!(breach.location.strike, 100.0);
    assert!(breach.description.contains("T=1, K=100"));
    Ok(())
}

#[test]
fn test_calendar_arbitrage_detected_and_fails() -> Result<()> {
    let surface = VolSurface::from_grid(
        "TEST-CALENDAR-ARB",
        &[0.25, 0.5, 1.0],
        &[95.0, 100.0, 105.0],
        &[
            0.35, 0.40, 0.35, 0.18, 0.20,
            0.18, // Lower total variance than the previous expiry.
            0.20, 0.22, 0.20,
        ],
        BLACK_GRID,
        None,
    )?;
    let report = check_surface(
        &surface,
        &ArbitrageCheckConfig {
            total_variance_abs_tol: Some(ValidationConfig::default().tolerance),
            forward_prices: Some(vec![100.0; 3]),
            ..Default::default()
        },
    )?;
    assert_eq!(report.status, ArbitrageStatus::Failed);
    let breach = report
        .violations
        .iter()
        .find(|v| v.location.strike == 100.0)
        .expect("the ATM variance falls from 0.04 to 0.02");
    assert_eq!(breach.violation_type, ArbitrageType::CalendarSpread);
    assert_eq!(breach.location.adjacent_expiry, Some(0.25));
    assert_eq!(breach.location.expiry, 0.5);
    assert!((breach.magnitude - 0.02).abs() < 1e-12);
    Ok(())
}

#[test]
fn test_valid_surface_passes_arbitrage_checks() -> Result<()> {
    let surface = VolSurface::from_grid(
        "TEST-VALID-SURFACE",
        &[0.25, 0.5, 1.0],
        &[90.0, 100.0, 110.0],
        &[0.215, 0.21, 0.215, 0.225, 0.22, 0.225, 0.245, 0.24, 0.245],
        BLACK_GRID,
        None,
    )?;
    let config = ValidationConfig::default();
    let calendar = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(config.tolerance),
        forward_prices: Some(vec![100.0; 3]),
        ..Default::default()
    };
    let bounds = ArbitrageCheckConfig {
        max_volatility: Some(config.max_volatility),
        ..Default::default()
    };
    let combined = ArbitrageCheckConfig {
        price_abs_tol: Some(config.tolerance),
        max_volatility: bounds.max_volatility,
        ..calendar.clone()
    };
    assert_eq!(call_price_report(&surface)?.status, ArbitrageStatus::Passed);
    for checks in [calendar, bounds, combined] {
        assert_eq!(
            check_surface(&surface, &checks)?.status,
            ArbitrageStatus::Passed
        );
    }
    Ok(())
}

#[test]
fn test_discount_curve_bounds_rejects_excessive_df() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let config = ValidationConfig::default();

    let curve = DiscountCurve::builder("TEST-DF-BOUNDS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (0.25, 1.10), (1.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve should build");

    let err = curve
        .validate_bounds(&config)
        .expect_err("should reject DF > 1.0");
    assert!(err.to_string().contains("exceeds"));
}

#[test]
fn native_hazard_spike_and_finite_cpi_support() {
    use finstack_quant_core::market_data::term_structures::{HazardCurve, InflationCurve};
    let origin = time::macros::date!(2025 - 01 - 01);
    let hazard = HazardCurve::builder("HZ")
        .base_date(origin)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(0.1, 0.1), (0.2, 1.2), (1.0, 0.1)])
        .build()
        .expect("piecewise intensity");
    assert!(hazard.validate(&ValidationConfig::default()).is_ok());
    let policy = ValidationConfig {
        max_hazard_rate: Some(0.5),
        ..ValidationConfig::default()
    };
    let error = hazard
        .validate(&policy)
        .expect_err("cap applies on (0.1, 0.2]");
    assert!(error.to_string().contains("segment ending at 0.2"));
    let cpi = InflationCurve::builder("CPI")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(origin)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .knots([(0.0, 300.0), (1.0, 294.0), (5.0, 308.0)])
        .build()
        .expect("finite support");
    cpi.validate(&policy)
        .expect("valid deflation on finite support");
}

#[test]
fn test_inflation_curve_hyperinflation_rejected() {
    use finstack_quant_core::market_data::term_structures::InflationCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let config = ValidationConfig::default();

    let curve = InflationCurve::builder("TEST-INFL-HYPER")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 100.0), (1.0, 200.0), (2.0, 300.0)])
        .build()
        .expect("inflation curve");

    let err = curve
        .validate_monotonicity(&config)
        .expect_err("hyperinflation should be rejected");
    assert!(err.to_string().contains("Hyperinflation"));
}

#[test]
fn surface_model_requires_forwards_except_for_bounds_only() -> Result<()> {
    let surface = VolSurface::from_grid(
        "INPUTS",
        &[1.0, 2.0],
        &[90.0, 100.0],
        &[0.2; 4],
        BLACK_GRID,
        None,
    )?;
    let tolerance = ValidationConfig::default().tolerance;
    for forwards in [
        vec![],
        vec![100.0],
        vec![100.0, 0.0],
        vec![100.0, -1.0],
        vec![100.0, f64::NAN],
        vec![100.0, f64::INFINITY],
    ] {
        let checks = ArbitrageCheckConfig {
            forward_prices: Some(forwards),
            total_variance_abs_tol: Some(tolerance),
            price_abs_tol: Some(tolerance),
            max_volatility: Some(5.0),
            ..Default::default()
        };
        assert!(matches!(
            check_surface(&surface, &checks),
            Err(Error::Validation(message)) if message.contains("forward")
        ));
    }
    let bounds = ArbitrageCheckConfig {
        max_volatility: Some(0.1),
        ..Default::default()
    };
    let report = check_surface(&surface, &bounds)?;
    assert_eq!(report.status, ArbitrageStatus::Failed);
    assert_eq!(report.counts_by_type[&ArbitrageType::VolatilityBounds], 4);
    Ok(())
}

#[test]
fn surface_evaluation_failure_is_an_error() -> Result<()> {
    let build = |vols: &[f64]| {
        VolSurface::from_grid(
            "OVERFLOW",
            &[1.0, 2.0],
            &[90.0, 100.0],
            vols,
            BLACK_GRID,
            None,
        )
    };
    let config = ValidationConfig::default();
    let calendar = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(config.tolerance),
        forward_prices: Some(vec![100.0, 110.0]),
        ..Default::default()
    };

    // A rising variance can be compared even if the levels overflow f64.
    let rising = build(&[1e200; 4])?;
    assert_eq!(
        check_surface(&rising, &calendar)?.status,
        ArbitrageStatus::Passed
    );
    let combined = ArbitrageCheckConfig {
        price_abs_tol: Some(config.tolerance),
        max_volatility: Some(config.max_volatility),
        ..calendar.clone()
    };
    let capped = check_surface(&rising, &combined)?;
    assert_eq!(capped.counts_by_type[&ArbitrageType::VolatilityBounds], 4);
    assert!(
        capped
            .violations
            .iter()
            .all(|v| v.description.contains("exceeds cap"))
    );

    // A falling surface requires a representable violation magnitude.
    let falling = build(&[1e200, 1e200, 0.2, 0.2])?;
    assert!(matches!(
        check_surface(&falling, &calendar),
        Err(Error::Validation(message)) if message.contains("variance decrease is not representable")
    ));
    Ok(())
}

#[test]
fn surface_validation_rejects_zero_expiry_and_preserves_small_positive_expiry_nodes() -> Result<()>
{
    let build = |first| {
        VolSurface::from_grid(
            "EXPIRING",
            &[first, 1.0],
            &[90.0, 100.0],
            &[0.2; 4],
            BLACK_GRID,
            None,
        )
    };
    assert!(build(0.0).is_err(), "zero-expiry surface must be rejected");
    let surface = build(1e-6)?;
    let config = ValidationConfig::default();
    let checks = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(config.tolerance),
        price_abs_tol: Some(config.tolerance),
        max_volatility: Some(config.max_volatility),
        forward_prices: Some(vec![100.0, 105.0]),
        ..Default::default()
    };
    let report = check_surface(&surface, &checks)?;
    assert_eq!(report.status, ArbitrageStatus::Passed);
    Ok(())
}
