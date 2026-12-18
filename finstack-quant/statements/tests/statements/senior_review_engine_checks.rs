//! Regression coverage for evaluated input units and accounting-check policies.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::builtins::{
    BalanceSheetArticulation, CashReconciliation, RetainedEarningsReconciliation,
};
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckConfig, CheckContext, CheckSuite, CheckSuiteSpec, FormulaCheckSpec,
    Severity, SignConventionPolicy,
};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::evaluator::MonteCarloConfig;
use finstack_quant_statements::types::NodeValueType;
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeId};

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).unwrap()
}

fn opening() -> finstack_quant_statements::checks::DatedOpening {
    finstack_quant_statements::checks::DatedOpening {
        date: time::macros::date!(2025 - 01 - 01),
        value: AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
    }
}

fn identities(tolerance: Option<f64>) -> Vec<Box<dyn Check>> {
    vec![
        Box::new(BalanceSheetArticulation {
            assets_nodes: vec![NodeId::new("a")],
            liabilities_nodes: vec![NodeId::new("b")],
            equity_nodes: vec![NodeId::new("c")],
            tolerance,
        }),
        Box::new(CashReconciliation {
            cash_balance_node: NodeId::new("a"),
            total_cash_flow_node: NodeId::new("b"),
            opening_balance: opening(),
            adjustment_nodes: vec![],
            cfo_node: None,
            cfi_node: None,
            cff_node: None,
            tolerance,
        }),
        Box::new(RetainedEarningsReconciliation {
            retained_earnings_node: NodeId::new("a"),
            net_income_node: NodeId::new("b"),
            opening_balance: opening(),
            dividends_node: None,
            other_adjustments: vec![],
            tolerance,
            dividends_sign_convention: SignConventionPolicy::MagnitudePositive,
        }),
    ]
}

fn money_model(currency: Currency) -> FinancialModelSpec {
    {
        let mut model_builder = ModelBuilder::new("units");
        model_builder.periods("2025Q1..Q2", Some("2025Q1")).unwrap();
        model_builder.value(
            "a",
            &[
                (q(1), AmountOrScalar::amount(100.0, Currency::USD).unwrap()),
                (q(2), AmountOrScalar::amount(110.0, Currency::USD).unwrap()),
            ],
        );
        model_builder.value(
            "b",
            &[
                (q(1), AmountOrScalar::amount(60.0, currency).unwrap()),
                (q(2), AmountOrScalar::amount(60.0, currency).unwrap()),
            ],
        );
        model_builder.value(
            "c",
            &[
                (q(1), AmountOrScalar::amount(40.0, currency).unwrap()),
                (q(2), AmountOrScalar::amount(50.0, currency).unwrap()),
            ],
        );
        model_builder.build().unwrap()
    }
}

#[test]
fn prepared_and_ordinary_evaluation_reject_changed_input_currency() {
    let mut model = money_model(Currency::USD);
    let mut evaluator = Evaluator::new();
    let prepared = evaluator.prepare(&model).unwrap();
    model
        .get_node_mut("a")
        .unwrap()
        .values
        .as_mut()
        .unwrap()
        .insert(q(1), AmountOrScalar::amount(2.0, Currency::EUR).unwrap());
    for error in [
        evaluator.evaluate_prepared(&model, &prepared).unwrap_err(),
        evaluator.evaluate(&model).unwrap_err(),
        evaluator
            .evaluate_monte_carlo(&model, &MonteCarloConfig::new(2, 42, ["a", "b", "c"]), None)
            .unwrap_err(),
    ] {
        assert!(
            error.to_string().to_lowercase().contains("currency")
                || error.to_string().contains("declares")
        );
    }
}

#[test]
fn prepared_evaluation_rejects_scalar_replacement_and_changed_declaration() {
    let mut model = money_model(Currency::USD);
    let mut evaluator = Evaluator::new();
    let prepared = evaluator.prepare(&model).unwrap();
    let node = model.get_node_mut("a").unwrap();
    node.values = Some(
        [(q(1), 2.0.into()), (q(2), 3.0.into())]
            .into_iter()
            .collect(),
    );
    assert!(
        evaluator
            .evaluate_prepared(&model, &prepared)
            .unwrap_err()
            .to_string()
            .contains("declares")
    );
    model.get_node_mut("a").unwrap().value_type = Some(NodeValueType::Scalar);
    assert!(
        evaluator
            .evaluate_prepared(&model, &prepared)
            .unwrap_err()
            .to_string()
            .contains("declared value type")
    );
}

