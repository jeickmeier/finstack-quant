//! Integration tests for statement shock functionality.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_scenarios::{
    Error, ExecutionContext, OperationSpec, RateBindingSpec, ScenarioEngine, ScenarioSpec,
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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    // Apply scenario
    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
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
            value: 500.0.into(),
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    // Apply scenario
    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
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
                value: AmountOrScalar::amount(300.0, currency).expect("assignment"),
            }],
            priority: 0,
            template_lineage: Vec::new(),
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
            .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot())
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
fn dated_rate_binding_accepts_untenored_projection_and_aborts_on_overflow() {
    let periods = build_periods("2025Q1..Q2", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    // The first curve has a valid quarterly growth factor that overflows the
    // annual output rate. The second lacks index tenor metadata, which
    // SCENARIOS-012 §3 no longer requires for an explicit dated interval.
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
            Some("convert_rate target rate unrepresentable for continuous -> periodic(1)"),
        ),
        (untenored, Compounding::Continuous, None),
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
                    source: finstack_quant_scenarios::RateSource::Projection {
                        curve_id: "FWD".into(),
                        index_id: "FWD".into(),
                    },
                    start: time::macros::date!(2026 - 01 - 01),
                    end: time::macros::date!(2026 - 04 - 01),
                    compounding,
                    day_count: DayCount::Act360,
                    context: Default::default(),
                },
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            calendar: None,
            as_of,
        };
        let result = ScenarioEngine::default()
            .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot())
            .apply(&scenario, &mut ctx);
        if let Some(reason) = reason_fragment {
            let error = result.expect_err("SCENARIOS-012 requires overflow to abort publication");
            assert!(
                matches!(&error, Error::RateBinding {node_id, curve_id, source}
                    if node_id == "Rate" && curve_id == "FWD" && source.to_string().contains(reason)),
                "{error:?}"
            );
            assert_eq!(
                model.get_node("Rate").expect("rate node").values.as_ref(),
                Some(&initial_values)
            );
            model.validate_semantics().expect("unchanged valid model");
        } else {
            let report = result.expect("explicit dates");
            assert_eq!(report.operations_applied, 1);
            assert!(report.warnings.is_empty());
            let results = report.statements.expect("evaluated").result;
            // An ACT/365F 4% continuous quote has 90-day log growth
            // 0.04 * 90/365. On ACT/360 this annualizes to 0.04 * 360/365.
            assert_eq!(results.get("Rate", &periods[0].get_id()), Some(0.02));
            let rate = results
                .get("Rate", &periods[1].get_id())
                .expect("dated rate");
            assert!((rate - 0.03945205479452055).abs() < 1e-14);
        }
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
                    source: finstack_quant_scenarios::RateSource::Projection {
                        curve_id: "FWD".into(),
                        index_id: "FWD".into(),
                    },
                    start: time::macros::date!(2026 - 01 - 01),
                    end: time::macros::date!(2026 - 04 - 01),
                    compounding: Compounding::Continuous,
                    day_count: finstack_quant_core::dates::DayCount::Act365F,
                    context: Default::default(),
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
        let error = ScenarioEngine::default()
            .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot())
            .apply(&scenario, &mut ctx)
            .expect_err("SCENARIOS-012 prohibits binding an annual rate into Money");
        assert!(
            matches!(&error, Error::Validation(reason)
                if reason.contains("InterestExpense") && reason.contains("FWD")
                    && reason.contains("dimensionless scalar rates")),
            "{error:?}"
        );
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

