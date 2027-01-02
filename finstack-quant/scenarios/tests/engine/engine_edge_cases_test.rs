//! Tests for engine edge cases and error handling.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, RateBindingSpec, ScenarioEngine, ScenarioSpec,
    compose_scenarios,
};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::types::{AmountOrScalar, NodeSpec, NodeType};
use indexmap::IndexMap;
use time::Month;

#[test]
fn test_empty_operations_list() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let scenario = ScenarioSpec {
        id: "empty".into(),
        name: None,
        description: None,
        operations: vec![], // Empty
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
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 0);
    assert!(report.warnings.is_empty());
}

#[test]
fn test_multiple_operations_same_target_compound() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new().insert_price(
        "SPY",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
    );

    // Apply two shocks to the same equity
    let scenario = ScenarioSpec {
        id: "compound".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: -10.0, // First: 100 -> 90
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: 20.0, // Second: 90 -> 108
            },
        ],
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
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 2);

    // Both operations applied sequentially
    let price = market.get_price("SPY").unwrap();
    let money = price.get_price().expect("Expected Price scalar");
    let expected = 108.0;
    assert!((money.amount() - expected).abs() < 1e-12);
}

#[test]
fn test_scenario_composition_same_priority() {
    let s1 = ScenarioSpec {
        id: "s1".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["SPY".into()],
            pct: -5.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let s2 = ScenarioSpec {
        id: "s2".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["QQQ".into()],
            pct: -10.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let composed = compose_scenarios("s1+s2", vec![s1, s2]).expect("compose should succeed");

    assert_eq!(composed.operations.len(), 2);
    assert_eq!(composed.id, "s1+s2");
}

#[test]
fn test_scenario_composition_different_priorities() {
    let high_priority = ScenarioSpec {
        id: "high".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["SPY".into()],
            pct: -5.0,
        }],
        priority: -10, // Lower value = higher priority
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let low_priority = ScenarioSpec {
        id: "low".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["QQQ".into()],
            pct: -10.0,
        }],
        priority: 10,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let composed = compose_scenarios("composed", vec![low_priority, high_priority])
        .expect("compose should succeed");

    // High priority should come first
    assert_eq!(composed.operations.len(), 2);
    match &composed.operations[0] {
        OperationSpec::EquityPricePct { ids, pct } => {
            assert_eq!(ids[0], "SPY");
            assert_eq!(*pct, -5.0);
        }
        _ => panic!("Expected EquityPricePct"),
    }
}

#[test]
fn test_scenario_composition_keeps_priority_and_descriptions() {
    let spec = |id: &str, description: Option<&str>, priority: i32| ScenarioSpec {
        id: id.into(),
        name: None,
        description: description.map(Into::into),
        operations: Vec::new(),
        priority,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let composed = compose_scenarios(
        "composed",
        vec![
            spec("credit", Some("Credit spreads widen"), 7),
            spec("plain", None, 5),
            spec("rates", Some("Rates up 100bp"), 3),
        ],
    )
    .expect("compose should succeed");
    // The composed spec sorts where its first-running input did, and keeps
    // every present description in execution (priority) order.
    assert_eq!(composed.priority, 3);
    assert_eq!(
        composed.description.as_deref(),
        Some("Rates up 100bp + Credit spreads widen")
    );

    let json = serde_json::to_string(&spec("a", None, -2)).expect("serialize");
    let parsed = ScenarioSpec::from_json(&json).expect("parse");
    assert_eq!(parsed.id, "a");
    let undescribed = compose_scenarios("a+b", vec![parsed, spec("b", None, 4)]).expect("compose");
    assert_eq!(undescribed.id, "a+b");
    assert_eq!(undescribed.priority, -2);
    assert_eq!(undescribed.description, None);

    let empty = compose_scenarios("composed", Vec::new()).expect("empty compose");
    assert_eq!(empty.priority, 0);
    assert_eq!(empty.description, None);
}

#[test]
fn missing_equity_rejects_without_publication() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let scenario = ScenarioSpec {
        id: "missing".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["NONEXISTENT".into()],
            pct: -10.0,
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
        as_of: base_date,
    };

    let error = engine
        .apply(&scenario, &mut ctx)
        .expect_err("required equity target");
    assert!(error.to_string().contains("NONEXISTENT"));
    assert!(ctx.market.is_empty());
}

#[test]
fn test_attribute_based_operations_without_inventory_are_rejected() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let mut attrs = IndexMap::new();
    attrs.insert("sector".into(), "Energy".into());

    let scenario = ScenarioSpec {
        id: "attrs".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::InstrumentPricePctByAttr {
                attrs: attrs.clone(),
                pct: -5.0,
            },
            OperationSpec::InstrumentSpreadBpByAttr { attrs, bp: 50.0 },
        ],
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
        as_of: base_date,
    };

    let error = engine
        .apply(&scenario, &mut ctx)
        .expect_err("instrument-scoped operations need an inventory");
    assert!(
        matches!(&error, finstack_quant_scenarios::Error::Validation(message)
            if message.contains("no instruments were supplied")),
        "{error}"
    );
}

