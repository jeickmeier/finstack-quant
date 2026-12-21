//! Tests for all curve type variants (Forecast, Hazard, Inflation).

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, HazardCurve, InflationCurve, Seniority,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TenorMatchMode,
};
use finstack_quant_statements::types::FinancialModelSpec;
use time::Month;

fn calibrate_test_hazard(
    base_date: Date,
    discount: &DiscountCurve,
    curve_id: &str,
    recovery_rate: f64,
    spreads: &[(&str, f64)],
) -> HazardCurve {
    use finstack_quant_calibration::api::{
        engine,
        market_datum::MarketDatum,
        prior_market::PriorMarketObject,
        schema::{
            CalibrationEnvelope, CalibrationPlan, CalibrationSchema, CalibrationStep,
            HazardCurveParams, StepParams,
        },
    };
    use finstack_quant_calibration::quotes::{CdsQuote, MarketQuote, Pillar, QuoteId};
    use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};

    let mut quotes = Vec::with_capacity(spreads.len());
    let mut quote_ids = Vec::with_capacity(spreads.len());
    for (tenor_str, spread_bp) in spreads {
        let id = QuoteId::new(format!("{curve_id}-{tenor_str}"));
        quote_ids.push(id.clone());
        let pillar_date = Tenor::parse(tenor_str)
            .expect("valid tenor")
            .add_to_date(
                base_date,
                None,
                finstack_quant_core::dates::BusinessDayConvention::Unadjusted,
            )
            .expect("valid pillar date");
        quotes.push(MarketDatum::from(MarketQuote::Cds(
            CdsQuote::CdsParSpread {
                id,
                entity: curve_id.to_string(),
                pillar: Pillar::Date(pillar_date),
                spread_bp: *spread_bp,
                recovery_rate,
                convention: CdsConventionKey {
                    currency: Currency::USD,
                    doc_clause: CdsDocClause::IsdaNa,
                },
            },
        )));
    }
    let mut quote_sets = finstack_quant_core::FxHashMap::default();
    quote_sets.insert("credit".to_string(), quote_ids);
    let envelope = CalibrationEnvelope {
        schema_url: None,
        schema: CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: format!("{curve_id}-cal"),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            steps: vec![CalibrationStep {
                id: curve_id.to_string(),
                quote_set: "credit".to_string(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: CurveId::new(curve_id),
                    entity: curve_id.to_string(),
                    seniority: Seniority::Senior,
                    currency: Currency::USD,
                    base_date,
                    discount_curve_id: discount.id().clone(),
                    recovery_rate,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,
                    doc_clause: None,
                    cds_valuation_convention: None,
                }),
            }],
            settings: CalibrationConfig::default(),
        },
        market_data: quotes,
        prior_market: vec![PriorMarketObject::DiscountCurve(discount.clone())],
    };
    let calibrated = engine::calibrate(&envelope).expect("hazard calibration");
    MarketContext::try_from(calibrated.result.final_market)
        .expect("calibrated market")
        .get_hazard(curve_id)
        .expect("calibrated hazard")
        .as_ref()
        .clone()
}

/// 3M projection curve with 5.5% and 6.0% continuously compounded zero rates
/// at 1Y and 5Y.
// For the 2026 and 2030 anniversary pillars, the independent controls
// use piecewise-constant intensity with 60% LGD and midpoint protection
// on an ACT/360 grid. Allow 3 intensity bp for quarterly CDS accrual,
// holiday adjustments and settlement. Quote controls are exact in bp.
fn check_credit(curve: &HazardCurve, quotes: [f64; 2], intensity: [f64; 2]) {
    let recipe = curve.hazard_calibration().expect("hazard recipe");
    let inputs = recipe.spread_risk_inputs();
    assert_eq!(inputs.len(), 2);
    assert_eq!(curve.knots().len(), 2);
    for ((input, target), lambda) in inputs.iter().zip(quotes).zip(intensity) {
        assert_eq!(input.quote["spread_bp"].as_f64(), Some(target));
        let actual = curve.hazard_rate(input.pillar_time).unwrap();
        assert!((actual - lambda).abs() < 0.0003, "{actual} vs {lambda}");
    }
}