/// SCENARIOS-012 §1 excludes generated periods from input edits. With
/// quarterly growth of 5% on Q1 actual 100, the independent unshocked
/// sequence is 105, 110.25 and 115.7625. A separate series with these
/// stored inputs takes +10%, giving 115.5, 121.275 and 127.33875.
#[test]
fn forecast_percent_requires_stored_inputs_and_preserves_growth() {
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
    let spec = ScenarioSpec {
        id: "growth_shock".into(),
        operations: vec![OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: 10.0,
        }],
        ..Default::default()
    };
    let opening = serde_json::to_value(&model).expect("authored model");
    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
    };
    let error = engine
        .apply(&spec, &mut ctx)
        .expect_err("generated-only forecasts have no editable input");
    assert!(
        matches!(&error,Error::Validation(reason) if reason.contains("Revenue") && reason.contains("no forecast period")),
        "{error:?}"
    );
    assert_eq!(
        serde_json::to_value(&model).expect("after rejection"),
        opening
    );
    let unchanged = Evaluator::new()
        .evaluate(&model)
        .expect("original forecast");
    for (period, want) in periods.iter().zip([100.0, 105.0, 110.25, 115.7625]) {
        let seen = unchanged
            .get("Revenue", &period.get_id())
            .expect("generated value");
        assert!(
            (seen - want).abs() < 1e-9,
            "{}: seen {seen}, expected {want}",
            period.get_id()
        );
    }

    // Supply independent fixed inputs, never the values from the evaluator.
    model.nodes.insert(
        "Revenue".into(),
        NodeSpec::new("Revenue", NodeType::Mixed)
            .with_values(IndexMap::from([
                (periods[0].get_id(), AmountOrScalar::Scalar(100.0)),
                (periods[1].get_id(), AmountOrScalar::Scalar(105.0)),
                (periods[2].get_id(), AmountOrScalar::Scalar(110.25)),
                (periods[3].get_id(), AmountOrScalar::Scalar(115.7625)),
            ]))
            .with_forecast(ForecastSpec::growth(0.05)),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
    };
    let report = engine
        .apply(&spec, &mut ctx)
        .expect("apply to stored inputs");
    assert_eq!(report.operations_applied, 1);
    let statement = report.statements.expect("checked statement");
    assert_eq!(statement.actions[0].effects.len(), 3);
    let results = statement.result;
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
/// binding with no forecast period to assign also aborts publication.
#[test]
fn forecast_shock_with_nothing_to_change_and_empty_binding_both_abort() {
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
    for pct in [10.0, 0.0] {
        let error = ScenarioEngine::default()
            .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot())
            .apply(
                &ScenarioSpec {
                    id: "nothing_to_shock".into(),
                    operations: vec![OperationSpec::StmtForecastPercent {
                        node_id: "Rate".into(),
                        pct,
                    }],
                    ..Default::default()
                },
                &mut ctx,
            )
            .expect_err("all periods are actuals");
        assert!(error.to_string().contains("no forecast period"), "{error}");
    }
    let error = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot())
        .apply(
            &ScenarioSpec {
                id: "empty_binding".into(),
                operations: vec![OperationSpec::RateBinding {
                    binding: RateBindingSpec {
                        node_id: "Rate".into(),
                        source: finstack_quant_scenarios::RateSource::Discount {
                            curve_id: "USD-OIS".into(),
                        },
                        start: time::macros::date!(2025 - 01 - 01),
                        end: time::macros::date!(2026 - 01 - 01),
                        compounding: Compounding::Continuous,
                        day_count: finstack_quant_core::dates::DayCount::Act365F,
                        context: Default::default(),
                    },
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect_err("SCENARIOS-012 requires an existing forecast input");
    assert!(
        matches!(error, Error::Validation(ref message) if message.contains("Rate") && message.contains("no forecast period"))
    );
    assert_eq!(
        model.nodes["Rate"]
            .values
            .as_ref()
            .expect("actuals")
            .values()
            .copied()
            .collect::<Vec<_>>(),
        [AmountOrScalar::Scalar(0.05); 2]
    );
}

/// SCENARIOS-012 §1 excludes generated periods. Forward-fill alone
/// leaves the 5% Q1 actual in every period. With explicit forecast inputs,
/// the 1Y ACT/365F factor 0.96 gives the continuous annual decimal
/// -ln(0.96) ≈ 0.04082199452025517 for Q2–Q4 with the binary64 input.
/// Q1 stays at 5%.
#[test]
fn rate_binding_requires_stored_inputs_and_preserves_forward_fill() {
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
    let spec = ScenarioSpec {
        id: "bind".into(),
        operations: vec![OperationSpec::RateBinding {
            binding: RateBindingSpec {
                node_id: "Rate".into(),
                source: finstack_quant_scenarios::RateSource::Discount {
                    curve_id: "USD-OIS".into(),
                },
                start: time::macros::date!(2025 - 01 - 01),
                end: time::macros::date!(2026 - 01 - 01),
                compounding: Compounding::Continuous,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                context: Default::default(),
            },
        }],
        ..Default::default()
    };
    let opening = serde_json::to_value(&model).expect("authored model");
    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = engine
        .apply(&spec, &mut ctx)
        .expect_err("generated-only forecasts have no editable input");
    assert!(
        matches!(&error,Error::Validation(reason) if reason.contains("Rate") && reason.contains("no forecast period")),
        "{error:?}"
    );
    assert_eq!(
        serde_json::to_value(&model).expect("after rejection"),
        opening
    );
    let unchanged = Evaluator::new()
        .evaluate(&model)
        .expect("original forecast");
    for (period, want) in periods.iter().zip([0.05; 4]) {
        let seen = unchanged
            .get("Rate", &period.get_id())
            .expect("generated value");
        assert!(
            (seen - want).abs() < 1e-12,
            "{}: seen {seen}, expected {want}",
            period.get_id()
        );
    }

    // Supply independent fixed inputs, never the values from the evaluator.
    model.nodes.insert(
        "Rate".into(),
        NodeSpec::new("Rate", NodeType::Mixed)
            .with_values(IndexMap::from([
                (periods[0].get_id(), AmountOrScalar::Scalar(0.05)),
                (periods[1].get_id(), AmountOrScalar::Scalar(0.05)),
                (periods[2].get_id(), AmountOrScalar::Scalar(0.05)),
                (periods[3].get_id(), AmountOrScalar::Scalar(0.05)),
            ]))
            .with_forecast(ForecastSpec::forward_fill()),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let report = engine
        .apply(&spec, &mut ctx)
        .expect("apply to stored inputs");
    assert_eq!(report.operations_applied, 1);
    let statement = report.statements.expect("checked statement");
    assert_eq!(statement.actions[0].effects.len(), 3);
    let results = statement.result;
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
    let error = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot())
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
        .expect_err("SCENARIOS-012 requires a failed Money transformation to abort");
    assert!(matches!(error, Error::Core(_)), "{error:?}");
    assert_eq!(
        model.get_node("Revenue").expect("node").values.as_ref(),
        Some(&values)
    );
}

/// SCENARIOS-012. The 181-day native ACT/365F pillar is an input at
/// 0.4958904109589041 years. A 65-digit Decimal worksheet with endpoint
/// ratio 1/.98 and u=181/360 gives the three annual decimal quotes below.
/// 1e-14 absolute allows binary64 endpoint and transcendental rounding.
#[test]
fn statement_dated_quote_binding_and_ordered_actions() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_scenarios::{RateSource, StatementConfig};
    use time::macros::date;

    let base = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (0.4958904109589041, 0.98)])
        .build()
        .expect("dated curve");
    let mut market = MarketContext::new().insert(discount).expect("market");
    for (compounding, expected) in [
        (Compounding::Simple, 0.040_590_821_964_144_78),
        (Compounding::Continuous, 0.04018218030003868),
        (Compounding::SEMI_ANNUAL, 0.04058854910502893),
    ] {
        let mut model = FinancialModelSpec::new(
            "rates",
            build_periods("2025Q1..Q2", Some("2025Q1")).expect("periods"),
        );
        let actual = model.periods[0].get_id();
        let forecast = model.periods[1].get_id();
        model.nodes.insert(
            "Rate".into(),
            NodeSpec::new("Rate", NodeType::Value).with_values(IndexMap::from([
                (actual, AmountOrScalar::Scalar(0.03)),
                (forecast, AmountOrScalar::Scalar(0.02)),
            ])),
        );
        let binding = RateBindingSpec {
            node_id: "Rate".into(),
            source: RateSource::Discount {
                curve_id: "USD-OIS".into(),
            },
            start: base,
            end: date!(2025 - 07 - 01),
            compounding,
            day_count: DayCount::Act360,
            context: Default::default(),
        };
        let engine = ScenarioEngine::default().with_statements(StatementConfig {
            bindings: vec![binding.clone()],
            ..StatementConfig::full_snapshot()
        });
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            calendar: None,
            as_of: base,
        };
        let spec = ScenarioSpec {
            id: "ordered".into(),
            operations: vec![
                OperationSpec::StmtForecastAssign {
                    node_id: "Rate".into(),
                    value: 0.06.into(),
                },
                OperationSpec::StmtForecastPercent {
                    node_id: "Rate".into(),
                    pct: 25.0,
                },
                OperationSpec::RateBinding { binding },
            ],
            ..Default::default()
        };
        let report = engine.apply(&spec, &mut ctx).expect("binding and edits");
        let statement = report.statements.expect("evaluated");
        assert_eq!(statement.actions.len(), 4);
        assert!(statement.actions[0].configured);
        assert!(!statement.actions[3].configured);
        assert_eq!(statement.actions[3].position, 2);
        assert_eq!(
            statement.actions[0].effects[0].before,
            AmountOrScalar::Scalar(0.02)
        );
        assert!((statement.actions[0].effects[0].after.value() - expected).abs() < 1e-14);
        // Assigned 6% scaled by 125% is 7.5% before the final inline binding.
        assert!((statement.actions[3].effects[0].before.value() - 0.075).abs() < 1e-14);
        assert!(
            (statement.result.get("Rate", &forecast).expect("final rate") - expected).abs() < 1e-14
        );
        assert_eq!(statement.result.get("Rate", &actual), Some(0.03));
    }
}

