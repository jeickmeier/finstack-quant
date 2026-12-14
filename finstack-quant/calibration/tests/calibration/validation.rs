//! Shared runtime types and solver contracts for market calibration.
//!
use finstack_quant_calibration::validation::CurveValidator;
use finstack_quant_calibration::validation::ValidationConfig;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageType, check_surface,
};
use time::Month;

fn sampled_checks(
    surface: &VolSurface,
    config: &ValidationConfig,
    forwards: Option<&[f64]>,
    calendars: bool,
    call_spreads: bool,
    cap: bool,
) -> Result<()> {
    if !(cap || config.check_arbitrage && (calendars || call_spreads)) {
        return Ok(());
    }
    let report = check_surface(
        surface,
        &ArbitrageCheckConfig {
            check_butterfly: false,
            total_variance_abs_tol: (calendars && config.check_arbitrage)
                .then_some(config.tolerance),
            check_local_vol_density: false,
            price_abs_tol: (call_spreads && config.check_arbitrage).then_some(config.tolerance),
            max_volatility: cap.then_some(config.max_volatility),
            forward_prices: forwards.map(<[f64]>::to_vec),
        },
    )?;
    if report.status == finstack_quant_models::volatility::arbitrage::ArbitrageStatus::Passed {
        return Ok(());
    }
    let mut details = report
        .violations
        .iter()
        .map(|v| {
            if v.violation_type == ArbitrageType::CalendarSpread {
                format!(
                    "Calendar spread arbitrage at fixed forward-moneyness: {}",
                    v.description
                )
            } else {
                v.description.clone()
            }
        })
        .collect::<Vec<_>>();
    details.extend(report.calendar_coverage_gaps);
    details.extend(
        report
            .coverage
            .iter()
            .filter(|c| c.evaluated < c.required)
            .map(|c| format!("Incomplete {} coverage", c.check)),
    );
    Err(Error::Validation(details.join("; ")))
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
    let grids: &[&[f64]] = &[&[0.0, 0.1], &[0.0, 0.25], &[0.0, 0.25, 0.5, 1.0]];
    for &times in grids {
        for (rate, accepted) in [(-0.03_f64, false), (-0.005, true), (0.03, true)] {
            let curve = DiscountCurve::builder("SIGNED-FORWARD-FLOOR")
                .base_date(base_date)
                .knots(times.iter().map(|&time| (time, (-rate * time).exp())))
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
            assert_eq!(
                result.is_ok(),
                accepted,
                "times={times:?}, rate={rate}: {result:?}"
            );
            if let Err(error) = result {
                assert!(error.to_string().contains("Negative forward rate"));
            }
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
            (0.5, (-0.015_f64).exp()),
            (0.75, (-0.0075_f64).exp()),
            (1.0, (-0.03_f64).exp()),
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
fn test_butterfly_arbitrage_detected_and_fails() {
    let expiries = vec![0.25, 0.5, 1.0];
    let strikes = vec![90.0, 100.0, 110.0];
    let vol_grid = vec![
        // T=0.25
        0.20, 0.18, 0.20, // T=0.5 - extreme butterfly violation
        0.20, 0.50, 0.20, // T=1.0
        0.22, 0.20, 0.22,
    ];

    let surface = VolSurface::from_grid(
        "TEST-BUTTERFLY-ARB",
        &expiries,
        &strikes,
        &vol_grid,
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("should build vol surface for testing");

    let strict_config = ValidationConfig::default();
    let result = sampled_checks(
        &surface,
        &strict_config,
        Some(&[100.0; 3]),
        false,
        true,
        false,
    );
    assert!(result.is_err());

    let err_msg = result.expect_err("Expected validation error").to_string();
    assert!(err_msg.contains("Butterfly") || err_msg.contains("butterfly"));

    let disabled_config = ValidationConfig {
        check_arbitrage: false,
        ..Default::default()
    };
    let disabled_result = sampled_checks(
        &surface,
        &disabled_config,
        Some(&[100.0; 3]),
        false,
        true,
        false,
    );
    assert!(disabled_result.is_ok());
}

#[test]
fn test_call_convexity_rejects_vertical_spread_above_strike_width() {
    use finstack_quant_models::closed_form::black76_price;

    let strikes = [90.0, 100.0, 110.0];
    let vols = [0.80, 0.01, 0.01];
    let calls: [f64; 3] = std::array::from_fn(|index| {
        black76_price(
            100.0,
            strikes[index],
            vols[index],
            1.0,
            finstack_quant_models::types::OptionType::Call,
        )
        .expect("valid option inputs")
    });
    assert!(calls[0] - calls[1] > strikes[1] - strikes[0]);
    assert!(calls[1] < (calls[0] + calls[2]) / 2.0);

    // Both a two-strike grid and a convex three-strike grid must enforce the
    // upper bound on the payoff of the low-strike call spread.
    for point_count in [2, 3] {
        let surface = VolSurface::from_grid(
            "TEST-VERTICAL-SPREAD-WIDTH",
            &[1.0],
            &strikes[..point_count],
            &vols[..point_count],
            finstack_quant_core::market_data::surfaces::VolGridOpts {
                secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                quote_type:
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                interpolation_mode:
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("surface should build");
        let error = sampled_checks(
            &surface,
            &ValidationConfig::default(),
            Some(&[100.0]),
            false,
            true,
            false,
        )
        .expect_err("call spread must not cost more than its maximum payoff");
        assert!(error.to_string().contains("Vertical spread"));
        assert!(error.to_string().contains("strike width"));
        assert!(error.to_string().contains("T=1, K=[90, 100]"));

        let disabled_config = ValidationConfig {
            check_arbitrage: false,
            ..Default::default()
        };
        assert!(
            sampled_checks(
                &surface,
                &disabled_config,
                Some(&[100.0]),
                false,
                true,
                false
            )
            .is_ok()
        );
    }
}

#[test]
fn test_call_convexity_checks_two_strike_monotonicity() {
    let surface = VolSurface::from_grid(
        "TEST-NEGATIVE-VERTICAL-SPREAD",
        &[1.0],
        &[90.0, 100.0],
        &[0.01, 0.80],
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surface should build");
    let error = sampled_checks(
        &surface,
        &ValidationConfig::default(),
        Some(&[100.0]),
        false,
        true,
        false,
    )
    .expect_err("higher-strike call must not cost more than lower-strike call");
    assert!(error.to_string().contains("Vertical spread"));
}

#[test]
fn test_call_convexity_accepts_valid_two_strike_spreads() {
    // Zero volatility saturates the strike-width bound for two in-the-money
    // calls; a flat positive-volatility smile lies strictly within the bound.
    for vols in [[0.0, 0.0], [0.20, 0.20]] {
        let surface = VolSurface::from_grid(
            "TEST-VALID-VERTICAL-SPREAD",
            &[1.0],
            &[80.0, 90.0],
            &vols,
            finstack_quant_core::market_data::surfaces::VolGridOpts {
                secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                quote_type:
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                interpolation_mode:
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("surface should build");
        assert!(
            sampled_checks(
                &surface,
                &ValidationConfig::default(),
                Some(&[100.0]),
                false,
                true,
                false
            )
            .is_ok()
        );
    }
}

#[test]
fn test_call_convexity_still_rejects_butterfly_with_valid_vertical_spreads() {
    let surface = VolSurface::from_grid(
        "TEST-CALL-BUTTERFLY",
        &[1.0],
        &[90.0, 100.0, 110.0],
        &[0.20, 0.25, 0.20],
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surface should build");
    let error = sampled_checks(
        &surface,
        &ValidationConfig::default(),
        Some(&[100.0]),
        false,
        true,
        false,
    )
    .expect_err("a middle call above its neighbors' chord violates convexity");
    let message = error.to_string();
    assert!(message.contains("Butterfly"));
    assert!(message.contains("T=1, K=100"));
    assert!(!message.contains("Vertical spread"));
}

#[test]
fn test_calendar_arbitrage_detected_and_fails() {
    let expiries = vec![0.25, 0.5, 1.0];
    let strikes = vec![95.0, 100.0, 105.0];
    let vol_grid = vec![
        // T=0.25
        0.35, 0.40, 0.35, // T=0.5 - lower vol causes calendar arbitrage
        0.18, 0.20, 0.18, // T=1.0
        0.20, 0.22, 0.20,
    ];

    let surface = VolSurface::from_grid(
        "TEST-CALENDAR-ARB",
        &expiries,
        &strikes,
        &vol_grid,
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("should build vol surface for testing");

    let strict_config = ValidationConfig::default();
    let result = sampled_checks(
        &surface,
        &strict_config,
        Some(&[100.0; 3]),
        true,
        false,
        false,
    );
    assert!(result.is_err());

    let err_msg = result.expect_err("Expected validation error").to_string();
    assert!(err_msg.contains("Calendar") || err_msg.contains("calendar"));

    let disabled_config = ValidationConfig {
        check_arbitrage: false,
        ..Default::default()
    };
    let disabled_result = sampled_checks(
        &surface,
        &disabled_config,
        Some(&[100.0; 3]),
        true,
        false,
        false,
    );
    assert!(disabled_result.is_ok());
}

#[test]
fn test_valid_surface_passes_arbitrage_checks() {
    let expiries = vec![0.25, 0.5, 1.0];
    let strikes = vec![90.0, 100.0, 110.0];
    let vol_grid = vec![
        // T=0.25: mild smile that satisfies total-variance convexity
        0.215, 0.21, 0.215, // T=0.5
        0.225, 0.22, 0.225, // T=1.0
        0.245, 0.24, 0.245,
    ];

    let surface = VolSurface::from_grid(
        "TEST-VALID-SURFACE",
        &expiries,
        &strikes,
        &vol_grid,
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("should build valid vol surface");

    let config = ValidationConfig::default();
    assert!(sampled_checks(&surface, &config, Some(&[100.0; 3]), true, false, false).is_ok());
    assert!(sampled_checks(&surface, &config, Some(&[100.0; 3]), false, true, false).is_ok());
    assert!(sampled_checks(&surface, &config, None, false, false, true).is_ok());
    assert!(sampled_checks(&surface, &config, Some(&[100.0; 3]), true, true, true).is_ok());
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
fn sampled_checks_require_full_forward_vectors_and_can_check_bounds_independently() {
    let surface = VolSurface::from_grid(
        "INPUTS",
        &[1.0, 2.0],
        &[90.0, 100.0],
        &[0.2; 4],
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surface");
    let enabled = ValidationConfig::default();
    for forwards in [
        vec![],
        vec![100.0],
        vec![100.0, 0.0],
        vec![100.0, -1.0],
        vec![100.0, f64::NAN],
        vec![100.0, f64::INFINITY],
    ] {
        assert!(sampled_checks(&surface, &enabled, Some(&forwards), true, true, true).is_err());
    }
    let bounded = ValidationConfig {
        max_volatility: 0.1,
        check_arbitrage: false,
        ..enabled
    };
    let err = sampled_checks(&surface, &bounded, None, false, false, true)
        .expect_err("bounds remain active without forwards");
    assert!(err.to_string().contains("volatility"));
}

#[test]
fn calendar_checks_fixed_forward_moneyness_and_respects_tolerance() {
    // Absolute-strike variances increase. At common moneyness 1 the earlier
    // variance is 0.16 and the later variance is 2 × 0.21² at K=190.
    let surface = VolSurface::from_grid(
        "FORWARD-MONEYNESS",
        &[1.0, 2.0],
        &[100.0, 200.0],
        &[0.4, 0.1, 0.3, 0.2],
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surface");
    assert!(
        sampled_checks(
            &surface,
            &ValidationConfig::default(),
            Some(&[100.0, 100.0]),
            true,
            false,
            false
        )
        .is_ok()
    );
    let error = sampled_checks(
        &surface,
        &ValidationConfig::default(),
        Some(&[100.0, 190.0]),
        true,
        false,
        false,
    )
    .expect_err("fixed moneyness violation");
    assert!(error.to_string().contains("fixed forward-moneyness"));
    let config = ValidationConfig {
        tolerance: 0.09,
        ..Default::default()
    };
    assert!(sampled_checks(&surface, &config, Some(&[100.0, 190.0]), true, false, false).is_ok());
    assert!(
        sampled_checks(&surface, &config, Some(&[100.0, 200.0]), true, false, false)
            .expect_err("only a single overlapping node")
            .to_string()
            .contains("Incomplete")
    );
}

#[test]
fn surface_evaluation_failure_is_an_error() {
    let build = |vols: &[f64]| {
        VolSurface::from_grid(
            "OVERFLOW",
            &[1.0, 2.0],
            &[90.0, 100.0],
            vols,
            finstack_quant_core::market_data::surfaces::VolGridOpts {
                secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                quote_type:
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                interpolation_mode:
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("finite input surface")
    };
    let config = ValidationConfig::default();
    let forwards: &[f64] = &[100.0, 110.0];

    // Equal volatilities imply increasing total variance. The exact comparison
    // is possible even though the individual variance levels overflow f64.
    let rising = build(&[1e200; 4]);
    sampled_checks(&rising, &config, Some(forwards), true, false, false)
        .expect("the calendar comparison is well defined");
    let cap_error = sampled_checks(&rising, &config, Some(forwards), true, true, true)
        .expect_err("volatility exceeds the configured cap");
    assert!(
        matches!(cap_error, finstack_quant_core::Error::Validation(message) if message.contains("exceeds cap"))
    );

    // A falling surface needs a reported violation magnitude. Here that
    // quantity itself cannot be represented. Isolate it from the cap check.
    let falling = build(&[1e200, 1e200, 0.2, 0.2]);
    let error = sampled_checks(&falling, &config, Some(forwards), true, false, false)
        .expect_err("unrepresentable calendar spread must fail");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(message) if message.contains("variance decrease is not representable"))
    );
}

#[test]
fn surface_validation_rejects_zero_expiry_and_preserves_small_positive_expiry_nodes() {
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    let opts = VolGridOpts {
        secondary_axis: VolSurfaceAxis::Strike,
        quote_type: VolQuoteType::BlackLognormal,
        interpolation_mode: VolInterpolationMode::Vol,
    };
    assert!(
        VolSurface::from_grid(
            "EXPIRING",
            &[0.0, 1.0],
            &[90.0, 100.0],
            &[0.2; 4],
            opts,
            None
        )
        .is_err(),
        "zero-expiry surface must be rejected"
    );
    let surface = VolSurface::from_grid(
        "EXPIRING",
        &[1e-6, 1.0],
        &[90.0, 100.0],
        &[0.2; 4],
        opts,
        None,
    )
    .expect("small positive-expiry surface");
    sampled_checks(
        &surface,
        &ValidationConfig::default(),
        Some(&[100.0, 105.0]),
        true,
        true,
        true,
    )
    .expect("two supported probes on the common interval and positive total variance");
}