fn sample_forward_curve(base_date: Date) -> ForwardCurve {
    ForwardCurve::from_zero_rates(
        "USD_LIBOR_3M",
        base_date,
        &[(1.0, 0.055), (5.0, 0.06)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

#[test]
fn test_forecast_curve_parallel_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let curve = sample_forward_curve(base_date);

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
        id: "forward_shock".into(),
        name: Some("Forward Curve Shock".into()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Forward,
            curve_id: "USD_LIBOR_3M".into(),
            discount_curve_id: None,
            bp: 25.0, // +25bp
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

    // A parallel forward shock moves the continuously compounded projection
    // zero rate by the requested amount.
    let bumped_curve = market.get_forward("USD_LIBOR_3M").unwrap();
    assert!((bumped_curve.df(1.).unwrap() - 0.9441218903864221).abs() < 1e-12);
    assert!((bumped_curve.df(5.).unwrap() - 0.7316156289466418).abs() < 1e-12);
}

#[test]
fn test_par_cds_parallel_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
        .build()
        .unwrap();

    // Create calibrated hazard curve
    let curve = calibrate_test_hazard(
        base_date,
        &discount,
        "CORP_BBB",
        0.4,
        &[("1Y", 120.0), ("5Y", 150.0)],
    );

    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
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
        id: "hazard_shock".into(),
        name: Some("Hazard Curve Shock".into()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "CORP_BBB".into(),
            discount_curve_id: Some("USD-OIS".into()),
            bp: 50.0, // +50bp credit spread widening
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

    // Verify curve exists with original ID
    let bumped_curve = market.get_hazard("CORP_BBB").unwrap();
    assert_eq!(bumped_curve.id().as_str(), "CORP_BBB");
    check_credit(&bumped_curve, [170., 200.], [0.02826285, 0.03467447]);
}

#[test]
fn test_inflation_curve_parallel_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Create inflation curve
    let curve = InflationCurve::builder("US_CPI")
        .base_date(base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots(vec![
            (0.0, 300.0),
            (1.0, 306.0), // ~2% inflation
            (5.0, 330.0),
        ])
        .build()
        .unwrap();

    // Add dependency
    let ois = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(ois)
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
        id: "inflation_shock".into(),
        name: Some("Inflation Curve Shock".into()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Inflation,
            curve_id: "US_CPI".into(),
            discount_curve_id: None,
            bp: 100.0, // +100bp = +1% inflation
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

    // Verify curve was bumped
    let bumped_curve = market.get_inflation_curve("US_CPI").unwrap();
    let cpi_levels = bumped_curve.cpi_levels();
    assert_eq!(cpi_levels.len(), 3);
    for (seen, expected) in cpi_levels.iter().zip([300., 309., 346.5092429343877]) {
        assert!((seen - expected).abs() < 1e-10);
    }
}

#[test]
fn test_forecast_curve_node_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let curve = sample_forward_curve(base_date);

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
        id: "forward_node".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Forward,
            curve_id: "USD_LIBOR_3M".into(),
            discount_curve_id: None,
            nodes: vec![("1Y".into(), 50.0)],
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

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);
    let forward = market.get_forward("USD_LIBOR_3M").unwrap();
    assert!((forward.df(1.).unwrap() - 0.9417645335842487).abs() < 1e-12);
    assert!((forward.df(5.).unwrap() - 0.7408182206817179).abs() < 1e-12);
}

#[test]
fn test_par_cds_node_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Keep the discount curve present so the market matches a normal credit setup.
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();

    let curve = calibrate_test_hazard(
        base_date,
        &discount,
        "CORP_BBB",
        0.4,
        &[("1Y", 120.0), ("5Y", 150.0)],
    );
    let orig_5y = curve.hazard_rate(5.0).unwrap();

    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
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
        id: "par_cds_node".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "CORP_BBB".into(),
            discount_curve_id: Some("USD-OIS".into()),
            nodes: vec![("5Y".into(), 25.0)],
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

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Check bumped value
    let bumped = market.get_hazard("CORP_BBB").unwrap();
    check_credit(&bumped, [120., 175.], [0.01987392, 0.03173150]);
    let val_5y = bumped.hazard_rate(5.0).unwrap();
    assert!(
        val_5y > orig_5y,
        "Hazard rate should increase from Par CDS spread bump: {val_5y} vs {orig_5y}"
    );
}

#[test]
fn test_inflation_curve_node_shock() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let curve = InflationCurve::builder("US_CPI")
        .base_date(base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 300.0), (1.0, 306.0), (5.0, 330.0)])
        .build()
        .unwrap();

    // Add dependency
    let ois = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(ois)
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
        id: "inflation_node".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Inflation,
            curve_id: "US_CPI".into(),
            discount_curve_id: None,
            nodes: vec![("1Y".into(), 50.0)],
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

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);
    let cpi = market.get_inflation_curve("US_CPI").unwrap();
    assert_eq!(cpi.cpi_levels().len(), 3);
    for (seen, expected) in cpi.cpi_levels().iter().zip([300., 307.5, 330.]) {
        assert!((seen - expected).abs() < 1e-10);
    }
}