/// The April 25 cutoff includes the first observation and hides the later
/// publication. A missing nonactual input stays absent.
#[test]
fn statement_sparse_signed_edits_preserve_cutoff_and_checked_result() {
    use finstack_quant_scenarios::StatementConfig;
    use finstack_quant_statements::checks::CheckOutcome;
    use finstack_quant_statements::evaluator::{CellSource, CellStatus, ObservationCutoff};
    use time::macros::date;
    let mut model = FinancialModelSpec::new(
        "costs",
        build_periods("2024Q4..2025Q3", Some("2025Q1")).expect("periods"),
    );
    model.source_snapshot = Some("filings".into());
    let actual = model.periods[0].get_id();
    let later = model.periods[1].get_id();
    let selected = model.periods[2].get_id();
    let missing = model.periods[3].get_id();
    model.nodes.insert(
        "Costs".into(),
        NodeSpec::new("Costs", NodeType::Value)
            .with_values(IndexMap::from([
                (actual, 100.0.into()),
                (later, 110.0.into()),
                (selected, (-80.0).into()),
            ]))
            .with_availability_dates(IndexMap::from([
                (actual, date!(2025 - 04 - 25)),
                (later, date!(2025 - 05 - 15)),
            ])),
    );
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 06 - 30),
    };
    let engine = ScenarioEngine::default().with_statements(StatementConfig {
        cutoff: ObservationCutoff::Through(date!(2025 - 04 - 25)),
        bindings: vec![],
        checks: Some(
            serde_json::from_str(
                r#"{"name":"values","builtin_checks":[{"type":"non_finite","nodes":"all"}]}"#,
            )
            .expect("check suite"),
        ),
    });
    let spec = ScenarioSpec {
        id: "signed".into(),
        operations: vec![
            OperationSpec::StmtForecastPercent {
                node_id: "Costs".into(),
                pct: -150.0,
            },
            OperationSpec::StmtForecastPercent {
                node_id: "Costs".into(),
                pct: 0.0,
            },
            OperationSpec::StmtForecastPercent {
                node_id: "Costs".into(),
                pct: -100.0,
            },
        ],
        ..Default::default()
    };
    let report = engine.apply(&spec, &mut ctx).expect("signed edits");
    assert_eq!(report.unchanged_actions, 1);
    let statement = report.statements.expect("retained statement");
    // SCENARIOS-012 worked example. -80 times -0.5 is exactly +40.
    assert_eq!(statement.actions[0].effects.len(), 1);
    assert_eq!(statement.actions[0].effects[0].period, selected);
    assert_eq!(
        statement.actions[0].effects[0].after,
        AmountOrScalar::Scalar(40.0)
    );
    assert_eq!(
        statement.actions[1].effects[0].after,
        AmountOrScalar::Scalar(40.0)
    );
    let cells = &statement.result.cells["Costs"];
    assert_eq!(cells[&actual].value, Some(AmountOrScalar::Scalar(100.0)));
    assert_eq!(cells[&later].status, CellStatus::Unavailable);
    assert_eq!(cells[&selected].source, Some(CellSource::Value));
    assert_eq!(cells[&selected].value, Some(AmountOrScalar::Scalar(0.0)));
    assert_eq!(cells[&missing].status, CellStatus::Missing);
    assert_eq!(
        statement.result.check_report.expect("checks").outcome,
        CheckOutcome::Pass
    );
    let provenance = statement.result.provenance.expect("provenance");
    assert_eq!(provenance.source_snapshot.as_deref(), Some("filings"));
    assert_eq!(
        provenance.observation_cutoff,
        ObservationCutoff::Through(date!(2025 - 04 - 25))
    );
    assert_eq!(provenance.valuation_date, Some(date!(2025 - 06 - 30)));
    let stored = model.nodes["Costs"].values.as_ref().expect("stored");
    assert_eq!(stored[&later], AmountOrScalar::Scalar(110.0));
    assert!(!stored.contains_key(&missing));
}

