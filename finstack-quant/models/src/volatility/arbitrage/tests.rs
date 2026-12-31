use super::*;
use crate::volatility::VolBoundary;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};

/// Flat vol surface: constant 20% vol everywhere. Must pass all checks.
fn flat_surface() -> VolSurface {
    VolSurface::builder("FLAT-20")
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20])
        .build()
        .expect("flat surface should build")
}

/// Clean smile surface: strongly convex in strike (total variance is
/// quadratic), term structure with total variance strictly increasing.
/// Should pass butterfly and calendar spread checks.
fn clean_smile_surface() -> VolSurface {
    VolSurface::builder("CLEAN-SMILE")
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.35, 0.27, 0.20, 0.27, 0.35])
        .row(&[0.33, 0.26, 0.20, 0.26, 0.33])
        .row(&[0.31, 0.25, 0.20, 0.25, 0.31])
        .build()
        .expect("clean smile should build")
}

/// Surface with butterfly violation: non-convex strike profile at T=1.0.
/// The middle strike has vol lower than what convexity allows.
fn butterfly_violation_surface() -> VolSurface {
    VolSurface::builder("BUTTERFLY-BAD")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.30, 0.25, 0.20, 0.25, 0.30]) // T=0.5 clean
        .row(&[0.22, 0.25, 0.30, 0.25, 0.22]) // T=1.0 concave in total var
        .build()
        .expect("butterfly violation surface should build")
}

/// Surface with calendar spread violation: T=2 has lower total variance
/// than T=1 at certain strikes.
fn calendar_spread_violation_surface() -> VolSurface {
    // T=1.0: vol = 0.25 -> total var = 0.0625
    // T=2.0: vol = 0.15 -> total var = 0.045 < 0.0625 => violation
    VolSurface::builder("CALENDAR-BAD")
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.30, 0.25, 0.20, 0.25, 0.30])
        .row(&[0.30, 0.25, 0.25, 0.25, 0.30]) // T=1.0 higher vol
        .row(&[0.20, 0.15, 0.15, 0.15, 0.20]) // T=2.0 much lower vol
        .build()
        .expect("calendar spread violation surface should build")
}

#[test]
fn sampled_call_constraints_compare_exact_excess_including_the_anchor() {
    let screen = |strikes: &[f64], tolerance| {
        let surface = VolSurface::builder("LARGE-FORWARD")
            .expiries(&[1.0])
            .secondary_values(strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&vec![0.0; strikes.len()])
            .build()
            .expect("valid zero-volatility surface");
        check_surface(
            &surface,
            &ArbitrageCheckConfig {
                forward_prices: Some(vec![1e16]),
                price_abs_tol: Some(tolerance),
                ..Default::default()
            },
        )
        .expect("report")
    };
    // The first represented premium rounds to F. Both the exact width and
    // the anchor chord are F-1, which rounds back to F in binary64.
    let failed = screen(&[1.0, 1e16], 0.5);
    assert_eq!(failed.status, ArbitrageStatus::Failed);
    assert_eq!(failed.counts_by_type[&ArbitrageType::VerticalSpread], 1);
    assert_eq!(failed.counts_by_type[&ArbitrageType::Butterfly], 1);
    assert_eq!(failed.coverage[0].evaluated, 5);
    assert_eq!(screen(&[1.0, 1e16], 1.0).status, ArbitrageStatus::Passed);
    // F-3 rounds down to F-4. Bounds still apply to a single observation.
    let single = screen(&[3.0], 0.5);
    assert_eq!(single.counts_by_type[&ArbitrageType::PremiumBounds], 1);
    assert_eq!(single.coverage[0].evaluated, 2);
    assert_eq!(screen(&[3.0], 1.0).status, ArbitrageStatus::Incomplete);
}

