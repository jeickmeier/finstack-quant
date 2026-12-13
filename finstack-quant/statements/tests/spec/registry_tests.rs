//! Integration tests for the dynamic metric registry.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::registry::{MetricDefinition, MetricRegistry, Registry, UnitType};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::AmountOrScalar;
use indexmap::IndexMap;

fn corporate() -> Taxonomy {
    Taxonomy::load("corporate").unwrap()
}

#[test]
fn test_load_builtins() {
    let mut registry = Registry::new();
    registry.load_builtins().unwrap();

    // Should have loaded metrics from all four files
    assert!(!registry.is_empty());

    // Check that fin namespace exists
    assert!(registry.all_metrics().any(|(id, _)| id.starts_with("fin.")));
}

/// STATEMENTS-CONTRACTS-007: the accepted six-row earnings table is the
/// taxonomy's derivations; the four margins and two cost ratios are metrics
/// over them.
#[test]
fn earnings_are_taxonomy_derivations_and_margins_are_metrics_over_them() {
    let taxonomy = corporate();
    for (id, derivation) in [
        ("gross_profit", "revenue - cogs"),
        ("operating_income", "gross_profit - opex"),
        ("ebit", "operating_income"),
        ("depreciation_amortization", "depreciation + amortization"),
        ("ebitda", "ebit + depreciation_amortization"),
        ("ebt", "ebit - interest_expense"),
        ("net_income", "ebt - tax_expense"),
    ] {
        assert_eq!(
            taxonomy.get_item(id).unwrap().derivation.as_deref(),
            Some(derivation),
            "{id}"
        );
    }
    let registry = Registry::with_builtins().unwrap();
    for (id, formula) in [
        ("fin.gross_margin", "ratio(gross_profit, revenue)"),
        ("fin.operating_margin", "ratio(operating_income, revenue)"),
        ("fin.ebitda_margin", "ratio(ebitda, revenue)"),
        ("fin.net_margin", "ratio(net_income, revenue)"),
        ("fin.cogs_as_pct_revenue", "ratio(cogs, revenue)"),
        ("fin.opex_as_pct_revenue", "ratio(opex, revenue)"),
    ] {
        let metric = registry.get(id).unwrap();
        assert_eq!(metric.definition.formula, formula, "{id}");
        // The earnings are model nodes, not metrics: nothing is qualified.
        assert_eq!(metric.qualified_formula, formula, "{id}");
        assert!(metric.dependencies.is_empty(), "{id}");
    }
    assert_eq!(
        registry
            .get("fin.gross_margin")
            .unwrap()
            .definition
            .unit_type,
        Some(UnitType::Percentage)
    );
    // No earnings subtotal is a metric.
    for subtotal in [
        "gross_profit",
        "operating_income",
        "ebit",
        "ebitda",
        "ebt",
        "net_income",
    ] {
        assert!(!registry.has(&format!("fin.{subtotal}")), "{subtotal}");
    }
}

/// A year of quarters with the bundled metrics and the inputs the return
/// ratios read. Quarterly net income is 10 (EBIT 40, interest 10, tax 20)
/// unless `revenue` moves it.
fn returns_model(
    revenue: [f64; 4],
    configure: impl Fn(&mut finstack_quant_statements::builder::ModelBuilder),
) -> finstack_quant_statements::types::FinancialModelSpec {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::types::RollupMethod;

    let series = |values: [f64; 4]| -> Vec<(PeriodId, f64)> {
        (1..=4_u8)
            .zip(values)
            .map(|(quarter, value)| (PeriodId::quarter(2025, quarter).expect("quarter"), value))
            .collect()
    };
    let mut builder = ModelBuilder::new("returns");
    builder.periods("2025Q1..Q4", None).expect("periods");
    for (node, values, rollup) in [
        ("revenue", revenue, RollupMethod::Sum),
        ("cogs", [40.0; 4], RollupMethod::Sum),
        ("opex", [20.0; 4], RollupMethod::Sum),
        ("interest_expense", [10.0; 4], RollupMethod::Sum),
        ("tax_expense", [20.0; 4], RollupMethod::Sum),
        ("depreciation", [0.0; 4], RollupMethod::Sum),
        ("amortization", [0.0; 4], RollupMethod::Sum),
        ("scheduled_cash_interest_due", [10.0; 4], RollupMethod::Sum),
        ("scheduled_principal_due", [0.0; 4], RollupMethod::Sum),
        ("cash_interest", [10.0; 4], RollupMethod::Sum),
        ("capex", [5.0; 4], RollupMethod::Sum),
        ("cash_taxes", [4.0; 4], RollupMethod::Sum),
        ("free_cash_flow", [20.0; 4], RollupMethod::Sum),
        ("funds_from_operations", [25.0; 4], RollupMethod::Sum),
        ("operating_tax", [8.0, 8.0, -4.0, 8.0], RollupMethod::Sum),
        (
            "total_equity",
            [100.0, 300.0, 500.0, 700.0],
            RollupMethod::PeriodEnd,
        ),
        (
            "total_assets",
            [900.0, 1100.0, 1300.0, 1500.0],
            RollupMethod::PeriodEnd,
        ),
        ("current_liabilities", [100.0; 4], RollupMethod::PeriodEnd),
        ("total_debt", [400.0; 4], RollupMethod::PeriodEnd),
        ("cash", [50.0; 4], RollupMethod::PeriodEnd),
        ("accounts_receivable", [40.0; 4], RollupMethod::PeriodEnd),
        ("inventory", [20.0; 4], RollupMethod::PeriodEnd),
        ("accounts_payable", [16.0; 4], RollupMethod::PeriodEnd),
        (
            "operating_invested_capital",
            [300.0, 340.0, 380.0, -400.0],
            RollupMethod::PeriodEnd,
        ),
    ] {
        builder.value_scalar(node, &series(values));
        builder.rollup(node, rollup).expect("known node");
    }
    configure(&mut builder);
    builder.taxonomy(corporate()).unwrap();
    builder.add_available_metrics(&Registry::with_builtins().unwrap());
    builder.build().expect("valid model")
}

