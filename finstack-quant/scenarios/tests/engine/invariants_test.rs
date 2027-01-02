//! Post-shock invariant tests.
//!
//! Verifies that after applying scenario shocks, market data objects maintain
//! their fundamental invariants:
//! - Discount curves: DF(t) strictly decreasing
//! - Forward curves: forward rates finite and non-negative
//! - Base correlation: all values in [0, 1]
//! - Vol surfaces: all grid values ≥ 0

use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec,
};
use time::macros::date;

#[test]
fn test_discount_curve_df_monotonic_after_parallel_shock() {
    let mut market = MarketContext::new();
    let as_of = date!(2025 - 01 - 01);

    // Build a sample discount curve
    let curve = DiscountCurve::builder("USD_SOFR")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Thirty360)
        .knots(vec![
            (0.25, 0.99),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    market = market.insert(curve).expect("insert market curve");

    // Apply parallel shock
    let scenario = ScenarioSpec {
        id: "parallel_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    // 1Y DF 0.96 with a 50 bp continuous-zero shift.
    let curve = market.get_discount("USD_SOFR").unwrap();
    assert!((curve.df(1.).unwrap() - 0.955211980024975).abs() < 1e-12);
    let knots = curve.knots();
    let dfs = curve.dfs();

    for i in 1..knots.len() {
        assert!(
            dfs[i] < dfs[i - 1],
            "DF not strictly decreasing: DF({}) = {} >= DF({}) = {}",
            knots[i],
            dfs[i],
            knots[i - 1],
            dfs[i - 1]
        );
    }
}

#[test]
fn test_discount_curve_df_monotonic_after_node_shock() {
    let mut market = MarketContext::new();
    let as_of = date!(2025 - 01 - 01);

    // Build a sample discount curve
    let curve = DiscountCurve::builder("USD_SOFR")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Thirty360)
        .knots(vec![
            (0.25, 0.99),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    market = market.insert(curve).expect("insert market curve");

    // Apply node shock (2Y key-rate bump)
    let scenario = ScenarioSpec {
        id: "node_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            nodes: vec![("2Y".into(), 25.0)],
            match_mode: finstack_quant_scenarios::TenorMatchMode::Interpolate,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    // 2Y DF 0.92 with a 25 bp continuous-zero shift.
    let curve = market.get_discount("USD_SOFR").unwrap();
    assert!((curve.df(2.).unwrap() - 0.9154114808572678).abs() < 1e-12);
    let knots = curve.knots();
    let dfs = curve.dfs();

    for i in 1..knots.len() {
        assert!(
            dfs[i] < dfs[i - 1],
            "DF not strictly decreasing after node shock: DF({}) = {} >= DF({}) = {}",
            knots[i],
            dfs[i],
            knots[i - 1],
            dfs[i - 1]
        );
    }
}

/// Projection-factor curve with 5.0%-5.5% continuously compounded zero rates.
fn sample_forward_curve(as_of: time::Date) -> ForwardCurve {
    ForwardCurve::from_zero_rates(
        "USD_LIBOR_3M",
        as_of,
        &[
            (0.25, 0.05),
            (0.5, 0.051),
            (1.0, 0.052),
            (2.0, 0.053),
            (5.0, 0.055),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

/// Assert finite positive factors and finite non-negative simple forwards
/// between consecutive knots.
fn assert_period_forwards_finite_non_negative(curve: &ForwardCurve, label: &str, rates: [f64; 5]) {
    assert_eq!(curve.knots(), &[0., 0.25, 0.5, 1., 2., 5.]);
    for (i, &factor) in curve.factors().iter().enumerate() {
        assert!(
            factor.is_finite() && factor > 0.0,
            "Projection factor at index {i} is invalid after {label}: {factor}"
        );
    }
    // Quoted accrual intervals and simple forwards from the shifted
    // continuous zeros, computed offline. Allow roundoff only.
    for ((t1, t2, accrual), expected) in [
        (0., 0.25, 0.25),
        (0.25, 0.5, 0.25),
        (0.5, 1., 0.5),
        (1., 2., 1.),
        (2., 5., 3.),
    ]
    .into_iter()
    .zip(rates)
    {
        let fwd = curve.rate_between(t1, t2, accrual).unwrap();
        assert!(
            (fwd - expected).abs() < 1e-12,
            "{label} {t1}-{t2}: {fwd} vs {expected}"
        );
        assert!(
            fwd.is_finite() && fwd >= 0.0,
            "Forward rate over [{t1}, {t2}] is invalid after {label}: {fwd}"
        );
    }
}

#[test]
fn test_forward_curve_rates_finite_after_parallel_shock() {
    let mut market = MarketContext::new();
    let as_of = date!(2025 - 01 - 01);

    let curve = sample_forward_curve(as_of);

    market = market.insert(curve).expect("insert market curve");

    // Apply parallel shock
    let scenario = ScenarioSpec {
        id: "parallel_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Forward,
            curve_id: "USD_LIBOR_3M".into(),
            discount_curve_id: None,
            bp: 100.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    let curve = market.get_forward("USD_LIBOR_3M").unwrap();
    assert_period_forwards_finite_non_negative(
        &curve,
        "parallel shock",
        [
            0.06045225846287591,
            0.062482992233242995,
            0.06400275119129187,
            0.06609239876150524,
            0.07339398863329084,
        ],
    );
}

#[test]
fn test_forward_curve_rates_finite_after_node_shock() {
    let mut market = MarketContext::new();
    let as_of = date!(2025 - 01 - 01);

    let curve = sample_forward_curve(as_of);

    market = market.insert(curve).expect("insert market curve");

    // Apply node shock
    let scenario = ScenarioSpec {
        id: "node_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Forward,
            curve_id: "USD_LIBOR_3M".into(),
            discount_curve_id: None,
            nodes: vec![("1Y".into(), 50.0)],
            match_mode: finstack_quant_scenarios::TenorMatchMode::Interpolate,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    // A single interpolated node is a flat shock curve: every pillar's
    // continuous zero rises 50bp (0.055, 0.056, 0.057, 0.058, 0.060 at
    // 0.25/0.5/1/2/5Y), so each simple forward is
    // (exp(z₂t₂ − z₁t₁) − 1)/accrual, e.g. (exp(0.055·0.25) − 1)/0.25 =
    // 0.05537986404677575 for the first quarter.
    let curve = market.get_forward("USD_LIBOR_3M").unwrap();
    assert_period_forwards_finite_non_negative(
        &curve,
        "node shock",
        [
            0.05537986404677575,
            0.05740806098577966,
            0.05884918895026159,
            0.06077524074015894,
            0.06733860769876714,
        ],
    );
}

#[test]
fn test_base_correlation_bounds_after_parallel_shock() {
    let mut market = MarketContext::new();

    // Build a sample base correlation curve (percentage detachments per convention).
    let curve = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![
            (3.0, 0.20),
            (7.0, 0.35),
            (10.0, 0.45),
            (15.0, 0.55),
            (30.0, 0.70),
        ])
        .build()
        .unwrap();

    market = market.insert(curve).expect("insert market curve");
    crate::common::bind_cdx(&mut market);

    // Apply parallel shock (additive)
    let scenario = ScenarioSpec {
        id: "parallel_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX_IG".into(),
            points: 0.15,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let as_of = date!(2025 - 01 - 01);
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    let curve = market.get_base_correlation("CDX_IG").unwrap();
    let expected = [0.35, 0.50, 0.60, 0.70, 0.85];
    assert_eq!(curve.correlations().len(), expected.len());
    for (i, (&corr, &exp)) in curve.correlations().iter().zip(&expected).enumerate() {
        assert!(
            (corr - exp).abs() < 1e-12,
            "Correlation at index {i}: expected {exp}, got {corr}"
        );
    }
}

#[test]
fn parallel_base_correlation_shock_rejects_invalid_replacement() {
    let curve = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![(3.0, 0.20), (30.0, 0.70)])
        .build()
        .unwrap();
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    crate::common::bind_cdx(&mut market);
    let scenario = ScenarioSpec {
        id: "parallel_clamp".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX_IG".into(),
            points: 0.40,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };

    let err = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect_err("parallel shift above 1.0 must fail validation");
    assert!(
        matches!(
            err,
            finstack_quant_scenarios::Error::Core(finstack_quant_core::Error::Validation(_))
        ),
        "unexpected error variant: {err:?}"
    );
    assert!(
        err.to_string()
            .contains("base correlation must be finite and in [0, 1]"),
        "{err}"
    );
    assert_eq!(
        market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.20, 0.70]
    );
}

#[test]
fn test_base_correlation_bounds_after_bucket_shock() {
    let mut market = MarketContext::new();

    // Build a sample base correlation curve
    let curve = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![
            (3.0, 0.20),
            (7.0, 0.35),
            (10.0, 0.45),
            (15.0, 0.55),
            (30.0, 0.70),
        ])
        .build()
        .unwrap();

    market = market.insert(curve).expect("insert market curve");
    crate::common::bind_cdx(&mut market);

    // Apply bucket shock to 7% and 15% detachment points
    let scenario = ScenarioSpec {
        id: "bucket_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![700, 1500]),
            points: 0.25,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let as_of = date!(2025 - 01 - 01);
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    let curve = market.get_base_correlation("CDX_IG").unwrap();
    let expected = [0.20, 0.60, 0.45, 0.80, 0.70];
    assert_eq!(curve.correlations().len(), expected.len());
    for (i, (&corr, &exp)) in curve.correlations().iter().zip(&expected).enumerate() {
        assert!(
            (corr - exp).abs() < 1e-12,
            "Correlation at index {i} after bucket shock: expected {exp}, got {corr}"
        );
    }
}

#[test]
fn test_vol_surface_non_negative_after_parallel_shock() {
    let base_rows: [[f64; 5]; 4] = [
        [0.25, 0.22, 0.20, 0.22, 0.25],
        [0.24, 0.21, 0.19, 0.21, 0.24],
        [0.23, 0.20, 0.18, 0.20, 0.23],
        [0.22, 0.19, 0.17, 0.19, 0.22],
    ];
    let expected_cases: [(f64, [[f64; 5]; 4]); 3] = [
        (
            20.0,
            [
                [0.30, 0.264, 0.24, 0.264, 0.30],
                [0.288, 0.252, 0.228, 0.252, 0.288],
                [0.276, 0.24, 0.216, 0.24, 0.276],
                [0.264, 0.228, 0.204, 0.228, 0.264],
            ],
        ),
        (
            -50.0,
            [
                [0.125, 0.11, 0.10, 0.11, 0.125],
                [0.12, 0.105, 0.095, 0.105, 0.12],
                [0.115, 0.10, 0.09, 0.10, 0.115],
                [0.11, 0.095, 0.085, 0.095, 0.11],
            ],
        ),
        (-100.0, [[0.0; 5]; 4]),
    ];

    for (pct, expected_rows) in expected_cases {
        let mut market = MarketContext::new();
        let surface = finstack_quant_core::market_data::surfaces::VolSurface::builder("SPX_VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[90.0, 95.0, 100.0, 105.0, 110.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&base_rows[0])
            .row(&base_rows[1])
            .row(&base_rows[2])
            .row(&base_rows[3])
            .build()
            .unwrap();
        market = market.insert_surface(surface);

        let scenario = ScenarioSpec {
            id: "parallel_shock".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "SPX_VOL".into(),
                pct,
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        let as_of = date!(2025 - 01 - 01);
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };

        engine.apply(&scenario, &mut ctx).unwrap();

        let surface = market.get_surface("SPX_VOL").unwrap();
        let expiries = surface.expiries().to_vec();
        let strikes = surface.secondary_values().to_vec();

        for (r, &expiry) in expiries.iter().enumerate() {
            for (c, &strike) in strikes.iter().enumerate() {
                let vol =
                    finstack_quant_models::volatility::get_surface_vol(&surface, expiry, strike)
                        .expect("grid points are in bounds");
                let expected = expected_rows[r][c];
                assert!(
                    (vol - expected).abs() < 1e-12,
                    "pct={pct} vol at ({expiry}, {strike}): expected {expected}, got {vol}"
                );
            }
        }
    }
}

#[test]
fn test_vol_surface_non_negative_after_bucket_shock() {
    let as_of = date!(2025 - 01 - 01);
    let clock = finstack_quant_core::dates::VolatilityClock::new(
        as_of,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::dates::DayCountContextState::default(),
    )
    .expect("valid clock");
    // ACT/365F from Jan 1, 2025 spans 90, 181, 365 and 730 days respectively.
    let expiries = [0.2465753424657534, 0.4958904109589041, 1.0, 2.0];

    let expected_cases: [(f64, [[f64; 5]; 4]); 3] = [
        (
            30.0,
            [
                [0.25, 0.286, 0.26, 0.22, 0.25],
                [0.24, 0.21, 0.19, 0.21, 0.24],
                [0.23, 0.26, 0.234, 0.20, 0.23],
                [0.22, 0.19, 0.17, 0.19, 0.22],
            ],
        ),
        (
            -50.0,
            [
                [0.25, 0.11, 0.10, 0.22, 0.25],
                [0.24, 0.21, 0.19, 0.21, 0.24],
                [0.23, 0.10, 0.09, 0.20, 0.23],
                [0.22, 0.19, 0.17, 0.19, 0.22],
            ],
        ),
        (
            -100.0,
            [
                [0.25, 0.0, 0.0, 0.22, 0.25],
                [0.24, 0.21, 0.19, 0.21, 0.24],
                [0.23, 0.0, 0.0, 0.20, 0.23],
                [0.22, 0.19, 0.17, 0.19, 0.22],
            ],
        ),
    ];

    for (pct, expected_rows) in expected_cases {
        let mut market = MarketContext::new();
        let surface = finstack_quant_core::market_data::surfaces::VolSurface::builder("SPX_VOL")
            .expiries(&expiries)
            .secondary_values(&[90.0, 95.0, 100.0, 105.0, 110.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .expiry_clock(clock.clone())
            .row(&[0.25, 0.22, 0.20, 0.22, 0.25])
            .row(&[0.24, 0.21, 0.19, 0.21, 0.24])
            .row(&[0.23, 0.20, 0.18, 0.20, 0.23])
            .row(&[0.22, 0.19, 0.17, 0.19, 0.22])
            .build()
            .unwrap();
        market = market.insert_surface(surface);

        let scenario = ScenarioSpec {
            id: "bucket_shock".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::VolSurfaceBucketPct {
                vol_surface_id: "SPX_VOL".into(),
                expiries: Some(vec!["3M".into(), "1Y".into()]),
                secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                    axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                    values: vec![95.0, 100.0],
                }),
                pct,
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };

        engine.apply(&scenario, &mut ctx).unwrap();

        let surface = market.get_surface("SPX_VOL").unwrap();
        let expiries = surface.expiries().to_vec();
        let strikes = surface.secondary_values().to_vec();

        for (r, &expiry) in expiries.iter().enumerate() {
            for (c, &strike) in strikes.iter().enumerate() {
                let vol =
                    finstack_quant_models::volatility::get_surface_vol(&surface, expiry, strike)
                        .expect("grid points are in bounds");
                let expected = expected_rows[r][c];
                assert!(
                    (vol - expected).abs() < 1e-12,
                    "pct={pct} vol at ({expiry}, {strike}): expected {expected}, got {vol}"
                );
            }
        }
    }
}
