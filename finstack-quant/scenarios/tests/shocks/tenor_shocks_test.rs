//! Tests for tenor-based curve node shocks.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TenorMatchMode,
};
use finstack_quant_statements::types::FinancialModelSpec;
use time::Month;

#[test]
fn test_tenor_exact_match() {
    // Setup market with discount curve
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.98),  // 1Y pillar
            (5.0, 0.90),  // 5Y pillar
            (10.0, 0.80), // 10Y pillar
        ])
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

    // Create scenario with exact tenor matching at 5Y
    let scenario = ScenarioSpec {
        id: "tenor_exact".into(),
        name: Some("Tenor Exact Match".into()),
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            nodes: vec![("5Y".into(), 25.0)], // +25bp at 5Y
            match_mode: TenorMatchMode::Exact,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    // Apply scenario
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

    let bumped_curve = market.get_discount("USD-OIS").unwrap();
    let df_5y = bumped_curve.df(5.0).unwrap();
    // An exact-match tenor shock shifts the continuously-compounded zero at the
    // matched node by exactly the requested size:
    //   DF_bumped(5) = DF(5) · exp(-25/10_000 · 5)
    assert!(df_5y < 0.90, "DF(5Y) should decrease after +25bp shock");
    let expected_df_5y = 0.8888200204444933;
    assert!(
        (df_5y - expected_df_5y).abs() < 1e-12,
        "Expected DF(5Y) ≈ {:.6}, got {:.6}",
        expected_df_5y,
        df_5y
    );
}

#[test]
fn test_tenor_exact_not_found() {
    // Setup market with discount curve
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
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

    // Try to shock at 3Y which doesn't exist
    let scenario = ScenarioSpec {
        id: "tenor_not_found".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            nodes: vec![("3Y".into(), 25.0)], // 3Y doesn't exist
            match_mode: TenorMatchMode::Exact,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    // Apply scenario - should fail
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let result = engine.apply(&scenario, &mut ctx);
    assert!(result.is_err(), "Expected error for non-existent tenor");
}

#[test]
fn test_tenor_interpolate_mode() {
    // Setup market with discount curve
    // Include knots at 2Y and 4Y so the triangular bump centered at 3Y (region 1.5Y-4.5Y) affects them
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96), // 2Y pillar - inside triangular region
            (4.0, 0.92), // 4Y pillar - inside triangular region
            (5.0, 0.90),
            (10.0, 0.80),
        ])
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

    // Store original DF at 3Y for comparison
    let original_df_3y = market.get_discount("USD-OIS").unwrap().df(3.0).unwrap();

    // Shock at 3Y using interpolation: a single node moves every pillar.
    let scenario = ScenarioSpec {
        id: "tenor_interpolate".into(),
        name: Some("Tenor Interpolate".into()),
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            nodes: vec![("3Y".into(), 50.0)], // +50bp at 3Y (interpolated)
            match_mode: TenorMatchMode::Interpolate,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    // Apply scenario
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.user_operations, 1);
    // A single node is a flat shock curve: one key-rate bump per knot
    // (0, 1, 2, 4, 5 and 10Y).
    assert_eq!(report.operations_applied, 6);

    // Verify shock was applied (interpolated at 3Y)
    // The curve ID remains "USD-OIS".
    let bumped_curve = market.get_discount("USD-OIS").unwrap();
    let df_3y = bumped_curve.df(3.0).unwrap();
    // Independent Hagan-West integrated forward at the 3Y midpoint
    // between 2Y and 4Y, then a continuous 50 bp shift:
    // 0.9400001929266609 · exp(-0.005 · 3).
    assert!((original_df_3y - 0.9400001929266609).abs() < 1e-12);
    assert!((df_3y - 0.9260054132812361).abs() < 1e-10, "{df_3y}");
}