#[test]
fn prepared_evaluation_accepts_changed_amounts_in_the_original_currency() {
    let mut model = money_model(Currency::USD);
    let mut evaluator = Evaluator::new();
    let prepared = evaluator.prepare(&model).unwrap();
    model
        .get_node_mut("a")
        .unwrap()
        .values
        .as_mut()
        .unwrap()
        .insert(q(1), AmountOrScalar::amount(2.0, Currency::USD).unwrap());
    let result = evaluator.evaluate_prepared(&model, &prepared).unwrap();
    assert_eq!(
        result.get_money("a", &q(1)),
        Some(Money::from((2_i64, Currency::USD)))
    );
}

#[test]
fn accounting_identities_reject_foreign_currency_and_scalar_money_mix() {
    let foreign = money_model(Currency::EUR);
    let foreign_results = Evaluator::new().evaluate(&foreign).unwrap();
    for check in identities(None) {
        assert!(
            check
                .execute(&CheckContext::new(&foreign, &foreign_results))
                .unwrap_err()
                .to_string()
                .contains("incompatible units")
        );
    }
    let mut scalar = money_model(Currency::USD);
    let node = scalar.get_node_mut("b").unwrap();
    node.values = Some(
        [(q(1), 60.0.into()), (q(2), 60.0.into())]
            .into_iter()
            .collect(),
    );
    node.value_type = Some(NodeValueType::Scalar);
    let scalar_results = Evaluator::new().evaluate(&scalar).unwrap();
    for check in identities(None) {
        assert!(
            check
                .execute(&CheckContext::new(&scalar, &scalar_results))
                .unwrap_err()
                .to_string()
                .contains("incompatible units")
        );
    }
    let same = money_model(Currency::USD);
    let results = Evaluator::new().evaluate(&same).unwrap();
    for check in identities(None) {
        assert!(check.execute(&CheckContext::new(&same, &results)).is_ok());
    }
}

#[test]
fn precomputed_identity_checks_reject_units_that_disagree_with_the_model() {
    let mut model = money_model(Currency::EUR);
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    for value_type in results.node_value_types.values_mut() {
        *value_type = NodeValueType::Scalar;
    }
    let suite = CheckSuite::builder("precomputed units")
        .add_check(BalanceSheetArticulation {
            assets_nodes: vec![NodeId::new("a")],
            liabilities_nodes: vec![NodeId::new("b")],
            equity_nodes: vec![NodeId::new("c")],
            tolerance: None,
        })
        .build()
        .expect("unique check ids");
    // The numeric balance sheet articulates in both periods. Stale scalar
    // metadata must not hide that the operands use different currencies.
    for declarations_present in [true, false] {
        if !declarations_present {
            for node in model.nodes.values_mut() {
                node.value_type = None;
            }
        }
        let error = suite
            .run_model(
                &model,
                &finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
                Some(&results),
            )
            .unwrap_err();
        assert!(
            error.to_string().contains("result units")
                || error.to_string().contains("not a verified run"),
            "{error}"
        );
        for check in identities(None) {
            assert!(
                check
                    .execute(&CheckContext::new(&model, &results))
                    .unwrap_err()
                    .to_string()
                    .contains("result units")
            );
        }
    }
}

#[test]
fn precomputed_checks_reject_explicit_currency_changes_with_stale_declarations() {
    let mut model = money_model(Currency::USD);
    let results = Evaluator::new().evaluate(&model).unwrap();
    let node = model.get_node_mut("b").unwrap();
    for amount in node.values.as_mut().unwrap().values_mut() {
        *amount = AmountOrScalar::amount(60.0, Currency::EUR).unwrap();
    }
    let suite = CheckSuite::builder("changed explicit units")
        .add_check(BalanceSheetArticulation {
            assets_nodes: vec![NodeId::new("a")],
            liabilities_nodes: vec![NodeId::new("b")],
            equity_nodes: vec![NodeId::new("c")],
            tolerance: None,
        })
        .build()
        .expect("unique check ids");
    let error = suite
        .run_model(
            &model,
            &finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
            Some(&results),
        )
        .unwrap_err();
    // The model changed after the run, so the results are not its run.
    assert!(error.to_string().contains("not a verified run"), "{error}");
}