#[test]
fn test_discount_curve_id_preservation() {
    // Regression test: ensure curve ID is preserved after shock
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD_SOFR")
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
        id: "test".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            bp: 50.0,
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

    // Verify original ID is preserved
    let bumped = market.get_discount("USD_SOFR").unwrap();
    assert_eq!(bumped.id().as_str(), "USD_SOFR");
}

#[test]
fn test_all_curve_types_in_one_scenario() {
    // Test applying shocks to multiple curve types simultaneously
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let disc = DiscountCurve::builder("USD_SOFR")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = sample_forward_curve(base_date);

    let ois = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
        .build()
        .unwrap();

    let hazard = calibrate_test_hazard(
        base_date,
        &ois,
        "CORP_BBB",
        0.4,
        &[("1Y", 120.0), ("5Y", 150.0)],
    );

    let inflation = InflationCurve::builder("US_CPI")
        .base_date(base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 300.0), (1.0, 306.0)])
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(ois)
        .expect("insert market curve") // Added for inflation bump dependency
        .insert(fwd)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
        .insert(inflation)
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
        id: "all_curves".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                bp: 25.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Forward,
                curve_id: "USD_LIBOR_3M".into(),
                discount_curve_id: None,
                bp: 30.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "CORP_BBB".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 50.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Inflation,
                curve_id: "US_CPI".into(),
                discount_curve_id: None,
                bp: 100.0,
            },
        ],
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
    assert_eq!(report.operations_applied, 4);

    // Verify all curves still accessible with original IDs
    let forward = market.get_forward("USD_LIBOR_3M").unwrap();
    assert!((forward.df(1.).unwrap() - 0.9436499474367985).abs() < 1e-12);
    assert!((forward.df(5.).unwrap() - 0.7297888742690568).abs() < 1e-12);
    assert!(
        (market.get_discount("USD_SOFR").unwrap().df(1.).unwrap() - 0.9775530599495109).abs()
            < 1e-12
    );
    assert_eq!(
        market.get_discount("USD-OIS").unwrap().df(1.).unwrap(),
        0.98
    );
    check_credit(
        &market.get_hazard("CORP_BBB").unwrap(),
        [170., 200.],
        [0.02826285, 0.03467409],
    );
    assert!((market.get_inflation_curve("US_CPI").unwrap().cpi_levels()[1] - 309.).abs() < 1e-10);
}