/// The bundled returns divide same-period earnings by the average of the
/// opening and closing balance (STATEMENTS-CONTRACTS-009).
#[test]
fn bundled_returns_use_average_balances_and_explicit_operating_inputs() {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::evaluator::{CellStatus, UnavailableReason};

    let model = returns_model([100.0, 100.0, 100.0, 50.0], |_| {});
    let results = Evaluator::new().evaluate(&model).expect("evaluation");
    let q = |quarter: u8| PeriodId::quarter(2025, quarter).expect("quarter");
    let close = |node: &str, quarter: u8, expected: f64| {
        let actual = results.get(node, &q(quarter)).expect("value");
        assert!(
            (actual - expected).abs() < 1e-12,
            "{node} Q{quarter}: {actual}"
        );
    };

    // Q1 has no opening balance: every return is unavailable, not a
    // period-end approximation.
    for metric in ["fin.roe", "fin.roa", "fin.roce", "fin.roic"] {
        let cell = results.get_cell(metric, &q(1)).expect("cell");
        assert_eq!(cell.status, CellStatus::Unavailable, "{metric}");
    }
    // Q2: net income 10, EBIT 40, operating tax 8.
    close("fin.roe", 2, 10.0 / 200.0);
    close("fin.roa", 2, 10.0 / 1000.0);
    close("fin.roce", 2, 40.0 / 900.0);
    close("fin.roic", 2, 32.0 / 320.0);
    // Q3: an operating tax credit of 4 raises the ROIC numerator to 44.
    close("fin.roic", 3, 44.0 / 360.0);
    // Q4: revenue of 50 is a loss of 40 after interest and tax; it stays signed.
    close("fin.roe", 4, -40.0 / 600.0);
    close("fin.roa", 4, -40.0 / 1400.0);
    // Q4 average invested capital is (380 - 400) / 2 = -10: no return.
    let roic = results.get_cell("fin.roic", &q(4)).expect("cell");
    assert_eq!(roic.status, CellStatus::Unavailable);
    assert_eq!(roic.reason, Some(UnavailableReason::UndefinedBase));
    // Statement tax and operating tax are separate inputs.
    assert_eq!(results.get("tax_expense", &q(3)), Some(20.0));
}

/// A coarser period recomputes each return from its own earnings and its
/// own opening and closing balances.
#[test]
fn bundled_returns_roll_up_on_the_coarser_period_balances() {
    use finstack_quant_core::dates::{PeriodId, PeriodKind};
    use finstack_quant_statements::evaluator::{CellStatus, RollupSpec};

    let model = returns_model([100.0; 4], |_| {});
    let results = Evaluator::new().evaluate(&model).expect("evaluation");
    let halves = results
        .rollup(
            &model,
            &RollupSpec {
                frequency: PeriodKind::SemiAnnual,
                methods: indexmap::IndexMap::new(),
            },
        )
        .expect("half-year rollup");
    let h = |half: &str| -> PeriodId { half.parse().expect("half-year id") };

    // H1 has no opening balance in the model.
    assert_eq!(
        halves
            .get_cell("fin.roe", &h("2025H1"))
            .expect("cell")
            .status,
        CellStatus::Unavailable
    );
    // H2: net income 20 over the average of the H1 close (300) and the H2
    // close (700), not an average of the quarterly returns.
    let roe = halves.get("fin.roe", &h("2025H2")).expect("value");
    assert!((roe - 20.0 / 500.0).abs() < 1e-12, "{roe}");
    let roce = halves.get("fin.roce", &h("2025H2")).expect("value");
    assert!((roce - 80.0 / 1200.0).abs() < 1e-12, "{roce}");
}

/// The returns read the shared reported-cost earnings, so D&A inside `cogs`
/// and `opex` is not subtracted again, and no return reads `taxes`.
#[test]
fn builtin_return_metrics_read_the_shared_earnings() {
    let registry = Registry::with_builtins().unwrap();
    for (id, earnings) in [
        ("fin.roe", "net_income"),
        ("fin.roa", "net_income"),
        ("fin.roic", "ebit"),
        ("fin.roce", "ebit"),
    ] {
        let metric = registry.get(id).unwrap();
        assert!(
            metric
                .definition
                .requires
                .iter()
                .any(|input| input == earnings),
            "{id}: {:?}",
            metric.definition.requires
        );
        let formula = &metric.definition.formula;
        assert!(formula.starts_with("ratio("), "{id}: {formula}");
        assert!(!formula.contains("taxes"), "{id}: {formula}");
    }
}

/// One quarter of the bundled income statement with the named inputs.
fn income_statement(
    inputs: &[(&str, Option<f64>)],
) -> finstack_quant_statements::evaluator::StatementResult {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::evaluator::Evaluator;

    let registry = Registry::with_builtins().unwrap();
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let mut builder = ModelBuilder::new("income-statement");
    builder.periods("2025Q1..Q1", None).unwrap();
    builder.taxonomy(corporate()).unwrap();
    for (node, value) in inputs {
        let observations: Vec<_> = value.iter().map(|value| (q1, *value)).collect();
        builder.value_scalar(*node, &observations);
    }
    for metric in [
        "fin.ebitda_margin",
        "fin.net_margin",
        "fin.gross_margin",
        "fin.operating_margin",
        "fin.cogs_as_pct_revenue",
        "fin.opex_as_pct_revenue",
    ] {
        builder.add_metric_from_registry(metric, &registry).unwrap();
    }
    Evaluator::new()
        .evaluate(&builder.build().unwrap())
        .unwrap()
}