/// A single off-pillar interpolated node is a flat shock curve, so every
/// pillar's continuously compounded projection zero rate moves by it and so
/// does every point between pillars, including the requested 30M tenor.
#[test]
fn single_interpolated_forward_node_is_a_parallel_shift() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = ForwardCurve::from_zero_rates(
        "USD-FWD-3M",
        base_date,
        &[(1.0, 0.040), (2.0, 0.042), (3.0, 0.045)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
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

    // ACT/365F to 2027-07-01 is 911 days. The 30M log-linear
    // projection interpolates the 2Y and 3Y log discounts.
    let base_curve = market.get_forward("USD-FWD-3M").unwrap();
    for (t, target) in [
        (2.495890410958904, 0.8964700349686113),
        (2.5, 0.896282164362109),
        (1.0, 0.9607894391523232),
        (1.25, 0.950278670532427),
    ] {
        assert!((base_curve.df(t).unwrap() - target).abs() < 1e-12);
    }

    let scenario = ScenarioSpec {
        id: "full_delivery".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Forward,
            curve_id: "USD-FWD-3M".into(),
            discount_curve_id: None,
            nodes: vec![("30M".into(), 50.0)], // +50bp at 2.5Y (segment midpoint)
            match_mode: TenorMatchMode::Interpolate,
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
    engine.apply(&scenario, &mut ctx).unwrap();

    let bumped = market.get_forward("USD-FWD-3M").unwrap();
    // Every zero rate rises 50bp: df(t) · exp(-0.005 t) on the base factors
    // checked above.
    for (t, target, tol) in [
        (2.495890410958904, 0.885352097322453, 1e-12),
        (2.5, 0.8851483685026271, 1e-12),
        (1., 0.9559974818330998, 1e-12),
        (1.25, 0.9443579503652867, 1e-12),
    ] {
        let seen = bumped.df(t).unwrap();
        assert!((seen - target).abs() < tol, "{t}: {seen} vs {target}");
    }
}

/// W1/W2 regression: `TenorNotFound` in `Exact` mode must identify the
/// curve, not "unknown".
#[test]
fn tenor_not_found_error_names_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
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
        id: "bad_tenor".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            nodes: vec![("7Y".into(), 10.0)],
            match_mode: TenorMatchMode::Exact,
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

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("7Y is absent from the curve");
    let msg = err.to_string();
    assert!(
        msg.contains("USD-OIS"),
        "error should name the curve: {msg}"
    );
    assert!(
        !msg.contains("unknown"),
        "error should not say 'unknown': {msg}"
    );
}

/// W1 regression: the warning for a node tenor outside the pillar range must
/// name the tenor and the curve and include both range bounds.
#[test]
fn extrapolation_warning_includes_both_bounds_and_curve_id() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90), (10.0, 0.80)])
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
        id: "above_range".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            // 15Y is beyond the 10Y max knot; the shock is flat beyond it.
            nodes: vec![("15Y".into(), 10.0)],
            match_mode: TenorMatchMode::Interpolate,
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
    let warning = report
        .warnings
        .iter()
        .map(ToString::to_string)
        .find(|w| w.contains("outside the pillar range"))
        .expect("above-range tenor must produce a warning");
    assert!(warning.contains("'15Y'"), "tenor missing: {warning}");
    assert!(warning.contains("0.00Y"), "min bound missing: {warning}");
    assert!(warning.contains("10.00Y"), "max bound missing: {warning}");
    assert!(warning.contains("USD-OIS"), "curve id missing: {warning}");
}

/// Forward pillars (flat 4% continuous zeros at 0, 1, 3, 5Y) move by the
/// shock curve through the requested nodes. ACT/365F from 2025-01-01: 2Y is
/// 730 days (2.0), 3Y is 1095 days (3.0, on the pillar), 4Y is 1461 days
/// (the 2028 leap day). Without a 3Y node the 3Y pillar lies between 2Y
/// (100) and 4Y (200): 100 + 100·365/731 = 149.93160054719562 bp; with it,
/// it takes the node's 150. 1Y is before the first node (flat 100) and 5Y
/// after the last (flat 200). Between pillars the zero shift is the chord
/// of the pillar shifts: at 2Y (100 + 149.9316…)/2 or (100 + 150)/2 bp.
#[test]
fn forward_pillars_follow_the_shock_curve() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    for (nodes, controls) in [
        (
            vec![("2Y", 100.0), ("4Y", 200.0)],
            [
                // exp(-(0.04 + 0.01) · 1)
                (1., 0.951229424500714),
                // exp(-(0.04 + 0.0149931600547) · 3)
                (3., 0.8479111029060444),
                // exp(-(0.04 + 0.02) · 5)
                (5., 0.7408182206817179),
                // exp(-(0.04 + 0.0124965800274) · 2)
                (2., 0.9003306807777955),
            ],
        ),
        (
            vec![("2Y", 100.0), ("3Y", 150.0), ("4Y", 200.0)],
            [
                (1., 0.951229424500714),
                // exp(-(0.04 + 0.015) · 3)
                (3., 0.8478937040879159),
                (5., 0.7408182206817179),
                // exp(-(0.04 + 0.0125) · 2)
                (2., 0.9003245225862656),
            ],
        ),
    ] {
        let curve = ForwardCurve::from_zero_rates(
            "FWD",
            base,
            &[(1.0, 0.04), (3.0, 0.04), (5.0, 0.04)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::LogLinear,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .unwrap();
        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let spec = regression_scenario(
            "shock_curve",
            vec![OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Forward,
                curve_id: "FWD".into(),
                discount_curve_id: None,
                nodes: nodes
                    .iter()
                    .map(|(tenor, bp)| (tenor.to_string(), *bp))
                    .collect(),
                match_mode: TenorMatchMode::Interpolate,
            }],
        );
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base,
        };
        ScenarioEngine::default().apply(&spec, &mut ctx).unwrap();
        let shocked = market.get_forward("FWD").unwrap();
        for (t, target) in controls {
            let actual = shocked.df(t).unwrap();
            assert!(
                (actual - target).abs() < 1e-12,
                "{nodes:?} {t}: {actual} vs {target}"
            );
        }
    }
}

fn regression_scenario(id: &str, operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: id.into(),
        operations,
        ..Default::default()
    }
}