#[test]
fn precomputed_inferred_money_units_keep_valid_results_and_missing_node_warnings() {
    let model = {
        let mut model_builder = ModelBuilder::new("inferred units");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "a",
            &[
                (q(1), AmountOrScalar::amount(100.0, Currency::USD).unwrap()),
                (q(2), AmountOrScalar::amount(200.0, Currency::USD).unwrap()),
            ],
        );
        model_builder.compute("b", "a * 0.6").unwrap();
        model_builder.compute("c", "a * 0.4").unwrap();
        model_builder.build().unwrap()
    };
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    let suite = CheckSuite::builder("inferred precomputed units")
        .add_check(BalanceSheetArticulation {
            assets_nodes: vec![NodeId::new("a")],
            liabilities_nodes: vec![NodeId::new("b")],
            equity_nodes: vec![NodeId::new("c")],
            tolerance: None,
        })
        .build()
        .expect("unique check ids");
    assert!(
        suite
            .run_model(
                &model,
                &finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
                Some(&results)
            )
            .unwrap()
            .results[0]
            .passed()
    );
    results.node_value_types.clear();
    assert!(
        suite
            .run_model(
                &model,
                &finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
                Some(&results)
            )
            .unwrap()
            .results[0]
            .passed()
    );
    results.cells.shift_remove("b");
    let report = suite
        .run_model(
            &model,
            &finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
            Some(&results),
        )
        .unwrap();
    let findings = &report.results[0].findings;
    assert_eq!(findings.len(), 2);
    assert!(findings.iter().all(|finding| {
        finding.severity == Severity::Warning && finding.message.contains("[b]")
    }));
}

#[test]
fn accounting_identities_reject_invalid_tolerance_overrides() {
    let model = money_model(Currency::USD);
    let results = Evaluator::new().evaluate(&model).unwrap();
    for tolerance in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01] {
        for check in identities(Some(tolerance)) {
            assert!(
                check
                    .execute(&CheckContext::new(&model, &results))
                    .unwrap_err()
                    .to_string()
                    .contains("finite and nonnegative")
            );
        }
    }
}

#[test]
fn check_configs_reject_invalid_numeric_policies_even_for_empty_suites() {
    let model = money_model(Currency::USD);
    let results = Evaluator::new().evaluate(&model).unwrap();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
        for config in [
            CheckConfig {
                default_tolerance: bad,
                ..Default::default()
            },
            CheckConfig {
                default_relative_tolerance: bad,
                ..Default::default()
            },
            CheckConfig {
                materiality_threshold: bad,
                ..Default::default()
            },
        ] {
            assert!(config.validate().is_err());
            assert!(
                CheckSuiteSpec {
                    name: "empty".into(),
                    description: None,
                    builtin_checks: Vec::new(),
                    formula_checks: Vec::new(),
                    config: config.clone(),
                }
                .resolve()
                .is_err()
            );
            let suite = CheckSuite::builder("empty")
                .config(config)
                .build()
                .expect("unique check ids");
            assert!(suite.run(&model, &results).is_err());
        }
    }
    assert!(
        CheckConfig {
            default_tolerance: 0.0,
            default_relative_tolerance: 0.0,
            materiality_threshold: 0.0,
            ..Default::default()
        }
        .validate()
        .is_ok()
    );
}

#[test]
fn shared_formula_check_history_preserves_temporal_results_and_visibility() {
    let model = {
        let mut model_builder = ModelBuilder::new("history");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "x",
            &[
                (q(1), 10.0.into()),
                (q(2), 20.0.into()),
                (q(3), 30.0.into()),
                (q(4), 40.0.into()),
            ],
        );
        // Prior quarter plus the trailing two-slot mean, including the partial first window.
        model_builder.value(
            "expected",
            &[
                (q(1), 10.0.into()),
                (q(2), 25.0.into()),
                (q(3), 45.0.into()),
                (q(4), 65.0.into()),
            ],
        );
        model_builder.build().unwrap()
    };
    let results = Evaluator::new().evaluate(&model).unwrap();
    let check = FormulaCheckSpec {
        id: "temporal".into(),
        name: "Temporal parity".into(),
        category: CheckCategory::InternalConsistency,
        severity: Severity::Error,
        formula: "expected - (coalesce(lag(x, 1), 0) + rolling_mean(x, 2, 1))".into(),
        message_template: "bad {period}".into(),
        mode: finstack_quant_statements::checks::FormulaCheckMode::Residual,
        scope: finstack_quant_statements::checks::PeriodScope::AllPeriods,
        eligibility: None,
        tolerance: Some(1e-10),
    };
    let result = check.execute(&CheckContext::new(&model, &results)).unwrap();
    assert!(result.passed(), "{:?}", result.findings);
    assert_eq!(result.evaluated, 4);
    assert_eq!(result.comparisons.len(), 4);
    for (entry, period) in result.comparisons.iter().zip([q(1), q(2), q(3), q(4)]) {
        assert_eq!(entry.period, Some(period));
        assert_eq!(entry.difference.value(), 0.0);
    }
}