/// An income statement worked by hand. Reported COGS of 400 includes 20 of
/// depreciation; reported OPEX of 300 includes 30 of depreciation and 30 of
/// amortization. The included D&A of 80 is added back once, in EBITDA.
#[test]
fn reported_costs_include_da_and_ebitda_adds_it_back_once() {
    use finstack_quant_core::dates::PeriodId;
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let result = income_statement(&[
        ("revenue", Some(1_000.0)),
        ("cogs", Some(400.0)),
        ("opex", Some(300.0)),
        ("depreciation", Some(50.0)),
        ("amortization", Some(30.0)),
        ("interest_expense", Some(40.0)),
        ("tax_expense", Some(65.0)),
    ]);
    for (node, expected) in [
        ("gross_profit", 600.0),
        ("operating_income", 300.0),
        ("ebit", 300.0),
        ("ebitda", 380.0),
        ("ebt", 260.0),
        ("net_income", 195.0),
        ("fin.gross_margin", 0.6),
        ("fin.operating_margin", 0.3),
        ("fin.ebitda_margin", 0.38),
        ("fin.net_margin", 0.195),
        ("fin.cogs_as_pct_revenue", 0.4),
        ("fin.opex_as_pct_revenue", 0.3),
    ] {
        assert_eq!(result.get(node, &q1), Some(expected), "{node}");
    }
}

/// An expense credit keeps its negative sign, a known zero is a zero, and a
/// loss keeps its sign in a margin on positive revenue.
#[test]
fn expense_credits_and_losses_keep_their_sign() {
    use finstack_quant_core::dates::PeriodId;
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let result = income_statement(&[
        ("revenue", Some(1_000.0)),
        ("cogs", Some(1_200.0)),
        // A reversal larger than the period's charges.
        ("opex", Some(-50.0)),
        ("depreciation", Some(0.0)),
        ("amortization", Some(0.0)),
        ("interest_expense", Some(0.0)),
        ("tax_expense", Some(-30.0)),
    ]);
    for (node, expected) in [
        ("gross_profit", -200.0),
        ("operating_income", -150.0),
        ("ebitda", -150.0),
        ("net_income", -120.0),
        ("fin.gross_margin", -0.2),
        ("fin.net_margin", -0.12),
        ("fin.opex_as_pct_revenue", -0.05),
    ] {
        assert_eq!(result.get(node, &q1), Some(expected), "{node}");
    }
}

/// A margin is unavailable, with a reason, when revenue is missing, zero or
/// negative; a missing dependency makes the affected earnings unavailable.
#[test]
fn margins_are_unavailable_without_positive_revenue() {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::evaluator::{CellStatus, UnavailableReason};
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let statement = |revenue: Option<f64>, depreciation: Option<f64>| {
        income_statement(&[
            ("revenue", revenue),
            ("cogs", Some(400.0)),
            ("opex", Some(300.0)),
            ("depreciation", depreciation),
            ("amortization", Some(30.0)),
            ("interest_expense", Some(40.0)),
            ("tax_expense", Some(65.0)),
        ])
    };
    let reason = |result: &finstack_quant_statements::evaluator::StatementResult, node: &str| {
        let cell = result.get_cell(node, &q1).expect("cell");
        assert_eq!(cell.status, CellStatus::Unavailable, "{node}");
        cell.reason
    };
    for (revenue, expected) in [
        (Some(0.0), UnavailableReason::UndefinedBase),
        (Some(-10.0), UnavailableReason::UndefinedBase),
        (None, UnavailableReason::MissingInput),
    ] {
        let result = statement(revenue, Some(50.0));
        for margin in [
            "fin.gross_margin",
            "fin.operating_margin",
            "fin.ebitda_margin",
            "fin.net_margin",
            "fin.cogs_as_pct_revenue",
            "fin.opex_as_pct_revenue",
        ] {
            assert_eq!(
                reason(&result, margin),
                Some(expected),
                "{margin} at {revenue:?}"
            );
        }
    }
    // Zero revenue still gives the earnings lines themselves.
    assert_eq!(
        statement(Some(0.0), Some(50.0)).get("operating_income", &q1),
        Some(-700.0)
    );
    // A missing add-back leaves EBITDA and its margin unavailable, and
    // nothing else.
    let result = statement(Some(1_000.0), None);
    for node in ["ebitda", "fin.ebitda_margin"] {
        assert_eq!(reason(&result, node), Some(UnavailableReason::MissingInput));
    }
    assert_eq!(result.get("fin.net_margin", &q1), Some(0.195));
}

#[test]
fn test_builtin_leverage_metrics() {
    let mut registry = Registry::new();
    registry.load_builtins().unwrap();

    // Test leverage metrics
    assert!(registry.has("fin.debt_to_equity"));
    assert!(registry.has("fin.debt_to_ebitda"));
    assert!(registry.has("fin.interest_coverage"));

    let interest_coverage = registry.get("fin.interest_coverage").unwrap();
    assert_eq!(
        interest_coverage.definition.formula,
        "ratio(ttm(ebitda), ttm(interest_expense))"
    );
}

#[test]
fn builtin_credit_ratios_use_ttm_flows() {
    let registry = Registry::with_builtins().unwrap();

    let debt_to_ebitda = registry.get("fin.debt_to_ebitda").unwrap();
    assert_eq!(
        debt_to_ebitda.definition.formula,
        "ratio(total_debt, ttm(ebitda))"
    );

    let debt_service_coverage = registry.get("fin.debt_service_coverage").unwrap();
    assert_eq!(
        debt_service_coverage.definition.formula,
        "ratio(ttm(ebitda), ttm(scheduled_cash_interest_due + scheduled_principal_due))"
    );
}

#[test]
fn test_load_from_json_str() {
    let json = r#"{
        "namespace": "test",
        "schema_version": 1,
        "metrics": [
            {
                "id": "gross_margin",
                "name": "Gross Margin",
                "formula": "gross_profit / revenue",
                "description": "Margin percentage",
                "category": "margins",
                "unit_type": "percentage"
            }
        ]
    }"#;

    let mut registry = Registry::new();
    registry.load_from_json_str(json).unwrap();

    assert!(registry.has("test.gross_margin"));
    assert_eq!(registry.len(), 1);
}