#[test]
fn sparse_quotes_retain_known_breaches_and_missing_coverage() {
    let screen = |row: &[f64]| {
        let market = VolSurface::builder("TWO-STRIKES")
            .expiries(&[1.0])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(row)
            .build()
            .expect("positive quotes");
        check_surface(
            &market,
            &ArbitrageCheckConfig {
                forward_prices: Some(vec![100.0]),
                price_abs_tol: Some(1e-10),
                total_variance_abs_tol: Some(1e-10),
                ..Default::default()
            },
        )
        .expect("report")
    };
    let clean = screen(&[0.2, 0.2]);
    assert_eq!(clean.status, ArbitrageStatus::Incomplete);
    assert!(clean.violations.is_empty());
    let bad = screen(&[0.1, 0.5]);
    assert_eq!(bad.status, ArbitrageStatus::Failed);
    assert!(
        bad.violations
            .iter()
            .any(|v| v.violation_type == ArbitrageType::VerticalSpread)
    );
    assert!(
        bad.coverage
            .iter()
            .any(|c| c.status == ArbitrageStatus::Incomplete)
    );
    let mut wire = serde_json::to_value(&bad).expect("report JSON");
    assert!(serde_json::from_value::<ArbitrageReport>(wire.clone()).is_ok());
    wire["status"] = "passed".into();
    assert!(serde_json::from_value::<ArbitrageReport>(wire).is_err());
}

#[test]
fn calendar_coverage_counts_each_expiry_pair_and_preserves_gap_diagnostics() {
    // Five shared knots, one point of contact, then disjoint quoted support.
    let report = check_surface(
        &flat_surface(),
        &ArbitrageCheckConfig {
            check_butterfly: false,
            total_variance_abs_tol: Some(1e-10),
            check_local_vol_density: false,
            forward_prices: Some(vec![80.0, 80.0, 120.0, 240.0]),
            ..Default::default()
        },
    )
    .expect("calendar report");
    assert_eq!(report.status, ArbitrageStatus::Incomplete);
    let calendar = &report.coverage[0];
    assert_eq!((calendar.evaluated, calendar.required), (6, 9));
    assert_eq!(calendar.status, ArbitrageStatus::Incomplete);
    assert!(calendar.gaps[0].contains("Point-only"));
    assert!(calendar.gaps[1].contains("No common"));

    let wire = serde_json::to_value(&report).expect("report wire");
    let restored: ArbitrageReport = serde_json::from_value(wire).expect("restore report");
    assert_eq!(restored.coverage[0].gaps, calendar.gaps);
}

#[test]
fn every_forward_check_requires_exactly_one_price_per_expiry() {
    let surface = clean_smile_surface();
    for family in 0..4 {
        for forwards in [
            vec![],
            vec![100.0],
            vec![100.0; 2],
            vec![100.0; 4],
            vec![100.0, 0.0, 100.0],
        ] {
            let config = ArbitrageCheckConfig {
                check_butterfly: family == 0,
                total_variance_abs_tol: (family == 1).then_some(1e-10),
                check_local_vol_density: family == 2,
                price_abs_tol: (family == 3).then_some(1e-10),
                forward_prices: Some(forwards),
                ..Default::default()
            };
            assert!(check_surface(&surface, &config).is_err());
        }
    }
}