/// Required check execution failure occurs only after both the market shock
/// and the statement assignment. Neither candidate may be published.
#[test]
fn statement_check_failure_rolls_back_price_and_input() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;
    use finstack_quant_scenarios::StatementConfig;
    use time::macros::date;

    let mut model =
        FinancialModelSpec::new("sales", build_periods("2025Q1..Q1", None).expect("period"));
    let period = model.periods[0].get_id();
    model.nodes.insert(
        "Sales".into(),
        NodeSpec::new("Sales", NodeType::Value)
            .with_values(IndexMap::from([(period, 10.0.into())])),
    );
    let mut market = MarketContext::new().insert_price(
        "SPY",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let engine = ScenarioEngine::default().with_statements(StatementConfig {
        checks: Some(
            serde_json::from_str(
                r#"{"name":"values","builtin_checks":[{"type":"non_finite","nodes":["Absent"]}]}"#,
            )
            .expect("check suite"),
        ),
        ..StatementConfig::full_snapshot()
    });
    let spec = ScenarioSpec {
        id: "rollback".into(),
        operations: vec![
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: 10.0,
            },
            OperationSpec::StmtForecastAssign {
                node_id: "Sales".into(),
                value: 42.0.into(),
            },
        ],
        ..Default::default()
    };
    let error = engine
        .apply(&spec, &mut ctx)
        .expect_err("invalid check selection");
    assert!(
        matches!(&error,Error::Statements(reason) if reason.to_string().contains("Absent")),
        "{error:?}"
    );
    assert_eq!(
        model.nodes["Sales"].values.as_ref().expect("stored")[&period],
        AmountOrScalar::Scalar(10.0)
    );
    assert_eq!(
        market.get_price("SPY").expect("price"),
        &MarketScalar::price(Money::from((100_i64, Currency::USD)))
    );
}