#[test]
fn test_namespace_listing() {
    let json = r#"{
        "namespace": "test",
        "schema_version": 1,
        "metrics": [
            {
                "id": "metric1",
                "name": "Metric 1",
                "formula": "a + b"
            },
            {
                "id": "metric2",
                "name": "Metric 2",
                "formula": "c - d"
            }
        ]
    }"#;

    let mut registry = Registry::new();
    registry.load_from_json_str(json).unwrap();

    let test_metrics: Vec<_> = registry
        .metric_ids()
        .filter(|id| id.starts_with("test."))
        .collect();
    assert_eq!(test_metrics.len(), 2);
}

#[test]
fn test_duplicate_metric_error() {
    let json = r#"{
        "namespace": "test",
        "schema_version": 1,
        "metrics": [
            {
                "id": "gross_margin",
                "name": "Gross Margin",
                "formula": "gross_profit / revenue"
            }
        ]
    }"#;

    let mut registry = Registry::new();
    registry.load_from_json_str(json).unwrap();

    // Try to load again
    let result = registry.load_from_json_str(json);
    assert!(result.is_err());
}

#[test]
fn test_invalid_formula_error() {
    let json = r#"{
        "namespace": "test",
        "schema_version": 1,
        "metrics": [
            {
                "id": "invalid",
                "name": "Invalid",
                "formula": "a + + b"
            }
        ]
    }"#;

    let mut registry = Registry::new();
    let result = registry.load_from_json_str(json);
    assert!(result.is_err());
}

#[test]
fn test_compile_time_formula_error() {
    let json = r#"{
        "namespace": "test",
        "schema_version": 1,
        "metrics": [
            {
                "id": "invalid",
                "name": "Invalid",
                "formula": "sum()"
            }
        ]
    }"#;

    let mut registry = Registry::new();
    let result = registry.load_from_json_str(json);
    assert!(result.is_err());
}

#[test]
fn test_multiple_namespaces() {
    let json1 = r#"{
        "namespace": "test1",
        "schema_version": 1,
        "metrics": [
            {"id": "m1", "name": "M1", "formula": "a + b"}
        ]
    }"#;

    let json2 = r#"{
        "namespace": "test2",
        "schema_version": 1,
        "metrics": [
            {"id": "m2", "name": "M2", "formula": "c - d"}
        ]
    }"#;

    let mut registry = Registry::new();
    registry.load_from_json_str(json1).unwrap();
    registry.load_from_json_str(json2).unwrap();

    assert!(
        registry
            .all_metrics()
            .any(|(id, _)| id.starts_with("test1."))
    );
    assert!(
        registry
            .all_metrics()
            .any(|(id, _)| id.starts_with("test2."))
    );
}

#[test]
fn test_model_builder_with_available_metrics() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(60_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(66_000.0),
                ),
            ],
        );
        model_builder
    };

    // A metric named explicitly makes its inputs mandatory: the taxonomy
    // derives `gross_profit` for it.
    let mut selected = ModelBuilder::from_spec(model.build().unwrap()).unwrap();
    let registry = Registry::with_builtins().unwrap();
    selected.taxonomy(corporate()).unwrap();
    selected
        .add_metric_from_registry("fin.gross_margin", &registry)
        .unwrap();
    let selected = selected.build().unwrap();
    assert!(selected.has_node("gross_profit"));
    assert!(selected.has_node("fin.gross_margin"));

    // The whole catalogue needs inputs this model does not have: the
    // metrics it cannot compute are left out and the model still builds.
    let mut whole_catalogue = ModelBuilder::from_spec(selected).unwrap();
    whole_catalogue.taxonomy(corporate()).unwrap();
    whole_catalogue.add_available_metrics(&registry);
    let whole_catalogue = whole_catalogue.build().unwrap();
    assert!(whole_catalogue.has_node("fin.cogs_as_pct_revenue"));
    assert!(!whole_catalogue.has_node("fin.debt_to_ebitda"));
}

#[test]
fn test_evaluate_model_with_select_metrics() {
    // Add only the metrics this model needs.
    let mut registry = Registry::new();
    registry.load_builtins().unwrap();

    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(60_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(66_000.0),
                ),
            ],
        );
        model_builder.taxonomy(corporate()).unwrap();
        model_builder
            .add_metric_from_registry("fin.gross_margin", &registry)
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Check that gross_profit was derived correctly
    let q1_gross_profit = results
        .get(
            "gross_profit",
            &PeriodId::quarter(2025, 1).expect("valid period fixture"),
        )
        .unwrap();
    assert_eq!(q1_gross_profit, 40_000.0); // 100,000 - 60,000

    let q2_gross_profit = results
        .get(
            "gross_profit",
            &PeriodId::quarter(2025, 2).expect("valid period fixture"),
        )
        .unwrap();
    assert_eq!(q2_gross_profit, 44_000.0); // 110,000 - 66,000

    // Check that fin.gross_margin was calculated correctly
    let q1_gross_margin = results
        .get(
            "fin.gross_margin",
            &PeriodId::quarter(2025, 1).expect("valid period fixture"),
        )
        .unwrap();
    assert!((q1_gross_margin - 0.4).abs() < 0.0001); // 40,000 / 100,000 = 0.4

    let q2_gross_margin = results
        .get(
            "fin.gross_margin",
            &PeriodId::quarter(2025, 2).expect("valid period fixture"),
        )
        .unwrap();
    assert!((q2_gross_margin - 0.4).abs() < 0.0001); // 44,000 / 110,000 = 0.4
}

#[test]
fn test_add_metric_from_registry() {
    let mut registry = Registry::new();
    registry.load_builtins().unwrap();

    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(60_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(66_000.0),
                ),
            ],
        );
        model_builder.taxonomy(corporate()).unwrap();
        model_builder
            .add_metric_from_registry("fin.gross_margin", &registry)
            .unwrap();
        model_builder.build().unwrap()
    };

    // Revenue, cogs, the derived gross profit and the requested metric.
    assert!(model.has_node("revenue"));
    assert!(model.has_node("cogs"));
    assert!(model.has_node("gross_profit"));
    assert!(model.has_node("fin.gross_margin"));
    assert!(!model.has_node("operating_income")); // Not derivable: no opex
    assert!(!model.has_node("fin.operating_margin")); // Not added
}