#[test]
fn check_surface_preserves_per_expiry_local_vol_behavior() {
    let surface = calendar_spread_violation_surface();
    let config = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(1e-10),
        check_butterfly: true,
        check_local_vol_density: true,
        forward_prices: Some(vec![100.0, 101.0, 102.0]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("surface check");
    assert_eq!(report.status, ArbitrageStatus::Failed);
    assert_eq!(report.vol_surface_id, "CALENDAR-BAD");
    // Independent quadratic fits in log-strike give positive density at
    // every node. Only the final time slopes are negative. K=80 at 2y
    // maps below the 1y support, leaving four valid negative slopes.
    // All eight distinct K/F knots on the shared 1y–2y support lose
    // total variance. No such drop occurs from six months to one year.
    assert_eq!(
        report.counts_by_type.get(&ArbitrageType::LocalVolTimeSlope),
        Some(&4)
    );
    assert_eq!(
        report.counts_by_type.get(&ArbitrageType::CalendarSpread),
        Some(&8)
    );
    assert_eq!(report.counts_by_type.len(), 2);
    assert_eq!(report.violations.len(), 12);
    // NumPy interpolation of the displaced strike grids, with a
    // one-sided final derivative. Allow only interpolation roundoff.
    for (strike, magnitude) in [
        (90.0, 0.019725346020761245),
        (100.0, 0.0175),
        (110.0, 0.0175),
        (120.0, 0.0065051903114186765),
    ] {
        let violation = report
            .violations
            .iter()
            .find(|v| {
                v.violation_type == ArbitrageType::LocalVolTimeSlope && v.location.strike == strike
            })
            .expect("negative two-year time slope");
        assert_eq!(violation.location.expiry, 2.0);
        assert!((violation.magnitude - magnitude).abs() < 1e-14);
    }
}

#[test]
fn flat_surface_passes_all_checks() {
    let surface = flat_surface();
    let config = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(1e-10),
        check_butterfly: true,
        check_local_vol_density: true,
        forward_prices: Some(vec![100.0; surface.expiries().len()]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("arbitrage check should succeed");

    assert!(
        report.status == ArbitrageStatus::Passed,
        "Flat surface should pass all checks. Violations: {:?}",
        report
            .violations
            .iter()
            .map(|v| &v.description)
            .collect::<Vec<_>>()
    );
    assert!(report.violations.is_empty());
}

#[test]
fn clean_smile_passes_butterfly_and_calendar() {
    let surface = clean_smile_surface();
    let config = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(1e-10),
        check_butterfly: true,
        check_local_vol_density: true,
        forward_prices: Some(vec![100.0; surface.expiries().len()]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("arbitrage check should succeed");

    // Filter to non-density checks (butterfly and calendar only)
    let butterfly_violations: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.violation_type == ArbitrageType::Butterfly)
        .collect();
    let calendar_violations: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.violation_type == ArbitrageType::CalendarSpread)
        .collect();

    assert!(
        butterfly_violations.is_empty(),
        "Clean smile should pass butterfly check. Violations: {:?}",
        butterfly_violations
            .iter()
            .map(|v| &v.description)
            .collect::<Vec<_>>()
    );
    assert!(
        calendar_violations.is_empty(),
        "Clean smile should pass calendar spread check. Violations: {:?}",
        calendar_violations
            .iter()
            .map(|v| &v.description)
            .collect::<Vec<_>>()
    );
}

#[test]
fn butterfly_violation_detected() {
    let surface = butterfly_violation_surface();
    let config = ArbitrageCheckConfig {
        check_butterfly: true,
        total_variance_abs_tol: None,
        check_local_vol_density: false,
        forward_prices: Some(vec![100.0; surface.expiries().len()]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("arbitrage check should succeed");

    let butterfly_violations: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.violation_type == ArbitrageType::Butterfly)
        .collect();

    assert!(
        !butterfly_violations.is_empty(),
        "Should detect butterfly violation on concave smile"
    );

    // Violation should be at T=1.0 (the concave slice)
    assert!(
        butterfly_violations
            .iter()
            .any(|v| (v.location.expiry - 1.0).abs() < 0.01),
        "Butterfly violation should be at T=1.0"
    );
}

#[test]
fn calendar_spread_violation_detected() {
    let surface = calendar_spread_violation_surface();
    let config = ArbitrageCheckConfig {
        check_butterfly: false,
        total_variance_abs_tol: Some(1e-10),
        check_local_vol_density: false,
        forward_prices: Some(vec![100.0; surface.expiries().len()]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("arbitrage check should succeed");

    // With constant forwards the five cash strikes are the full set of
    // common knots. The wings drop from 0.09 to 0.08 in total variance
    // and all interior quotes drop from 0.0625 to 0.045.
    assert_eq!(report.status, ArbitrageStatus::Failed);
    assert_eq!(
        report.counts_by_type.get(&ArbitrageType::CalendarSpread),
        Some(&5)
    );
    assert_eq!(report.violations.len(), 5);
    for (strike, magnitude) in [
        (80.0, 0.01),
        (90.0, 0.0175),
        (100.0, 0.0175),
        (110.0, 0.0175),
        (120.0, 0.01),
    ] {
        let violation = report
            .violations
            .iter()
            .find(|v| v.location.strike == strike)
            .expect("calendar drop at shared strike");
        assert_eq!(violation.violation_type, ArbitrageType::CalendarSpread);
        assert_eq!(violation.location.expiry, 2.0);
        assert_eq!(violation.location.adjacent_expiry, Some(1.0));
        assert!((violation.magnitude - magnitude).abs() < 1e-14);
    }
}

#[test]
fn single_expiry_surface_no_calendar_violations() {
    let surface = VolSurface::builder("SINGLE-EXP")
        .expiries(&[1.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.30, 0.25, 0.20, 0.25, 0.30])
        .build()
        .expect("single expiry surface should build");

    let config = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(1e-10),
        check_butterfly: false,
        check_local_vol_density: false,
        forward_prices: Some(vec![100.0; surface.expiries().len()]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("arbitrage check should succeed");

    assert!(
        report.violations.is_empty(),
        "Single expiry surface should have no calendar spread violations"
    );
}

#[test]
fn two_strikes_no_butterfly_violations() {
    let surface = VolSurface::builder("TWO-STRIKES")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.25, 0.25])
        .row(&[0.24, 0.24])
        .build()
        .expect("two strikes surface should build");

    let config = ArbitrageCheckConfig {
        check_butterfly: true,
        total_variance_abs_tol: None,
        check_local_vol_density: false,
        forward_prices: Some(vec![100.0; surface.expiries().len()]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("arbitrage check should succeed");

    let butterfly_violations: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.violation_type == ArbitrageType::Butterfly)
        .collect();
    assert!(
        butterfly_violations.is_empty(),
        "Two-strike surface should skip butterfly check (needs 3+ strikes)"
    );
}

#[test]
fn bounds_only_accepts_a_normal_volatility_tenor_surface() {
    let surface = VolSurface::builder("normal-swaptions")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[5.0, 10.0])
        .secondary_axis(VolSurfaceAxis::Tenor)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .rows(&[vec![0.01, 0.02], vec![0.01, 0.01]])
        .build()
        .expect("normal tenor surface");
    let config = ArbitrageCheckConfig {
        check_butterfly: false,
        total_variance_abs_tol: None,
        check_local_vol_density: false,
        price_abs_tol: None,
        max_volatility: Some(0.015),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("normal volatility bounds");
    assert_eq!(report.violations.len(), 1);
    let finding = &report.violations[0];
    assert_eq!(finding.violation_type, ArbitrageType::VolatilityBounds);
    assert_eq!(finding.location.strike, 10.0);
    assert!((finding.magnitude - 0.005).abs() < 1e-12);

    let with_calendar_spreads = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(1e-10),
        forward_prices: Some(vec![0.02, 0.03]),
        ..config
    };
    assert!(check_surface(&surface, &with_calendar_spreads).is_err());
}

#[test]
fn config_rejects_enabled_checks_without_forwards() {
    let surface = flat_surface();
    let config = ArbitrageCheckConfig {
        check_butterfly: true,
        total_variance_abs_tol: Some(1e-10),
        check_local_vol_density: true,
        ..Default::default()
    };
    assert!(check_surface(&surface, &config).is_err());
}

#[test]
fn report_serialization_round_trip() {
    let surface = calendar_spread_violation_surface();
    let config = ArbitrageCheckConfig {
        total_variance_abs_tol: Some(1e-10),
        check_butterfly: true,
        check_local_vol_density: true,
        forward_prices: Some(vec![100.0; surface.expiries().len()]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).expect("arbitrage check should succeed");

    assert!(
        !report.violations.is_empty(),
        "Should have violations on dirty surface"
    );

    // Serialize to JSON
    let json = serde_json::to_string(&report).expect("report should serialize");

    // Deserialize back
    let deserialized: ArbitrageReport =
        serde_json::from_str(&json).expect("report should deserialize");

    assert_eq!(report.vol_surface_id, deserialized.vol_surface_id);
    assert_eq!(report.status, deserialized.status);
    assert_eq!(report.violations.len(), deserialized.violations.len());
}

#[test]
fn config_serialization_round_trip() {
    let config = ArbitrageCheckConfig {
        check_butterfly: true,
        total_variance_abs_tol: None,
        check_local_vol_density: true,
        forward_prices: Some(vec![100.0, 101.0]),
        price_abs_tol: Some(1e-8),
        ..Default::default()
    };

    let json = serde_json::to_string(&config).expect("config should serialize");
    let deserialized: ArbitrageCheckConfig =
        serde_json::from_str(&json).expect("config should deserialize");

    assert_eq!(config.check_butterfly, deserialized.check_butterfly);
    assert_eq!(
        config.total_variance_abs_tol,
        deserialized.total_variance_abs_tol
    );
    assert_eq!(config.forward_prices, deserialized.forward_prices);
    assert_eq!(config.price_abs_tol, deserialized.price_abs_tol);

    // schema-rejection-test: the retired scalar key is not an alias.
    let mut retired = serde_json::to_value(&config).expect("serialize config fixture");
    retired["forward"] = serde_json::json!(100.0);
    assert!(serde_json::from_value::<ArbitrageCheckConfig>(retired).is_err());
}

#[test]
fn calendar_checks_later_only_knots_and_never_flat_wings() {
    let surface = VolSurface::builder("CALENDAR-UNION")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.2; 3])
        .row(&[0.3, 0.1, 0.3])
        .build()
        .expect("calendar surface");
    let screen = |later| {
        check_surface(
            &surface,
            &ArbitrageCheckConfig {
                forward_prices: Some(vec![100.0, later]),
                total_variance_abs_tol: Some(0.0),
                ..Default::default()
            },
        )
        .expect("screen")
    };
    let report = screen(110.0);
    assert_eq!(report.status, ArbitrageStatus::Failed);
    let breach = &report.violations[0];
    assert!((breach.magnitude - 0.02).abs() < 1e-15);
    assert_eq!(breach.location.strike, 100.0);
    assert_eq!(breach.location.expiry, 2.0);
    for later in [150.0, 200.0] {
        assert_eq!(screen(later).status, ArbitrageStatus::Incomplete);
    }
}

#[test]
fn irregular_time_stencil_recovers_quadratic_and_detects_interior_drop() {
    use crate::volatility::local_vol::{ImpliedWingPolicy, LocalVolSurface};
    // The input annual vols correspond to total variances [0.01,0.04,0.25]
    // and [0.02,0.04,0.039,0.09]. The second grid's interior derivative
    // is -0.007272727272727273 by independent quadratic interpolation.
    let grid = |times: &[f64], vols: &[f64]| {
        let rows: Vec<_> = vols.iter().map(|&v| vec![v; 3]).collect();
        VolSurface::builder("IRREGULAR")
            .expiries(times)
            .secondary_values(&[90.0, 100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .rows(&rows)
            .build()
            .expect("surface")
    };
    let surface = grid(
        &[1.0, 2.0, 5.0],
        &[0.1, 0.1414213562373095, 0.22360679774997896],
    );
    let local = LocalVolSurface::from_implied_vol(
        &surface,
        &[100.0; 3],
        ImpliedWingPolicy::Strict,
        None,
        None,
    )
    .expect("local");
    assert!((local.value(2.0, 100.0, VolBoundary::Flat).unwrap() - 0.2).abs() < 1e-13);
    let drift = &[100.0, 110.0, 120.0];
    assert!(
        LocalVolSurface::from_implied_vol(&surface, drift, ImpliedWingPolicy::Strict, None, None)
            .is_err()
    );
    assert!(
        LocalVolSurface::from_implied_vol(&surface, drift, ImpliedWingPolicy::Flat, None, None)
            .is_ok()
    );
    let falling = grid(
        &[1.0, 2.0, 2.1, 5.0],
        &[
            0.1414213562373095,
            0.1414213562373095,
            0.13627702877384937,
            0.1341640786499874,
        ],
    );
    assert!(
        LocalVolSurface::from_implied_vol(
            &falling,
            &[100.0; 4],
            ImpliedWingPolicy::Strict,
            None,
            None
        )
        .is_err()
    );
    let report = check_surface(
        &falling,
        &ArbitrageCheckConfig {
            forward_prices: Some(vec![100.0; 4]),
            check_local_vol_density: true,
            ..Default::default()
        },
    )
    .expect("report");
    assert!(
        report
            .violations
            .iter()
            .any(|f| f.location.expiry == 2.0 && (f.magnitude - 0.007272727272727273).abs() < 1e-13)
    );
}

#[test]
fn calendar_compares_the_complete_variance_drop_with_the_absolute_tolerance() {
    // Both row variances round to 0.015625 when evaluated separately.
    let surface = VolSurface::builder("THIN-CALENDAR-DROP")
        .expiries(&[0.25, 3.0])
        .secondary_values(&[90.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.25; 2])
        .row(&[0.07216878364870322; 2])
        .build()
        .expect("surface");
    let report = |tolerance| {
        check_surface(
            &surface,
            &ArbitrageCheckConfig {
                forward_prices: Some(vec![100.0; 2]),
                total_variance_abs_tol: Some(tolerance),
                ..Default::default()
            },
        )
        .expect("valid screen")
    };
    let strict = report(0.0);
    assert_eq!(strict.status, ArbitrageStatus::Failed);
    assert!((strict.violations[0].magnitude / 1.810549555250244e-18 - 1.0).abs() < 1e-14);
    assert_eq!(report(2e-18).status, ArbitrageStatus::Passed);
}

#[test]
fn a_zero_centre_limits_density_but_does_not_hide_a_falling_time_slope() {
    let surface = VolSurface::builder("ZERO-END")
        .expiries(&[1., 2.])
        .secondary_values(&[90., 100., 110.])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.25; 3])
        .row(&[0.; 3])
        .build()
        .unwrap();
    let report = check_surface(
        &surface,
        &ArbitrageCheckConfig {
            check_local_vol_density: true,
            forward_prices: Some(vec![100.; 2]),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.coverage[0].status, ArbitrageStatus::Incomplete);
    assert_eq!(report.coverage[0].evaluated, 3);
    assert_eq!(report.coverage[1].evaluated, 6);
    assert_eq!(report.status, ArbitrageStatus::Failed);
    // The one-year loss of 1/16 total variance is exact at both endpoints.
    assert_eq!(report.counts_by_type[&ArbitrageType::LocalVolTimeSlope], 6);
    for finding in &report.violations {
        assert_eq!(finding.magnitude, 0.0625);
    }
    let mut raw = serde_json::to_value(report).unwrap();
    raw["violations"][0]["magnitude"] = serde_json::json!(-1.);
    assert!(serde_json::from_value::<ArbitrageReport>(raw).is_err());
}

#[test]
fn dupire_probe_region_restricts_reporting_while_using_outside_knots() {
    let surface = calendar_spread_violation_surface();
    let mut config = ArbitrageCheckConfig {
        check_local_vol_density: true,
        dupire_region: Some([2, 3, 2, 3]),
        forward_prices: Some(vec![100.; 3]),
        ..Default::default()
    };
    let report = check_surface(&surface, &config).unwrap();
    assert_eq!(report.status, ArbitrageStatus::Failed);
    assert_eq!(report.violations.len(), 1);
    assert_eq!(
        report.violations[0].violation_type,
        ArbitrageType::LocalVolTimeSlope
    );
    assert!(
        report
            .coverage
            .iter()
            .all(|row| row.evaluated == 1 && row.required == 1)
    );
    config.dupire_region = Some([0, 0, 1, 3]);
    assert!(check_surface(&surface, &config).is_err());
}