/// SCENARIOS-012 Decimal control. A binary64 intermediate would erase
/// the USD 1,000 increase at this magnitude, even if the endpoints were
/// subsequently converted to Decimal.
#[test]
fn statement_exact_money_and_required_cutoff() {
    use finstack_quant_core::money::Money;
    use finstack_quant_scenarios::StatementConfig;
    use time::macros::date;

    let mut model =
        FinancialModelSpec::new("sales", build_periods("2025Q1..Q1", None).expect("period"));
    let period = model.periods[0].get_id();
    let initial = AmountOrScalar::Amount(Money::from((100_i64, Currency::USD)));
    model.nodes.insert(
        "Sales".into(),
        NodeSpec::new("Sales", NodeType::Value).with_values(IndexMap::from([(period, initial)])),
    );
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let amount = AmountOrScalar::Amount(
        Money::from_decimal_str("100000000000000000000", Currency::USD).expect("USD input"),
    );
    let spec = ScenarioSpec {
        id: "sales".into(),
        operations: vec![
            OperationSpec::StmtForecastAssign {
                node_id: "Sales".into(),
                value: amount,
            },
            OperationSpec::StmtForecastPercent {
                node_id: "Sales".into(),
                pct: 1e-15,
            },
        ],
        ..Default::default()
    };
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect_err("no cutoff");
    assert!(
        matches!(&error, Error::Validation(message) if message.contains("explicit observation cutoff")),
        "{error:?}"
    );
    let engine = ScenarioEngine::default().with_statements(StatementConfig::full_snapshot());
    for value in [
        AmountOrScalar::Scalar(300.0),
        AmountOrScalar::Amount(Money::from((300_i64, Currency::EUR))),
    ] {
        let invalid = ScenarioSpec {
            id: "wrong-units".into(),
            operations: vec![OperationSpec::StmtForecastAssign {
                node_id: "Sales".into(),
                value,
            }],
            ..Default::default()
        };
        let error = engine
            .apply(&invalid, &mut ctx)
            .expect_err("wrong assignment units");
        assert!(
            matches!(&error, Error::Validation(message) if message.contains("type and currency")),
            "{error:?}"
        );
    }
    let report = engine
        .apply(&spec, &mut ctx)
        .expect("Decimal edits")
        .statements
        .expect("checked evaluation");
    let expected = AmountOrScalar::Amount(
        Money::from_decimal_str("100000000000000001000", Currency::USD).expect("USD result"),
    );
    assert_eq!(report.actions[0].effects[0].before, initial);
    assert_eq!(report.actions[0].effects[0].after, amount);
    assert_eq!(report.actions[1].effects[0].after, expected);
    assert_eq!(
        model.nodes["Sales"].values.as_ref().expect("stored")[&period],
        expected
    );
    assert_eq!(report.result.cells["Sales"][&period].value, Some(expected));
}

/// The leap day is invisible on the source clock but counts once in
/// ACT/360. NL/365 as the *output* basis would have zero accrual instead.
#[test]
fn statement_equal_source_coordinates_are_distinct_from_zero_accrual() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_scenarios::{RateSource, StatementConfig};
    use time::macros::date;

    let as_of = date!(2024 - 01 - 01);
    let discount = DiscountCurve::builder("DISC")
        .base_date(as_of)
        .day_count(DayCount::Nl365)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .build()
        .expect("NL/365 curve");
    let mut market = MarketContext::new().insert(discount).expect("market");
    let mut model =
        FinancialModelSpec::new("rate", build_periods("2024Q1..Q1", None).expect("period"));
    let period = model.periods[0].get_id();
    model.nodes.insert(
        "Rate".into(),
        NodeSpec::new("Rate", NodeType::Value).with_values(IndexMap::from([(period, 0.03.into())])),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let binding = RateBindingSpec {
        node_id: "Rate".into(),
        source: RateSource::Discount {
            curve_id: "DISC".into(),
        },
        start: date!(2024 - 02 - 28),
        end: date!(2024 - 02 - 29),
        compounding: Compounding::Simple,
        day_count: DayCount::Act360,
        context: Default::default(),
    };
    let invalid = RateBindingSpec {
        day_count: DayCount::Nl365,
        ..binding.clone()
    };
    let error = invalid.validate().expect_err("no accrual");
    assert!(
        matches!(&error, Error::Validation(message) if message.contains("positive output accrual")),
        "{error:?}"
    );
    let engine = ScenarioEngine::default().with_statements(StatementConfig {
        bindings: vec![binding],
        ..StatementConfig::full_snapshot()
    });
    let spec = ScenarioSpec {
        id: "leap".into(),
        ..Default::default()
    };
    let report = engine
        .apply(&spec, &mut ctx)
        .expect("configured rate")
        .statements
        .expect("checked evaluation");
    assert_eq!(report.result.get("Rate", &period), Some(0.0));
    assert_eq!(
        report.actions[0].effects[0].after,
        AmountOrScalar::Scalar(0.0)
    );
}