#[test]
fn test_metric_definition_qualified_id() {
    let metric = MetricDefinition {
        id: "gross_margin".into(),
        name: "Gross Margin".into(),
        formula: "gross_profit / revenue".into(),
        description: None,
        category: None,
        unit_type: None,
        rollup: None,
        requires: vec![],
        tags: vec![],
        meta: IndexMap::new(),
    };

    assert_eq!(metric.qualified_id("fin"), "fin.gross_margin");
}

#[test]
fn test_metric_registry_serialization() {
    let json = r#"{
        "namespace": "test",
        "schema_version": 1,
        "metrics": [
            {
                "id": "test_metric",
                "name": "Test Metric",
                "formula": "a + b",
                "description": "A test metric",
                "category": "test",
                "unit_type": "ratio",
                "requires": ["a", "b"],
                "tags": ["test"]
            }
        ]
    }"#;

    let registry: MetricRegistry = serde_json::from_str(json).unwrap();
    assert_eq!(registry.namespace, "test");
    assert_eq!(u32::from(registry.schema_version), 1);
    assert_eq!(registry.metrics.len(), 1);

    let metric = &registry.metrics[0];
    assert_eq!(metric.id, "test_metric");
    assert_eq!(metric.name, "Test Metric");
    assert_eq!(metric.formula, "a + b");
    assert_eq!(metric.unit_type, Some(UnitType::Ratio));
}

#[test]
fn test_complete_pl_model_with_select_registry_metrics() {
    let mut registry = Registry::new();
    registry.load_builtins().unwrap();

    let model = {
        let mut model_builder = ModelBuilder::new("P&L Model");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_000_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_100_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(600_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(660_000.0),
                ),
            ],
        );
        model_builder.value(
            "opex",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(200_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(220_000.0),
                ),
            ],
        );
        model_builder.value(
            "depreciation",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(50_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(50_000.0),
                ),
            ],
        );
        model_builder.value(
            "amortization",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(10_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(10_000.0),
                ),
            ],
        );
        model_builder.taxonomy(corporate()).unwrap();
        model_builder
            .add_metric_from_registry("fin.gross_margin", &registry)
            .unwrap();
        model_builder
            .add_metric_from_registry("fin.operating_margin", &registry)
            .unwrap();
        model_builder
            .add_metric_from_registry("fin.ebitda_margin", &registry)
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Test Q1 calculations. Convention: opex excludes D&A, so
    // EBITDA = 1,000k − 600k − 200k = 200k and
    // operating income (EBIT) = EBITDA − 60k D&A = 140k.
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    assert_eq!(results.get("gross_profit", &q1).unwrap(), 400_000.0);
    // Reported OPEX of 200k includes the 60k of D&A, so operating income is
    // 400k − 200k and EBITDA adds the 60k back once.
    assert_eq!(results.get("operating_income", &q1).unwrap(), 200_000.0);
    assert_eq!(results.get("ebitda", &q1).unwrap(), 260_000.0);
    assert!((results.get("fin.gross_margin", &q1).unwrap() - 0.4).abs() < 0.0001);
    assert!((results.get("fin.operating_margin", &q1).unwrap() - 0.2).abs() < 0.0001);

    // Q2: operating income = 440k − 220k = 220k, EBITDA = 220k + 60k = 280k.
    let q2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    assert_eq!(results.get("gross_profit", &q2).unwrap(), 440_000.0);
    assert_eq!(results.get("operating_income", &q2).unwrap(), 220_000.0);
    assert_eq!(results.get("ebitda", &q2).unwrap(), 280_000.0);
    assert!((results.get("fin.gross_margin", &q2).unwrap() - 0.4).abs() < 0.0001);
    assert!(
        (results.get("fin.operating_margin", &q2).unwrap() - 220_000.0 / 1_100_000.0).abs()
            < 0.0001
    );
}

#[test]
fn test_inter_metric_dependencies_in_model() {
    // Test that metrics can reference other metrics
    let json = r#"{
        "namespace": "custom",
        "schema_version": 1,
        "metrics": [
            {
                "id": "gross_profit",
                "name": "Gross Profit",
                "formula": "revenue - cogs"
            },
            {
                "id": "gross_margin",
                "name": "Gross Margin",
                "formula": "gross_profit / revenue"
            },
            {
                "id": "ebitda",
                "name": "EBITDA",
                "formula": "gross_profit - opex"
            },
            {
                "id": "ebitda_margin",
                "name": "EBITDA Margin",
                "formula": "ebitda / revenue"
            }
        ]
    }"#;

    let mut registry = Registry::new();
    registry.load_from_json_str(json).unwrap();

    // Build a model and add only the top-level metrics
    // Dependencies should be automatically added
    let model = {
        let mut model_builder = ModelBuilder::new("Test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_000_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_100_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(600_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(660_000.0),
                ),
            ],
        );
        model_builder.value(
            "opex",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(200_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(220_000.0),
                ),
            ],
        );
        model_builder
            // Only add ebitda_margin - should automatically add gross_profit and ebitda
            .add_metric_from_registry("custom.ebitda_margin", &registry)
            .unwrap();
        model_builder.build().unwrap()
    };

    // Evaluate the model
    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Verify that all dependencies were added and calculated correctly
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    assert_eq!(results.get("custom.gross_profit", &q1).unwrap(), 400_000.0);
    assert_eq!(results.get("custom.ebitda", &q1).unwrap(), 200_000.0);
    assert!((results.get("custom.ebitda_margin", &q1).unwrap() - 0.2).abs() < 0.0001);

    let q2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    assert_eq!(results.get("custom.gross_profit", &q2).unwrap(), 440_000.0);
    assert_eq!(results.get("custom.ebitda", &q2).unwrap(), 220_000.0);
    assert!((results.get("custom.ebitda_margin", &q2).unwrap() - 0.2).abs() < 0.0001);
}