#[test]
fn test_stmt_forecast_percent_missing_node_errors() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let scenario = ScenarioSpec {
        id: "stmt_missing".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::StmtForecastPercent {
            node_id: "NOPE".into(),
            pct: 5.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let error = engine.apply(&scenario, &mut ctx).unwrap_err();
    assert!(
        matches!(&error, finstack_quant_scenarios::Error::NodeNotFound { node_id } if node_id == "NOPE"),
        "{error}"
    );
}

#[test]
fn test_rate_binding_missing_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let period_plan = build_periods("2025Q1..Q2", None).unwrap();
    let periods = period_plan.into_periods();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );

    let mut values = IndexMap::new();
    for period in &periods {
        values.insert(period.get_id(), AmountOrScalar::Scalar(0.05));
    }
    let node = NodeSpec::new("InterestRate", NodeType::Value).with_values(values);
    model.nodes.insert(node.node_id.clone(), node);

    let scenario = ScenarioSpec {
        id: "test".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::RateBinding {
            binding: RateBindingSpec {
                node_id: "InterestRate".into(),
                source: finstack_quant_scenarios::RateSource::Discount {
                    curve_id: "NONEXISTENT_CURVE".into(),
                },
                start: time::macros::date!(2025 - 01 - 01),
                end: time::macros::date!(2026 - 01 - 01),
                compounding: Compounding::Continuous,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                context: Default::default(),
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let error = engine.apply(&scenario, &mut ctx).unwrap_err();
    assert!(
        matches!(&error, finstack_quant_scenarios::Error::MarketDataNotFound { id } if id == "NONEXISTENT_CURVE"),
        "{error}"
    );
}

#[test]
fn test_rate_binding_missing_node() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let curve = DiscountCurve::builder("USD_SOFR")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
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
        operations: vec![OperationSpec::RateBinding {
            binding: RateBindingSpec {
                node_id: "NONEXISTENT_NODE".into(),
                source: finstack_quant_scenarios::RateSource::Discount {
                    curve_id: "USD_SOFR".into(),
                },
                start: time::macros::date!(2025 - 01 - 01),
                end: time::macros::date!(2026 - 01 - 01),
                compounding: Compounding::Continuous,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                context: Default::default(),
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let error = engine.apply(&scenario, &mut ctx).unwrap_err();
    assert!(
        matches!(&error, finstack_quant_scenarios::Error::NodeNotFound { node_id } if node_id == "NONEXISTENT_NODE"),
        "{error}"
    );
}

#[test]
fn test_time_roll_with_apply_shocks_false() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new().insert_price(
        "SPY",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
    );

    let invalid = ScenarioSpec {
        id: "roll_only_with_extra_op".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: false,
                roll_mode: finstack_quant_scenarios::TimeRollMode::WeekendsOnlyModifiedFollowing,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: -10.0,
            },
        ],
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
        as_of: base_date,
    };
    let err = engine
        .apply(&invalid, &mut ctx)
        .expect_err("roll-only scenario with trailing shock must be rejected");
    assert!(
        err.to_string().contains("sole operation"),
        "unexpected error: {err}"
    );
    assert_eq!(ctx.as_of, base_date, "rejected scenario must not roll date");

    let scenario = ScenarioSpec {
        id: "roll_only".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: finstack_quant_scenarios::TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1, "Only time roll should apply");
    assert!(
        report.warnings.is_empty(),
        "warnings: {:?}",
        report.warnings
    );

    // Date should be rolled. 2025-01-01 + 1M is Saturday 2025-02-01, so the
    // WeekendsOnlyModifiedFollowing mode carries the target to Monday 2025-02-03 (33 days).
    let expected = time::macros::date!(2025 - 02 - 03);
    assert_eq!(ctx.as_of, expected);

    let spy = market
        .get_price("SPY")
        .expect("SPY remains in market")
        .get_price()
        .expect("Expected Price scalar");
    assert_eq!(spy.amount(), 100.0, "SPY price must remain unchanged");
}

#[test]
fn test_time_roll_with_apply_shocks_true() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new().insert_price(
        "SPY",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
    );

    let scenario = ScenarioSpec {
        id: "roll_and_shock".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1W".into(),
                apply_shocks: true, // Should continue to other ops
                roll_mode: finstack_quant_scenarios::TimeRollMode::WeekendsOnlyModifiedFollowing,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: -10.0, // Should be applied
            },
        ],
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
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 2, "Both ops should apply");
    assert_eq!(ctx.as_of, time::macros::date!(2025 - 01 - 08));

    // Verify price was shocked
    let price = market.get_price("SPY").unwrap();
    let money = price.get_price().expect("Expected Price scalar");
    assert!((money.amount() - 90.0).abs() < 1e-12);
}