/// Equal unit endpoint factors imply exactly zero. Without both resolved
/// dates the retired request must fail before touching the model.
#[test]
fn statement_projection_without_tenor_needs_resolved_dates() {
    use finstack_quant_scenarios::{RateSource, StatementConfig};
    use time::macros::date;
    let as_of = date!(2025 - 01 - 01);
    let forward = ForwardCurve::builder("FWD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("unit factors");
    let mut market = MarketContext::new().insert(forward).expect("market");
    let mut model = FinancialModelSpec::new(
        "projection",
        build_periods("2025Q1..Q2", Some("2025Q1")).expect("periods"),
    );
    let actual = model.periods[0].get_id();
    let forecast = model.periods[1].get_id();
    model.nodes.insert(
        "rate".into(),
        NodeSpec::new("rate", NodeType::Value).with_values(IndexMap::from([
            (actual, 100.0.into()),
            (forecast, 200.0.into()),
        ])),
    );
    let opening_model = model.clone();
    let opening_market = market.clone();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let engine = ScenarioEngine::default().with_statements(StatementConfig::full_snapshot());
    let undated = r#"{"id":"forecast","operations":[{"kind":"rate_binding","binding":{"node_id":"rate","curve_id":"FWD","tenor":"1Y","compounding":"simple"}}]}"#;
    let error = ScenarioSpec::from_json(undated)
        .and_then(|spec| engine.apply(&spec, &mut ctx))
        .expect_err("retired tenor");
    assert!(error.to_string().contains("unknown field"), "{error}");
    let stored = ctx.model.as_deref().expect("model").nodes["rate"]
        .values
        .as_ref()
        .expect("stored");
    assert_eq!(stored[&forecast], AmountOrScalar::Scalar(200.0));
    let spec = ScenarioSpec {
        id: "forecast".into(),
        operations: vec![OperationSpec::RateBinding {
            binding: RateBindingSpec {
                node_id: "rate".into(),
                source: RateSource::Projection {
                    curve_id: "FWD".into(),
                    index_id: "FWD".into(),
                },
                start: date!(2026 - 01 - 01),
                end: date!(2026 - 04 - 01),
                compounding: Compounding::Simple,
                day_count: DayCount::Act365F,
                context: Default::default(),
            },
        }],
        ..Default::default()
    };
    for omitted in ["start", "end"] {
        let mut invalid = serde_json::to_value(&spec).expect("dated request");
        invalid["operations"][0]["binding"]
            .as_object_mut()
            .expect("binding")
            .remove(omitted)
            .expect("required date");
        let error = ScenarioSpec::from_json(&invalid.to_string())
            .and_then(|spec| engine.apply(&spec, &mut ctx))
            .expect_err("no implicit date");
        assert!(
            error
                .to_string()
                .contains(&format!("missing field `{omitted}`")),
            "{error}"
        );
        assert_eq!(
            ctx.model.as_deref().expect("model").nodes["rate"]
                .values
                .as_ref()
                .expect("stored")[&forecast],
            AmountOrScalar::Scalar(200.0)
        );
    }
    let report = engine.apply(&spec, &mut ctx).expect("resolved projection");
    assert!(report.warnings.is_empty());
    let checked = report.statements.expect("checked result");
    assert_eq!(checked.result.get("rate", &actual), Some(100.0));
    assert_eq!(checked.result.get("rate", &forecast), Some(0.0));
    assert_eq!(
        checked.actions[0].effects[0].before,
        AmountOrScalar::Scalar(200.0)
    );
    assert_eq!(
        model.nodes["rate"].values.as_ref().expect("stored")[&forecast],
        AmountOrScalar::Scalar(0.0)
    );
    let applied = finstack_quant_scenarios::apply_scenario(
        &spec,
        opening_market,
        as_of,
        Some(opening_model),
        None,
        None,
        Some(finstack_quant_scenarios::ScenarioOptions {
            statements: Some(StatementConfig::full_snapshot()),
            replay_build_id: Some("projection-fixture-build-1".into()),
            ..Default::default()
        }),
    )
    .expect("capture executable projection");
    let archive = serde_json::to_string(applied.to_envelope()).expect("serialize");
    let restored = finstack_quant_scenarios::ApplicationResult::from_json(&archive)
        .expect("restore projection");
    let replay = restored
        .replay("projection-fixture-build-1")
        .expect("replay projection");
    for observed in [applied, restored, replay] {
        let statement = observed.report.statements.expect("statement evidence");
        assert_eq!(statement.result.get("rate", &actual), Some(100.0));
        assert_eq!(statement.result.get("rate", &forecast), Some(0.0));
        assert_eq!(
            statement.actions[0].effects[0].before,
            AmountOrScalar::Scalar(200.0)
        );
        assert_eq!(
            statement.actions[0].effects[0].after,
            AmountOrScalar::Scalar(0.0)
        );
    }
}

/// An input shock traverses stored forecasts independently of observation
/// availability and masks. The evaluator alone chooses the published source.
#[test]
fn statement_edits_hidden_and_masked_inputs_without_publishing_them() {
    use finstack_quant_scenarios::StatementConfig;
    use finstack_quant_statements::evaluator::{CellSource, CellStatus, ObservationCutoff};
    use finstack_quant_statements::types::ForecastSpec;
    use time::macros::date;
    let mut model = FinancialModelSpec::new(
        "rates",
        build_periods("2025Q1..Q3", Some("2025Q1")).expect("periods"),
    );
    model.source_snapshot = Some("published forecast".into());
    let actual = model.periods[0].get_id();
    let hidden = model.periods[1].get_id();
    let masked = model.periods[2].get_id();
    let mut node = NodeSpec::new("Rate", NodeType::Mixed)
        .with_values(IndexMap::from([
            (actual, 0.05.into()),
            (hidden, 0.1.into()),
            (masked, 0.1.into()),
        ]))
        .with_availability_dates(IndexMap::from([
            (actual, date!(2025 - 04 - 25)),
            (hidden, date!(2025 - 05 - 15)),
        ]))
        .with_forecast(ForecastSpec::forward_fill());
    node.where_text = Some("Active > 0".into());
    model.nodes.insert("Rate".into(), node);
    model.nodes.insert(
        "Active".into(),
        NodeSpec::new("Active", NodeType::Value)
            .with_values(IndexMap::from([
                (actual, 1.0.into()),
                (hidden, 1.0.into()),
                (masked, 0.0.into()),
            ]))
            .with_availability_dates(IndexMap::from([(actual, date!(2025 - 04 - 25))])),
    );
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        as_of: date!(2025 - 04 - 25),
        instruments: None,
        calendar: None,
    };
    let spec = ScenarioSpec {
        id: "revised-rate".into(),
        operations: vec![OperationSpec::StmtForecastAssign {
            node_id: "Rate".into(),
            value: 0.2.into(),
        }],
        ..Default::default()
    };
    let engine = ScenarioEngine::default().with_statements(StatementConfig {
        cutoff: ObservationCutoff::Through(date!(2025 - 04 - 25)),
        bindings: vec![],
        checks:Some(serde_json::from_str(r#"{"name":"availability","builtin_checks":[{"type":"missing_value","required_nodes":["Rate"],"scope":"forecast_only"}]}"#).expect("coverage suite")),
    });
    let report = engine.apply(&spec, &mut ctx).expect("checked statement");
    let stored = model.nodes["Rate"].values.as_ref().expect("inputs");
    assert_eq!(stored[&actual], AmountOrScalar::Scalar(0.05));
    assert_eq!(stored[&hidden], AmountOrScalar::Scalar(0.2));
    assert_eq!(stored[&masked], AmountOrScalar::Scalar(0.2));
    let result = &report.statements.as_ref().expect("evaluation").result;
    let cells = &result.cells["Rate"];
    assert_eq!(cells[&hidden].source, Some(CellSource::Forecast));
    assert_eq!(cells[&hidden].value, Some(AmountOrScalar::Scalar(0.05)));
    assert_eq!(cells[&masked].status, CellStatus::Masked);
    assert_eq!(cells[&masked].value, None);
    // Masked Q3 is a completed, incomplete coverage verdict. The Q2
    // generated result is available and should not be reported missing.
    let checks = result
        .check_report
        .as_ref()
        .expect("completed coverage check");
    assert_eq!(
        checks.outcome,
        finstack_quant_statements::checks::CheckOutcome::Incomplete
    );
    assert_eq!(checks.results[0].evaluated, 2);
    assert_eq!(checks.results[0].findings.len(), 1);
    assert_eq!(checks.results[0].findings[0].period, Some(masked));

    // A changed request, repeated period or a substituted actual period
    // must be rejected even if all the aggregate counts still agree.
    for change in ["request", "actual", "duplicate", "delivery"] {
        let mut invalid = report.clone();
        let action = &mut invalid.statements.as_mut().expect("statement").actions[0];
        match change {
            "request" => {
                action.request =
                    finstack_quant_scenarios::StatementRequest::Assign { value: 0.3.into() }
            }
            "actual" => action.effects[0].period = actual,
            "duplicate" => action.effects[1].period = hidden,
            _ => action.effects[1].after = 0.4.into(),
        }
        let error = invalid
            .validate_evidence()
            .expect_err("inconsistent inputs");
        assert!(
            error.to_string().contains("Statement action evidence"),
            "{error:?}"
        );
        let wire = serde_json::to_string(&invalid).expect("report wire");
        let rejected = serde_json::from_str::<finstack_quant_scenarios::ApplicationReport>(&wire)
            .expect_err("standalone load validates the same evidence");
        assert!(
            rejected.to_string().contains("Statement action evidence"),
            "{rejected:?}"
        );
    }
}

#[test]
fn statement_options_require_canonical_cutoff_and_complete_quote_context() {
    use finstack_quant_scenarios::ScenarioOptions;
    use finstack_quant_statements::evaluator::ObservationCutoff;
    use time::macros::date;
    let valid = r#"{"statements":{"cutoff":{"through":"2025-04-25"},"bindings":[]}}"#;
    let options = serde_json::from_str::<ScenarioOptions>(valid).expect("canonical cutoff");
    assert_eq!(
        options.statements.expect("options").cutoff,
        ObservationCutoff::Through(date!(2025 - 04 - 25))
    );
    for invalid in [
        r#"{"statements":{"cutoff":{"through":[2025,115]},"bindings":[]}}"#,
        r#"{"statements":{"cutoff":{"through":"2025-02-30"},"bindings":[]}}"#,
        r#"{"statements":{"bindings":[]}}"#,
    ] {
        serde_json::from_str::<ScenarioOptions>(invalid)
            .expect_err("cutoff must be explicit and canonical");
    }
    let binding = RateBindingSpec {
        node_id: "rate".into(),
        source: finstack_quant_scenarios::RateSource::Discount {
            curve_id: "DISC".into(),
        },
        start: date!(2025 - 01 - 01),
        end: date!(2026 - 01 - 01),
        compounding: Compounding::Continuous,
        day_count: DayCount::Bus252,
        context: Default::default(),
    };
    assert!(matches!(
        binding.validate(),
        Err(Error::Core(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::MissingCalendarForBus252
        )))
    ));
}

/// The explicit discount role includes the analytic Nelson–Siegel evaluator.
/// With beta1 and beta2 zero its continuous rate is exactly beta0. The
/// separate overnight alias has two unit factors and so quotes zero.
#[test]
fn statement_discount_and_overnight_projection_use_exact_sources() {
    use finstack_quant_core::market_data::context::MarketContextState;
    use finstack_quant_core::market_data::term_structures::{
        DiscountCurve, NelsonSiegelModel, OvernightProjection, ParametricCurve,
    };
    use finstack_quant_scenarios::{RateSource, StatementConfig};
    use time::macros::date;
    let as_of = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .build()
        .expect("unit discount factors");
    let ns = ParametricCurve::builder("NS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .model(NelsonSiegelModel::ns(0.03, 0.0, 0.0, 2.0).expect("flat model"))
        .build()
        .expect("analytic source");
    let sources = MarketContext::new()
        .insert(discount)
        .expect("OIS")
        .insert(ns)
        .expect("NS");
    let mut state = MarketContextState::try_from(&sources).expect("market state");
    state.overnight_projections.insert(
        "OIS".into(),
        OvernightProjection {
            index_id: "USD-SOFR".into(),
            projection_curve_id: "SOFR-ALIAS".into(),
        },
    );
    let mut market = MarketContext::try_from(state).expect("linked projection");
    let mut model =
        FinancialModelSpec::new("rates", build_periods("2025Q1..Q1", None).expect("periods"));
    let forecast = model.periods[0].get_id();
    model.nodes.insert(
        "rate".into(),
        NodeSpec::new("rate", NodeType::Value)
            .with_values(IndexMap::from([(forecast, 0.04.into())])),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let engine = ScenarioEngine::default().with_statements(StatementConfig::full_snapshot());
    for (source, expected) in [
        (
            RateSource::Projection {
                curve_id: "SOFR-ALIAS".into(),
                index_id: "USD-FEDFUNDS".into(),
            },
            None,
        ),
        (
            RateSource::Discount {
                curve_id: "NS".into(),
            },
            Some(0.03),
        ),
        (
            RateSource::Projection {
                curve_id: "SOFR-ALIAS".into(),
                index_id: "USD-SOFR".into(),
            },
            Some(0.0),
        ),
    ] {
        let spec = ScenarioSpec {
            id: "role".into(),
            operations: vec![OperationSpec::RateBinding {
                binding: RateBindingSpec {
                    node_id: "rate".into(),
                    source,
                    start: as_of,
                    end: date!(2026 - 01 - 01),
                    compounding: Compounding::Continuous,
                    day_count: DayCount::Act365F,
                    context: Default::default(),
                },
            }],
            ..Default::default()
        };
        let result = engine.apply(&spec, &mut ctx);
        if let Some(expected) = expected {
            let statement = result.expect("source").statements.expect("checked");
            assert!(
                (statement.result.get("rate", &forecast).expect("forecast") - expected).abs()
                    < 1e-14
            );
        } else {
            let error = result.expect_err("wrong contractual fixing index");
            assert!(
                error
                    .to_string()
                    .contains("supplies overnight benchmark USD-SOFR"),
                "{error}"
            );
            assert_eq!(
                ctx.model.as_deref().expect("model").nodes["rate"]
                    .values
                    .as_ref()
                    .expect("stored")[&forecast],
                AmountOrScalar::Scalar(0.04)
            );
        }
    }
}