#[test]
fn test_deep_dependency_chain() {
    // Test a deep chain of metric dependencies
    let json = r#"{
        "namespace": "chain",
        "schema_version": 1,
        "metrics": [
            {
                "id": "level1",
                "name": "Level 1",
                "formula": "base * 2"
            },
            {
                "id": "level2",
                "name": "Level 2",
                "formula": "level1 + 10"
            },
            {
                "id": "level3",
                "name": "Level 3",
                "formula": "level2 * 1.5"
            },
            {
                "id": "level4",
                "name": "Level 4",
                "formula": "level3 / 2"
            }
        ]
    }"#;

    let mut registry = Registry::new();
    registry.load_from_json_str(json).unwrap();

    let model = {
        let mut model_builder = ModelBuilder::new("Test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value(
            "base",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100.0),
            )],
        );
        model_builder
            // Only add level4 - should automatically add all dependencies
            .add_metric_from_registry("chain.level4", &registry)
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    // base = 100
    // level1 = 100 * 2 = 200
    // level2 = 200 + 10 = 210
    // level3 = 210 * 1.5 = 315
    // level4 = 315 / 2 = 157.5
    assert_eq!(results.get("chain.level1", &q1).unwrap(), 200.0);
    assert_eq!(results.get("chain.level2", &q1).unwrap(), 210.0);
    assert_eq!(results.get("chain.level3", &q1).unwrap(), 315.0);
    assert_eq!(results.get("chain.level4", &q1).unwrap(), 157.5);
}

// --- Parity: add_available_metrics vs add_metric_from_registry ---

#[test]
fn parity_add_metric_matches_available_metrics_for_same_nodes() {
    // Provide enough leaf nodes for every registry metric to be available.
    let zero_periods = |v: f64| {
        [
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(v),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(v),
            ),
        ]
    };
    let base_model_fn = || {
        let mut model_builder = ModelBuilder::new("base");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(60_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(66_000.0),
                ),
            ],
        );
        model_builder.value("opex", &zero_periods(0.0));
        model_builder.value("interest_expense", &zero_periods(0.0));
        model_builder.value("tax_expense", &zero_periods(0.0));
        model_builder.value("depreciation", &zero_periods(0.0));
        model_builder.value("amortization", &zero_periods(0.0));
        model_builder.value("scheduled_cash_interest_due", &zero_periods(0.0));
        model_builder.value("scheduled_principal_due", &zero_periods(0.0));
        model_builder.value("cash_interest", &zero_periods(0.0));
        model_builder.value("capex", &zero_periods(0.0));
        model_builder.value("cash_taxes", &zero_periods(0.0));
        model_builder.value("free_cash_flow", &zero_periods(0.0));
        model_builder.value("funds_from_operations", &zero_periods(0.0));
        model_builder.value("total_assets", &zero_periods(2.0));
        model_builder.value("total_debt", &zero_periods(0.0));
        model_builder.value("cash", &zero_periods(0.0));
        model_builder.value("accounts_receivable", &zero_periods(0.0));
        model_builder.value("inventory", &zero_periods(0.0));
        model_builder.value("accounts_payable", &zero_periods(0.0));
        model_builder.value("total_equity", &zero_periods(1.0));
        model_builder.value("operating_tax", &zero_periods(0.0));
        model_builder.value("operating_invested_capital", &zero_periods(1.0));
        model_builder.value("current_liabilities", &zero_periods(1.0));
        model_builder
    };

    // Path 1: add_available_metrics() — adds every metric the model supports
    let model_bulk = {
        let mut model_builder_1 = base_model_fn();
        model_builder_1.taxonomy(corporate()).unwrap();
        model_builder_1.add_available_metrics(&Registry::with_builtins().unwrap());
        model_builder_1.build().unwrap()
    };

    // Path 2: add_metric_from_registry("fin.gross_margin") — adds just one specific metric
    let registry = Registry::with_builtins().unwrap();
    let model_select = {
        let mut model_builder_1 = base_model_fn();
        model_builder_1.taxonomy(corporate()).unwrap();
        model_builder_1
            .add_metric_from_registry("fin.gross_margin", &registry)
            .unwrap();
        model_builder_1.build().unwrap()
    };

    // Both paths produce the same metric node over the derived gross profit
    assert_eq!(
        model_bulk.get_node("fin.gross_margin"),
        model_select.get_node("fin.gross_margin")
    );
    assert!(model_select.has_node("gross_profit"));
    assert!(!model_select.has_node("fin.net_margin"));
    assert!(model_bulk.has_node("fin.net_margin"));

    // Both evaluate to the same fin.gross_margin value
    let mut eval = Evaluator::new();
    let r_bulk = eval.evaluate(&model_bulk).unwrap();
    let r_select = eval.evaluate(&model_select).unwrap();

    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let bulk_val = r_bulk.get("fin.gross_margin", &q1).unwrap();
    let select_val = r_select.get("fin.gross_margin", &q1).unwrap();

    assert!(
        (bulk_val - select_val).abs() < 1e-9,
        "add_available_metrics and add_metric_from_registry must produce the same gross margin: {} vs {}",
        bulk_val,
        select_val
    );
}

#[test]
fn registry_with_builtins_matches_new_then_load() {
    // Parity check between the convenience `Registry::with_builtins` and the
    // explicit two-step `Registry::new(); load_builtins()` pattern.
    let base_model_fn = || {
        let mut model_builder = ModelBuilder::new("base");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(60_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(66_000.0),
                ),
            ],
        );
        model_builder
    };

    // Path 1: Registry::with_builtins()
    let registry_a = Registry::with_builtins().unwrap();
    let model_a = {
        let mut model_builder_1 = base_model_fn();
        model_builder_1.taxonomy(corporate()).unwrap();
        model_builder_1
            .add_metric_from_registry("fin.gross_margin", &registry_a)
            .unwrap();
        model_builder_1.build().unwrap()
    };

    // Path 2: explicit registry then load_builtins
    let mut registry_b = Registry::new();
    registry_b.load_builtins().unwrap();
    let model_b = {
        let mut model_builder_1 = base_model_fn();
        model_builder_1.taxonomy(corporate()).unwrap();
        model_builder_1
            .add_metric_from_registry("fin.gross_margin", &registry_b)
            .unwrap();
        model_builder_1.build().unwrap()
    };

    let mut eval = Evaluator::new();
    let r_a = eval.evaluate(&model_a).unwrap();
    let r_b = eval.evaluate(&model_b).unwrap();

    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let v1 = r_a.get("fin.gross_margin", &q1).unwrap();
    let v2 = r_b.get("fin.gross_margin", &q1).unwrap();

    assert!(
        (v1 - v2).abs() < 1e-9,
        "Registry::with_builtins and Registry::new+load_builtins must be equivalent: {} vs {}",
        v1,
        v2
    );
}