/// m2: an interpolated inflation node below the first positive pillar is a
/// flat shock curve point: every positive pillar's annual CPI growth moves
/// +10bp, the base CPI at t = 0 stays fixed, and the 6M tenor warns because
/// it lies outside the movable pillar range [1Y, 5Y]. 1Y growth 306/300 − 1
/// = 2% becomes 2.1%: CPI 300·1.021 = 306.3. 5Y growth (330/300)^(1/5) − 1
/// becomes 0.1% higher: CPI 300·((1.1)^(1/5) + 0.001)^5 =
/// 331.6220251946163.
#[test]
fn inflation_node_below_first_pillar_moves_every_positive_pillar() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = InflationCurve::builder("US_CPI")
        .base_date(base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 300.0), (1.0, 306.0), (5.0, 330.0)])
        .build()
        .unwrap();
    let mut market = MarketContext::new().insert(curve).expect("market");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    let report = ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "cpi_6m".into(),
                operations: vec![OperationSpec::CurveNodeBp {
                    curve_kind: CurveKind::Inflation,
                    curve_id: "US_CPI".into(),
                    discount_curve_id: None,
                    nodes: vec![("6M".into(), 10.0)],
                    match_mode: TenorMatchMode::Interpolate,
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("a node below the first pillar applies");
    let warnings: Vec<String> = report.warnings.iter().map(ToString::to_string).collect();
    assert!(
        warnings.len() == 1 && warnings[0].contains("'6M'"),
        "{warnings:?}"
    );
    let levels = market
        .get_inflation_curve("US_CPI")
        .unwrap()
        .cpi_levels()
        .to_vec();
    assert_eq!(levels[0], 300.0);
    assert!((levels[1] - 306.3).abs() < 1e-10, "{levels:?}");
    assert!((levels[2] - 331.6220251946163).abs() < 1e-10, "{levels:?}");
}

/// m3: node tenors are measured from the curve's own base date. The curve is
/// based 2025-01-01 with its 6M knot at 181/365; the scenario runs on
/// 2025-03-01, where as_of + 6M would be 184/365. The shock curve 3M 0 /
/// 6M +10 / 1Y 0 peaks at the curve's 6M knot only when 6M is measured from
/// the curve base: that knot's continuous zero moves by exactly 10bp,
/// df = 0.98·exp(−0.001·181/365) = 0.9795141478719223, and the 1Y and 2Y
/// pillars (shock 0) do not move.
#[test]
fn node_tenors_are_measured_from_the_curve_base_date() {
    let curve_base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let as_of = Date::from_calendar_date(2025, Month::March, 1).unwrap();
    let t6m = 0.4958904109589041;
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(curve_base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (t6m, 0.98), (1.0, 0.96), (2.0, 0.92)])
        .build()
        .unwrap();
    let mut market = MarketContext::new().insert(curve).expect("market");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "node_6m".into(),
                operations: vec![OperationSpec::CurveNodeBp {
                    curve_kind: CurveKind::Discount,
                    curve_id: "USD-OIS".into(),
                    discount_curve_id: None,
                    nodes: vec![("3M".into(), 0.0), ("6M".into(), 10.0), ("1Y".into(), 0.0)],
                    match_mode: TenorMatchMode::Interpolate,
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("apply");
    let shocked = market.get_discount("USD-OIS").unwrap();
    assert!((shocked.df(t6m).unwrap() - 0.9795141478719223).abs() < 1e-12);
    assert_eq!(shocked.df(1.0).unwrap(), 0.96);
    assert_eq!(shocked.df(2.0).unwrap(), 0.92);
}

/// m3: roll-plus-shock horizon specs keep working, on the curve's own axis.
/// The inflation curve (base 2025-01-01) has its first pillar at 3M = 90/365
/// with CPI 300·1.02^(90/365). After a 1M roll to 2025-02-01 the curve keeps
/// its base date; "3M" from the rolled date would be 89/365 and match no
/// pillar, but measured from the curve base it is the 90/365 pillar. +10bp
/// moves annual CPI growth there from 2% to 2.1%: CPI 300·1.021^(90/365).
#[test]
fn roll_then_inflation_node_shock_resolves_on_the_curve_axis() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let t3m = 0.2465753424657534;
    let curve = InflationCurve::builder("US_CPI")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 300.0), (t3m, 301.46843402855325), (5.0, 330.0)])
        .build()
        .unwrap();
    let mut market = MarketContext::new().insert(curve).expect("market");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "roll_then_cpi".into(),
                operations: vec![
                    OperationSpec::TimeRollForward {
                        period: "1M".into(),
                        apply_shocks: true,
                        roll_mode: Default::default(),
                    },
                    OperationSpec::CurveNodeBp {
                        curve_kind: CurveKind::Inflation,
                        curve_id: "US_CPI".into(),
                        discount_curve_id: None,
                        nodes: vec![("3M".into(), 10.0)],
                        match_mode: TenorMatchMode::Exact,
                    },
                ],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("roll then node shock applies");
    let shocked = market.get_inflation_curve("US_CPI").unwrap();
    assert_eq!(
        shocked.base_date(),
        base_date,
        "the roll keeps the base date"
    );
    let cpi = shocked.cpi_levels()[1];
    let want = 301.54128426812883;
    assert!((cpi - want).abs() < 1e-9, "seen {cpi}, expected {want}");
}
