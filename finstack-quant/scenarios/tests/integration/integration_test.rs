//! Integration tests for scenarios crate.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, compose_scenarios,
};
use finstack_quant_statements::types::FinancialModelSpec;
use time::Month;

#[test]
fn test_curve_parallel_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    for (case_id, bp, expected_df_1y, expected_df_5y) in [
        ("up", 50.0_f64, 0.9751122296088287, 0.8777789208254994),
        ("down", -50.0_f64, 0.984912270442213, 0.922783608471986),
    ] {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let scenario = ScenarioSpec {
            id: format!("rate_shock_{case_id}"),
            name: Some(format!("Rate Shock {case_id}")),
            description: None,
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            calendar: None,
            as_of: base_date,
        };

        let report = engine.apply(&scenario, &mut ctx).unwrap();
        assert_eq!(report.operations_applied, 1, "{case_id} shock");

        // A parallel bump shifts continuously-compounded zeros by exactly the
        // requested size: DF_bumped(t) = DF(t) * exp(-bp/10_000 * t).
        let bumped_curve = market.get_discount("USD-OIS").unwrap();
        let df_1y = bumped_curve.df(1.0).unwrap();
        assert!(
            (df_1y - expected_df_1y).abs() < 1e-12,
            "{case_id} shock: expected DF(1Y) ~= {expected_df_1y:.6}, got {df_1y:.6}"
        );

        let df_5y = bumped_curve.df(5.0).unwrap();
        assert!(
            (df_5y - expected_df_5y).abs() < 1e-12,
            "{case_id} 5y {df_5y}"
        );
    }
}

#[test]
fn test_equity_price_shock() {
    // Setup market with equity price
    let mut market = MarketContext::new().insert_price(
        "SPY",
        MarketScalar::price(Money::new(450.0, Currency::USD).expect("valid money fixture")),
    );

    // Setup empty model
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    // Create scenario with equity shock
    let scenario = ScenarioSpec {
        id: "equity_shock".into(),
        name: Some("Equity Shock".into()),
        description: None,
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["SPY".into()],
            pct: -10.0, // -10%
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    // Apply scenario
    let engine = ScenarioEngine::default();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify shocked price
    let shocked = market.get_price("SPY").unwrap();
    let money = shocked.get_price().expect("Expected Price scalar");
    let expected = 405.0; // -10%
    assert!((money.amount() - expected).abs() < 1e-6);
}

#[test]
fn test_scenario_composition() {
    // Create two scenarios
    let s1 = ScenarioSpec {
        id: "base".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 25.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let s2 = ScenarioSpec {
        id: "overlay".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "EUR-OIS".into(),
            discount_curve_id: None,
            bp: 30.0,
        }],
        priority: 1,
        resolution_mode: Default::default(),
    };

    // Compose scenarios

    let composed = compose_scenarios(vec![s1, s2]).expect("compose should succeed");

    assert_eq!(composed.operations.len(), 2);
    assert_eq!(composed.id, "base+overlay");
}

#[test]
fn test_vol_surface_parallel_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Create volatility surface
    let surface = VolSurface::builder("SPX")
        .expiries(&[0.25, 0.5, 1.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.18, 0.22])
        .row(&[0.21, 0.19, 0.23])
        .row(&[0.22, 0.20, 0.24])
        .build()
        .unwrap();

    let mut market = MarketContext::new().insert_surface(surface);
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let scenario = ScenarioSpec {
        id: "vol_parallel".into(),
        name: Some("Vol Parallel Shock".into()),
        description: None,
        operations: vec![OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "SPX".into(),
            pct: 15.0, // +15% vol increase
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify shocked surface
    let shocked_surface = market.get_surface("SPX").unwrap();
    let val = finstack_quant_models::volatility::get_surface_vol(&shocked_surface, 1.0, 100.0)
        .expect("grid point lookup should succeed");
    let expected = 0.23;
    assert!((val - expected).abs() < 1e-6, "Vol should be shocked");
}

#[test]
fn test_base_correlation_parallel_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Create base correlation curve
    let basecorr = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![(3.0, 0.25), (7.0, 0.45), (10.0, 0.60)])
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(basecorr)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let scenario = ScenarioSpec {
        id: "basecorr_parallel".into(),
        name: Some("Base Corr Parallel Shock".into()),
        description: None,
        operations: vec![OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX_IG".into(),
            points: 0.10, // +10 correlation points
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // All three detachment knots receive the same additive shift.
    let shocked_curve = market.get_base_correlation("CDX_IG").unwrap();
    assert_eq!(shocked_curve.id().as_str(), "CDX_IG");
    assert_eq!(shocked_curve.detachment_points(), &[3.0, 7.0, 10.0]);
    for (seen, expected) in shocked_curve.correlations().iter().zip([0.35, 0.55, 0.70]) {
        assert!((seen - expected).abs() < 1e-14);
    }
}