#[test]
fn available_metrics_resolve_over_derived_taxonomy_items() {
    // A metric offered with the whole catalogue reads the derived
    // `gross_profit` item.
    let model = {
        let mut model_builder = ModelBuilder::new("namespace-qual-test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(200_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(220_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.value(
            "opex",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "interest_expense",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "tax_expense",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "depreciation",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "amortization",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "scheduled_cash_interest_due",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "scheduled_principal_due",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "total_assets",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(2.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(2.0),
                ),
            ],
        );
        model_builder.value(
            "total_debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "total_equity",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.0),
                ),
            ],
        );
        model_builder.value(
            "operating_tax",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
            ],
        );
        model_builder.value(
            "operating_invested_capital",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.0),
                ),
            ],
        );
        model_builder.value(
            "current_liabilities",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.0),
                ),
            ],
        );
        for extra in [
            "cash_interest",
            "capex",
            "cash_taxes",
            "free_cash_flow",
            "funds_from_operations",
            "cash",
            "accounts_receivable",
            "inventory",
            "accounts_payable",
        ] {
            model_builder.value(
                extra,
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(0.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(0.0),
                    ),
                ],
            );
        }
        model_builder.taxonomy(corporate()).unwrap();
        model_builder.add_available_metrics(&Registry::with_builtins().unwrap());
        model_builder.build().unwrap()
    };

    let mut eval = Evaluator::new();
    let results = eval.evaluate(&model).unwrap();

    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    // fin.gross_margin depends on gross_profit / revenue; both must resolve correctly
    let margin = results.get("fin.gross_margin", &q1).unwrap();
    assert!(
        (margin - 0.5).abs() < 1e-9,
        "gross_margin = gross_profit/revenue = 100k/200k = 0.5, got {}",
        margin
    );
}

/// The bundled leverage and coverage ratios use period-end gross debt,
/// complete trailing windows and positive denominators
/// (STATEMENTS-CONTRACTS-008). Quarterly EBITDA is 40 (revenue 100, costs
/// 60) unless `revenue` moves it.
#[test]
fn bundled_leverage_and_coverage_use_complete_windows_and_positive_denominators() {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::evaluator::CellStatus;

    let q = |quarter: u8| PeriodId::quarter(2025, quarter).expect("quarter");
    let series = |values: [f64; 4]| -> Vec<(PeriodId, f64)> {
        (1..=4_u8)
            .zip(values)
            .map(|(n, value)| (q(n), value))
            .collect()
    };
    // Replace an input the shared fixture already defines.
    let reset = |builder: &mut finstack_quant_statements::builder::ModelBuilder,
                 node: &str,
                 values: &[(PeriodId, f64)]| {
        builder.remove_node(node).expect("fixture node");
        builder.value_scalar(node, values);
        builder
            .rollup(node, finstack_quant_statements::types::RollupMethod::Sum)
            .expect("known node");
    };
    let evaluate =
        |revenue: [f64; 4],
         configure: &dyn Fn(&mut finstack_quant_statements::builder::ModelBuilder)| {
            let model = returns_model(revenue, configure);
            Evaluator::new().evaluate(&model).expect("evaluation")
        };
    let close = |actual: Option<f64>, expected: f64, what: &str| {
        let actual = actual.unwrap_or_else(|| panic!("{what} has no value"));
        assert!((actual - expected).abs() < 1e-12, "{what}: {actual}");
    };
    let unavailable = |results: &finstack_quant_statements::evaluator::StatementResult,
                       metric: &str,
                       quarter: u8| {
        let cell = results.get_cell(metric, &q(quarter)).expect("cell");
        assert_eq!(cell.status, CellStatus::Unavailable, "{metric} Q{quarter}");
    };

    // Scheduled principal of 5, 5, 5 and 25 falls due over the year.
    let results = evaluate([100.0; 4], &|builder| {
        reset(
            builder,
            "scheduled_principal_due",
            &series([5.0, 5.0, 5.0, 25.0]),
        );
    });
    // Balance ratios use each period's own close.
    close(
        results.get("fin.debt_to_equity", &q(2)),
        400.0 / 300.0,
        "D/E",
    );
    close(
        results.get("fin.debt_to_assets", &q(4)),
        400.0 / 1500.0,
        "D/A",
    );
    close(
        results.get("fin.equity_multiplier", &q(4)),
        1500.0 / 700.0,
        "multiplier",
    );
    // The trailing window is complete only in the fourth quarter:
    // EBITDA 160, interest 40, scheduled service 40 + 40.
    for metric in [
        "fin.debt_to_ebitda",
        "fin.interest_coverage",
        "fin.debt_service_coverage",
    ] {
        for quarter in 1..=3 {
            unavailable(&results, metric, quarter);
        }
    }
    close(
        results.get("fin.debt_to_ebitda", &q(4)),
        400.0 / 160.0,
        "D/EBITDA",
    );
    close(
        results.get("fin.interest_coverage", &q(4)),
        160.0 / 40.0,
        "ICR",
    );
    close(
        results.get("fin.debt_service_coverage", &q(4)),
        160.0 / 80.0,
        "DSCR",
    );

    // A gap inside the window leaves the trailing ratios unavailable.
    let gapped = evaluate([100.0; 4], &|builder| {
        reset(
            builder,
            "revenue",
            &[(q(1), 100.0), (q(3), 100.0), (q(4), 100.0)],
        );
    });
    unavailable(&gapped, "fin.debt_to_ebitda", 4);
    unavailable(&gapped, "fin.interest_coverage", 4);

    // Zero gross debt is a valid zero.
    let debt_free = evaluate([100.0; 4], &|builder| {
        reset(builder, "total_debt", &series([0.0; 4]));
    });
    close(debt_free.get("fin.debt_to_equity", &q(4)), 0.0, "zero D/E");
    close(
        debt_free.get("fin.debt_to_ebitda", &q(4)),
        0.0,
        "zero D/EBITDA",
    );

    // Negative EBITDA (-60 a quarter) gives signed coverage over positive
    // denominators, and no leverage multiple over a negative denominator.
    let losses = evaluate([0.0; 4], &|_| {});
    close(
        losses.get("fin.interest_coverage", &q(4)),
        -240.0 / 40.0,
        "signed ICR",
    );
    close(
        losses.get("fin.debt_service_coverage", &q(4)),
        -240.0 / 40.0,
        "signed DSCR",
    );
    unavailable(&losses, "fin.debt_to_ebitda", 4);

    // A zero denominator is unavailable, not a division error.
    let no_interest = evaluate([100.0; 4], &|builder| {
        reset(builder, "interest_expense", &series([0.0; 4]));
    });
    unavailable(&no_interest, "fin.interest_coverage", 4);

    // The bundled descriptions make no threshold claim.
    let registry = Registry::with_builtins().unwrap();
    for id in [
        "fin.debt_to_ebitda",
        "fin.interest_coverage",
        "fin.debt_service_coverage",
    ] {
        let description = registry
            .get(id)
            .unwrap()
            .definition
            .description
            .clone()
            .unwrap_or_default();
        for claim in [
            "3.0x",
            "1.5x",
            "1.25x",
            "generally considered",
            "typically required",
        ] {
            assert!(!description.contains(claim), "{id}: {claim}");
        }
    }
}

