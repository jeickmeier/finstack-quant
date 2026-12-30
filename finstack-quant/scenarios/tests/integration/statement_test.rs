//! Integration tests for statement shock functionality.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, RateBindingSpec, ScenarioEngine, ScenarioSpec, Warning,
};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::types::{AmountOrScalar, NodeSpec, NodeType};
use indexmap::IndexMap;
use time::Month;

#[test]
fn test_statement_forecast_percent() {
    // Setup market
    let mut market = MarketContext::new();

    // Setup model with explicit values
    let period_plan = build_periods("2025Q1..Q4", None).unwrap();
    let periods = period_plan.into_periods();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );

    // Add a revenue node with explicit values
    let mut revenue_values = IndexMap::new();
    assert_eq!(
        periods
            .iter()
            .map(|p| p.get_id().to_string())
            .collect::<Vec<_>>(),
        ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    );
    for (period, value) in periods.iter().zip([100., 200., 300., 400.]) {
        revenue_values.insert(period.get_id(), AmountOrScalar::Scalar(value));
    }

    let revenue_node = NodeSpec::new("Revenue", NodeType::Value).with_values(revenue_values);

    model
        .nodes
        .insert(revenue_node.node_id.clone(), revenue_node);

    // Verify initial values
    let initial_values: Vec<f64> = model
        .get_node("Revenue")
        .unwrap()
        .values
        .as_ref()
        .unwrap()
        .values()
        .map(|v| match v {
            AmountOrScalar::Scalar(s) => *s,
            AmountOrScalar::Amount(v) => panic!("expected scalar, got {v:?}"),
        })
        .collect();
    assert_eq!(initial_values, vec![100.0, 200.0, 300.0, 400.0]);

    // Create scenario with -10% revenue shock
    let scenario = ScenarioSpec {
        id: "revenue_shock".into(),
        name: Some("Revenue Shock".into()),
        description: None,
        operations: vec![OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: -10.0,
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

    // Verify shocked values (-10%)
    let shocked_values: Vec<f64> = model
        .get_node("Revenue")
        .unwrap()
        .values
        .as_ref()
        .unwrap()
        .values()
        .map(|v| match v {
            AmountOrScalar::Scalar(s) => *s,
            AmountOrScalar::Amount(v) => panic!("expected scalar, got {v:?}"),
        })
        .collect();

    assert_eq!(shocked_values, vec![90.0, 180.0, 270.0, 360.0]);
}

#[test]
fn test_statement_forecast_assign() {
    // Setup market
    let mut market = MarketContext::new();

    // Setup model with explicit values
    let period_plan = build_periods("2025Q1..Q4", None).unwrap();
    let periods = period_plan.into_periods();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );

    // Add a node with explicit values
    let mut values = IndexMap::new();
    assert_eq!(
        periods
            .iter()
            .map(|p| p.get_id().to_string())
            .collect::<Vec<_>>(),
        ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    );
    for (period, value) in periods.iter().zip([100., 200., 300., 400.]) {
        values.insert(period.get_id(), AmountOrScalar::Scalar(value));
    }

    let node = NodeSpec::new("TestNode", NodeType::Value).with_values(values);
    model.nodes.insert(node.node_id.clone(), node);

    // Create scenario to assign fixed value
    let scenario = ScenarioSpec {
        id: "assign_shock".into(),
        name: Some("Assign Shock".into()),
        description: None,
        operations: vec![OperationSpec::StmtForecastAssign {
            node_id: "TestNode".into(),
            value: 500.0,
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

    // Verify all values are now 500.0
    let shocked_values: Vec<f64> = model
        .get_node("TestNode")
        .unwrap()
        .values
        .as_ref()
        .unwrap()
        .values()
        .map(|v| match v {
            AmountOrScalar::Scalar(s) => *s,
            AmountOrScalar::Amount(v) => panic!("expected scalar, got {v:?}"),
        })
        .collect();

    assert_eq!(shocked_values, [500.; 4]);
}

#[test]
fn forecast_assignment_preserves_currency_and_actual_values() {
    let periods = build_periods("2025Q1..Q2", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    for currency in [Currency::USD, Currency::EUR] {
        let mut market = MarketContext::new();
        let mut model = FinancialModelSpec::new(
            "revenue",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods.clone(),
            )
            .expect("valid period plan"),
        );
        model.nodes.insert(
            "Revenue".into(),
            NodeSpec::new("Revenue", NodeType::Value).with_values(IndexMap::from([
                (
                    periods[0].get_id(),
                    AmountOrScalar::amount(100.0, currency).expect("actual amount"),
                ),
                (
                    periods[1].get_id(),
                    AmountOrScalar::amount(200.0, currency).expect("forecast amount"),
                ),
            ])),
        );
        model.validate_semantics().expect("valid original model");

        let scenario = ScenarioSpec {
            id: "assign_revenue".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::StmtForecastAssign {
                node_id: "Revenue".into(),
                value: 300.0,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            calendar: None,
            as_of,
        };
        let report = ScenarioEngine::default()
            .apply(&scenario, &mut ctx)
            .expect("apply forecast assignment");
        assert_eq!(report.operations_applied, 1);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);

        let values = model
            .get_node("Revenue")
            .expect("revenue node")
            .values
            .as_ref()
            .expect("explicit values");
        assert_eq!(
            values[&periods[0].get_id()],
            AmountOrScalar::amount(100.0, currency).expect("actual amount")
        );
        assert_eq!(
            values[&periods[1].get_id()],
            AmountOrScalar::amount(300.0, currency).expect("forecast amount")
        );
        model.validate_semantics().expect("valid shocked model");
    }
}

#[test]
fn invalid_rate_conversion_reports_failure_without_mutating_forecasts() {
    let periods = build_periods("2025Q1..Q2", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    // The first curve has a valid quarterly growth factor that overflows the
    // annual output rate. The second lacks the index tenor that defines the
    // projected forward period.
    let overflowing = ForwardCurve::builder("FWD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (1.0, 1.9424263952412558e130),
            (2.0, 7.124576406741286e-218),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("finite forward curve");
    let untenored =
        ForwardCurve::flat("FWD", as_of, 0.04, DayCount::Act365F).expect("flat forward curve");
    for (forward, compounding, reason_fragment) in [
        (
            overflowing,
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            "convert_rate target rate unrepresentable for continuous -> periodic(1)",
        ),
        (untenored, Compounding::Continuous, "index_tenor"),
    ] {
        let mut market = MarketContext::new()
            .insert(forward)
            .expect("insert market curve");
        let initial_values = IndexMap::from([
            (periods[0].get_id(), AmountOrScalar::Scalar(0.02)),
            (periods[1].get_id(), AmountOrScalar::Scalar(0.03)),
        ]);
        let mut model = FinancialModelSpec::new(
            "rates",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods.clone(),
            )
            .expect("valid period plan"),
        );
        model.nodes.insert(
            "Rate".into(),
            NodeSpec::new("Rate", NodeType::Value).with_values(initial_values.clone()),
        );
        model.validate_semantics().expect("valid original model");

        let scenario = ScenarioSpec {
            id: "invalid_rate_binding".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::RateBinding {
                binding: RateBindingSpec {
                    node_id: "Rate".into(),
                    curve_id: "FWD".into(),
                    tenor: "1Y".into(),
                    compounding,
                    day_count: Some(DayCount::Act360),
                },
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            calendar: None,
            as_of,
        };
        let report = ScenarioEngine::default()
            .apply(&scenario, &mut ctx)
            .expect("binding failure is reported as a warning");
        assert_eq!(report.operations_applied, 0);
        assert!(
            matches!(
                report.warnings.as_slice(),
                [Warning::RateBindingFailed { node_id, curve_id, reason }]
                    if node_id == "Rate" && curve_id == "FWD" && reason.contains(reason_fragment)
            ),
            "{:?}",
            report.warnings
        );
        assert_eq!(
            model.get_node("Rate").expect("rate node").values.as_ref(),
            Some(&initial_values)
        );
        model.validate_semantics().expect("unchanged valid model");
    }
}

#[test]
fn rate_binding_rejects_monetary_nodes_without_mutating_values() {
    let periods = build_periods("2025Q1..Q2", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let initial_values = IndexMap::from([
        (
            periods[0].get_id(),
            AmountOrScalar::amount(100.0, Currency::USD).expect("actual amount"),
        ),
        (
            periods[1].get_id(),
            AmountOrScalar::amount(200.0, Currency::USD).expect("forecast amount"),
        ),
    ]);

    for validated in [false, true] {
        let forward =
            ForwardCurve::flat("FWD", as_of, 0.04, DayCount::Act365F).expect("forward curve");
        let mut market = MarketContext::new()
            .insert(forward)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "expenses",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods.clone(),
            )
            .expect("valid period plan"),
        );
        model.nodes.insert(
            "InterestExpense".into(),
            NodeSpec::new("InterestExpense", NodeType::Value).with_values(initial_values.clone()),
        );
        if validated {
            model.validate_semantics().expect("valid original model");
        }
        let scenario = ScenarioSpec {
            id: "monetary_rate_binding".into(),
            operations: vec![OperationSpec::RateBinding {
                binding: RateBindingSpec {
                    node_id: "InterestExpense".into(),
                    curve_id: "FWD".into(),
                    tenor: "1Y".into(),
                    compounding: Compounding::Continuous,
                    day_count: None,
                },
            }],
            ..Default::default()
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            calendar: None,
            as_of,
        };
        let report = ScenarioEngine::default()
            .apply(&scenario, &mut ctx)
            .expect("binding failure is reported as a warning");
        assert_eq!(report.operations_applied, 0);
        assert!(matches!(
            report.warnings.as_slice(),
            [Warning::RateBindingFailed { node_id, curve_id, reason }]
                if node_id == "InterestExpense"
                    && curve_id == "FWD"
                    && reason.contains("dimensionless scalar rates")
        ));
        assert_eq!(
            model
                .get_node("InterestExpense")
                .expect("expense node")
                .values
                .as_ref(),
            Some(&initial_values)
        );
        model.validate_semantics().expect("unchanged valid model");
    }
}

/// M3: a node with an actual in `values` and a growth `ForecastSpec` must take
/// a forecast shock on its evaluated forecast periods. Q1 actual 100, 5%
/// growth per quarter: Q2 105, Q3 110.25, Q4 115.7625. +10% gives 115.5,
/// 121.275 and 127.33875; the Q1 actual stays 100.
#[test]
fn forecast_percent_reaches_spec_driven_forecast_periods() {
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements::types::ForecastSpec;

    let periods = build_periods("2025Q1..Q4", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let mut model = FinancialModelSpec::new(
        "growth",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );
    model.nodes.insert(
        "Revenue".into(),
        NodeSpec::new("Revenue", NodeType::Mixed)
            .with_values(IndexMap::from([(
                periods[0].get_id(),
                AmountOrScalar::Scalar(100.0),
            )]))
            .with_forecast(ForecastSpec::growth(0.05)),
    );
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
    };
    let report = ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "growth_shock".into(),
                operations: vec![OperationSpec::StmtForecastPercent {
                    node_id: "Revenue".into(),
                    pct: 10.0,
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("apply");
    assert_eq!(report.operations_applied, 1);

    let results = Evaluator::new().evaluate(&model).expect("evaluate");
    let expected = [100.0, 115.5, 121.275, 127.33875];
    assert_eq!(
        periods
            .iter()
            .map(|p| p.get_id().to_string())
            .collect::<Vec<_>>(),
        ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    );
    for (period, want) in periods.iter().zip(expected) {
        let seen = results.get("Revenue", &period.get_id()).expect("value");
        assert!(
            (seen - want).abs() < 1e-9,
            "{}: seen {seen}, expected {want}",
            period.get_id()
        );
    }
}

/// A forecast shock on a node with no explicit forecast value and no forecast
/// spec has nothing to change: a validation error before any mutation. A rate
/// binding with no forecast period to assign is reported and not counted.
#[test]
fn forecast_shock_with_nothing_to_change_errors_and_empty_binding_is_not_counted() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let periods = build_periods("2025Q1..Q2", Some("2025Q2"))
        .expect("periods")
        .into_periods();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut model = FinancialModelSpec::new(
        "actuals_only",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );
    let actuals: IndexMap<_, _> = periods
        .iter()
        .map(|p| (p.get_id(), AmountOrScalar::Scalar(0.05)))
        .collect();
    model.nodes.insert(
        "Rate".into(),
        NodeSpec::new("Rate", NodeType::Value).with_values(actuals),
    );
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.96), (5.0, 0.82)])
        .build()
        .expect("curve");
    let mut market = MarketContext::new().insert(curve).expect("market");

    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "nothing_to_shock".into(),
                operations: vec![OperationSpec::StmtForecastPercent {
                    node_id: "Rate".into(),
                    pct: 10.0,
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect_err("all periods are actuals");
    assert!(error.to_string().contains("no forecast period"), "{error}");

    let report = ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "empty_binding".into(),
                operations: vec![OperationSpec::RateBinding {
                    binding: RateBindingSpec {
                        node_id: "Rate".into(),
                        curve_id: "USD-OIS".into(),
                        tenor: "1Y".into(),
                        compounding: Compounding::Continuous,
                        day_count: None,
                    },
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("binding with nothing to assign is reported");
    assert_eq!(report.operations_applied, 0);
    assert!(matches!(
        report.warnings.as_slice(),
        [Warning::RateBindingNoForecastValues { .. }]
    ));
}

/// S7 move: a rate binding now also assigns the spec-driven forecast periods
/// of a node with a forecast spec. DF(1Y) = 0.96 on Act/365F gives a 1Y
/// continuous zero of -ln(0.96) = 0.040821994520255; Q2..Q4 take it, the Q1
/// actual stays 0.05.
#[test]
fn rate_binding_assigns_spec_driven_forecast_periods() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements::types::ForecastSpec;

    let periods = build_periods("2025Q1..Q4", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut model = FinancialModelSpec::new(
        "rates",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );
    model.nodes.insert(
        "Rate".into(),
        NodeSpec::new("Rate", NodeType::Mixed)
            .with_values(IndexMap::from([(
                periods[0].get_id(),
                AmountOrScalar::Scalar(0.05),
            )]))
            .with_forecast(ForecastSpec::forward_fill()),
    );
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.96), (5.0, 0.82)])
        .build()
        .expect("curve");
    let mut market = MarketContext::new().insert(curve).expect("market");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let report = ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "bind".into(),
                operations: vec![OperationSpec::RateBinding {
                    binding: RateBindingSpec {
                        node_id: "Rate".into(),
                        curve_id: "USD-OIS".into(),
                        tenor: "1Y".into(),
                        compounding: Compounding::Continuous,
                        day_count: None,
                    },
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("apply");
    assert_eq!(report.operations_applied, 1);
    let results = Evaluator::new().evaluate(&model).expect("evaluate");
    let zero = 0.04082199452025517;
    assert_eq!(
        periods
            .iter()
            .map(|p| p.get_id().to_string())
            .collect::<Vec<_>>(),
        ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    );
    for (period, want) in periods.iter().zip([0.05, zero, zero, zero]) {
        let seen = results.get("Rate", &period.get_id()).expect("value");
        assert!(
            (seen - want).abs() < 1e-12,
            "{}: seen {seen}, expected {want}",
            period.get_id()
        );
    }
}

/// A forecast shock changes every forecast period or none: 6e28 USD plus 50%
/// is beyond the largest amount `Money` holds, so the 200 USD period before it
/// keeps its value too.
#[test]
fn failed_forecast_shock_leaves_every_period_unchanged() {
    let periods = build_periods("2025Q1..Q3", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let values = IndexMap::from([
        (
            periods[1].get_id(),
            AmountOrScalar::amount(200.0, Currency::USD).expect("amount"),
        ),
        (
            periods[2].get_id(),
            AmountOrScalar::amount(6.0e28, Currency::USD).expect("amount"),
        ),
    ]);
    let mut model = FinancialModelSpec::new(
        "revenue",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods,
        )
        .expect("valid period plan"),
    );
    model.nodes.insert(
        "Revenue".into(),
        NodeSpec::new("Revenue", NodeType::Value).with_values(values.clone()),
    );
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: Date::from_calendar_date(2025, Month::January, 1).expect("date"),
    };
    let report = ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "overflow".into(),
                operations: vec![OperationSpec::StmtForecastPercent {
                    node_id: "Revenue".into(),
                    pct: 50.0,
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("a failed forecast shock is a warning");
    assert_eq!(report.operations_applied, 0);
    assert!(
        matches!(
            report.warnings.as_slice(),
            [Warning::StatementOpFailed { .. }]
        ),
        "{:?}",
        report.warnings
    );
    assert_eq!(
        model.get_node("Revenue").expect("node").values.as_ref(),
        Some(&values)
    );
}