#[test]
fn bundled_credit_metrics_compute_and_roll_up_consistently() {
    use finstack_quant_core::dates::{PeriodId, PeriodKind};
    use finstack_quant_statements::evaluator::RollupSpec;
    use indexmap::IndexMap;

    // Quarterly model using `returns_model`:
    //   revenue = 100/q (400 LTM), cogs = 40/q (160 LTM), opex = 20/q,
    //   depreciation = 0, amortization = 0 -> ebitda = 40/q (160 LTM).
    //   total_debt = 400, cash = 50 -> net_debt = 350.
    //   cash_interest = 10/q (40 LTM), capex = 5/q (20 LTM), cash_taxes = 4/q (16 LTM),
    //   scheduled_cash_interest_due = 10/q, scheduled_principal_due = 0/q -> debt service = 40 LTM.
    //   free_cash_flow = 20/q (80 LTM), funds_from_operations = 25/q (100 LTM).
    //   accounts_receivable = 40, inventory = 20, accounts_payable = 16.
    let model = returns_model([100.0; 4], |_| {});
    let results = Evaluator::new().evaluate(&model).expect("evaluation");
    let q4 = PeriodId::quarter(2025, 4).expect("q4");
    let close = |actual: Option<f64>, expected: f64, label: &str| {
        let actual = actual.unwrap_or_else(|| panic!("missing {label}"));
        assert!(
            (actual - expected).abs() < 1e-10,
            "{label}: expected {expected}, got {actual}"
        );
    };

    close(results.get("fin.net_debt", &q4), 350.0, "net_debt");
    close(
        results.get("fin.net_debt_to_ebitda", &q4),
        350.0 / 160.0,
        "net_debt_to_ebitda",
    );
    close(
        results.get("fin.cash_interest_coverage", &q4),
        160.0 / 40.0,
        "cash_interest_coverage",
    );
    close(
        results.get("fin.ebitda_less_capex_coverage", &q4),
        (160.0 - 20.0) / 40.0,
        "ebitda_less_capex_coverage",
    );
    close(
        results.get("fin.fixed_charge_coverage", &q4),
        (160.0 - 20.0 - 16.0) / 40.0,
        "fixed_charge_coverage",
    );
    close(
        results.get("fin.fcf_to_debt", &q4),
        80.0 / 400.0,
        "fcf_to_debt",
    );
    close(
        results.get("fin.ffo_to_debt", &q4),
        100.0 / 400.0,
        "ffo_to_debt",
    );
    close(
        results.get("fin.fcf_conversion", &q4),
        80.0 / 160.0,
        "fcf_conversion",
    );
    let expected_dso = (40.0 / 400.0) * 365.0;
    let expected_dio = (20.0 / 160.0) * 365.0;
    let expected_dpo = (16.0 / 160.0) * 365.0;
    close(results.get("fin.dso", &q4), expected_dso, "dso");
    close(results.get("fin.dio", &q4), expected_dio, "dio");
    close(results.get("fin.dpo", &q4), expected_dpo, "dpo");
    close(
        results.get("fin.cash_conversion_cycle", &q4),
        expected_dso + expected_dio - expected_dpo,
        "cash_conversion_cycle",
    );

    // Annual rollup should preserve exact formulas and period-end net_debt.
    let annual = results
        .rollup(
            &model,
            &RollupSpec {
                frequency: PeriodKind::Annual,
                methods: IndexMap::new(),
            },
        )
        .expect("annual rollup");
    let fy25 = PeriodId::annual(2025).expect("fy25");
    close(annual.get("fin.net_debt", &fy25), 350.0, "annual net_debt");
    close(
        annual.get("fin.net_debt_to_ebitda", &fy25),
        350.0 / 160.0,
        "annual net_debt_to_ebitda",
    );
    close(
        annual.get("fin.fixed_charge_coverage", &fy25),
        (160.0 - 20.0 - 16.0) / 40.0,
        "annual fixed_charge_coverage",
    );
    close(
        annual.get("fin.cash_conversion_cycle", &fy25),
        expected_dso + expected_dio - expected_dpo,
        "annual ccc",
    );
}
