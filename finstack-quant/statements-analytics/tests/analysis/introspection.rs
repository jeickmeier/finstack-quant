use crate::test_support::HandSetResult;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::wire::NonFiniteFields;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::{
    CellSource, DependencyGraph, Evaluator, StatementResult,
};
use finstack_quant_statements::types::{AmountOrScalar, NodeType};
use finstack_quant_statements_analytics::analysis::{
    DependencyTracer, DependencyTree, Explanation, ExplanationStep, explain_formula,
    render_tree_ascii, render_tree_detailed,
};

/// Keys of `value` that carry the `"nan"` sentinel string.
fn sentinel_keys(value: &serde_json::Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .expect("object")
        .iter()
        .filter(|(_, field)| field.as_str() == Some("nan"))
        .map(|(key, _)| key.clone())
        .collect();
    keys.sort_unstable();
    keys
}

/// `NON_FINITE_FIELDS` names exactly the NaN-carrying keys that
/// serialize as sentinel strings, for the explanation and its steps.
#[test]
fn non_finite_fields_match_the_serde_attributes() {
    let step = ExplanationStep {
        component: "revenue".into(),
        value: f64::NAN,
        operation: Some("+".into()),
    };
    let explanation = Explanation {
        node_id: "ebitda".into(),
        period_id: "2025Q1".parse().expect("period"),
        final_value: f64::NAN,
        node_type: NodeType::Calculated,
        source: None,
        forecast: None,
        formula_text: None,
        breakdown: vec![step.clone()],
    };
    let json = serde_json::to_value(&explanation).expect("serialize");
    assert_eq!(sentinel_keys(&json), Explanation::NON_FINITE_FIELDS);
    let json = serde_json::to_value(&step).expect("serialize");
    assert_eq!(sentinel_keys(&json), ExplanationStep::NON_FINITE_FIELDS);
}

#[test]
fn test_direct_dependencies() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid operation");
        model_builder_1.compute("a", "10").expect("valid operation");
        model_builder_1
            .compute("b", "a * 2")
            .expect("valid operation");
        model_builder_1
            .compute("c", "a + b")
            .expect("valid operation");
        model_builder_1.build().expect("valid operation")
    };

    let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
    let tracer = DependencyTracer::new(&model, &graph);

    let deps_a = tracer
        .direct_dependencies("a")
        .expect("should get dependencies");
    assert_eq!(deps_a.len(), 0);

    let deps_b = tracer
        .direct_dependencies("b")
        .expect("should get dependencies");
    assert_eq!(deps_b.len(), 1);
    assert!(deps_b.contains(&"a"));

    let deps_c = tracer
        .direct_dependencies("c")
        .expect("should get dependencies");
    assert_eq!(deps_c.len(), 2);
    assert!(deps_c.contains(&"a"));
    assert!(deps_c.contains(&"b"));
}

#[test]
fn test_all_dependencies() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid operation");
        model_builder_1.compute("a", "10").expect("valid operation");
        model_builder_1
            .compute("b", "a * 2")
            .expect("valid operation");
        model_builder_1
            .compute("c", "b + 5")
            .expect("valid operation");
        model_builder_1
            .compute("d", "c - a")
            .expect("valid operation");
        model_builder_1.build().expect("valid operation")
    };

    let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
    let tracer = DependencyTracer::new(&model, &graph);

    let deps = tracer
        .all_dependencies("d")
        .expect("should get all dependencies");
    assert_eq!(deps.len(), 3);
    assert!(deps.contains(&"a".to_string()));
    assert!(deps.contains(&"b".to_string()));
    assert!(deps.contains(&"c".to_string()));
}

#[test]
fn test_dependency_tree() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid operation");
        model_builder_1
            .compute("revenue", "100000")
            .expect("valid operation");
        model_builder_1
            .compute("cogs", "revenue * 0.4")
            .expect("valid operation");
        model_builder_1
            .compute("gross_profit", "revenue - cogs")
            .expect("valid operation");
        model_builder_1.build().expect("valid operation")
    };

    let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
    let tracer = DependencyTracer::new(&model, &graph);

    let tree = tracer
        .dependency_tree("gross_profit")
        .expect("should build dependency tree");
    assert_eq!(tree.node_id, "gross_profit");
    assert_eq!(tree.children.len(), 2);
    let grandchildren: Vec<&DependencyTree> = tree
        .children
        .iter()
        .flat_map(|child| &child.children)
        .collect();
    assert_eq!(grandchildren.len(), 1);
    assert!(grandchildren[0].children.is_empty());
}

#[test]
fn test_dependents() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid operation");
        model_builder_1.compute("a", "10").expect("valid operation");
        model_builder_1
            .compute("b", "a * 2")
            .expect("valid operation");
        model_builder_1
            .compute("c", "a + 5")
            .expect("valid operation");
        model_builder_1.build().expect("valid operation")
    };

    let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
    let tracer = DependencyTracer::new(&model, &graph);

    let dependents = tracer.dependents("a").expect("should get dependents");
    assert_eq!(dependents.len(), 2);
    assert!(dependents.contains(&"b"));
    assert!(dependents.contains(&"c"));

    let dependents_b = tracer.dependents("b").expect("should get dependents");
    assert_eq!(dependents_b.len(), 0);
}

#[test]
fn test_node_not_found() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid operation");
        model_builder_1.compute("a", "10").expect("valid operation");
        model_builder_1.build().expect("valid operation")
    };

    let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
    let tracer = DependencyTracer::new(&model, &graph);

    let result = tracer.direct_dependencies("nonexistent");
    assert!(result.is_err());
}

#[test]
fn test_render_tree_ascii() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1
            .compute("a", "10")
            .expect("test should succeed");
        model_builder_1
            .compute("b", "a * 2")
            .expect("test should succeed");
        model_builder_1
            .compute("c", "a + b")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };

    let graph = DependencyGraph::from_model(&model).expect("test should succeed");
    let tracer = DependencyTracer::new(&model, &graph);
    let tree = tracer.dependency_tree("c").expect("test should succeed");

    let ascii = render_tree_ascii(&tree);
    assert_eq!(
        ascii, "c (a + b)\n├── a (10)\n└── b (a * 2)\n    └── a (10)\n",
        "children carry connectors and grandchildren are indented"
    );
    assert_eq!(tracer.dependency_tree_text("c").expect("text"), ascii);
    assert_eq!(tree.children.len(), 2);
}

/// A deeper tree keeps a `│` rail under a non-last branch.
#[test]
fn test_render_tree_ascii_rails_under_open_branches() {
    let tree = DependencyTree {
        node_id: "root".into(),
        formula: None,
        children: vec![
            DependencyTree {
                node_id: "left".into(),
                formula: None,
                children: vec![DependencyTree {
                    node_id: "leaf".into(),
                    formula: None,
                    children: Vec::new(),
                }],
            },
            DependencyTree {
                node_id: "right".into(),
                formula: None,
                children: Vec::new(),
            },
        ],
    };
    assert_eq!(
        render_tree_ascii(&tree),
        "root\n├── left\n│   └── leaf\n└── right\n"
    );
    let json = serde_json::to_string(&tree).expect("serialize");
    let back: DependencyTree = serde_json::from_str(&json).expect("round trip");
    assert_eq!(back, tree);
}

#[test]
fn test_render_tree_detailed() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1
            .compute("revenue", "100000")
            .expect("test should succeed");
        model_builder_1
            .compute("cogs", "revenue * 0.4")
            .expect("test should succeed");
        model_builder_1
            .compute("gross_profit", "revenue - cogs")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).expect("test should succeed");

    let graph = DependencyGraph::from_model(&model).expect("test should succeed");
    let tracer = DependencyTracer::new(&model, &graph);
    let tree = tracer
        .dependency_tree("gross_profit")
        .expect("test should succeed");

    let detailed = render_tree_detailed(&tree, &results, &period);
    assert!(detailed.contains("gross_profit = 60000.00"));
    assert!(detailed.contains("revenue = 100000.00"));
    assert!(detailed.contains("cogs = 40000.00"));
}

#[test]
fn test_render_empty_tree() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1
            .compute("a", "10")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };

    let graph = DependencyGraph::from_model(&model).expect("test should succeed");
    let tracer = DependencyTracer::new(&model, &graph);
    let tree = tracer.dependency_tree("a").expect("test should succeed");

    let ascii = render_tree_ascii(&tree);
    assert!(ascii.contains("a"));
    assert_eq!(ascii.lines().count(), 1);
}

#[test]
fn test_explain_value_node() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1.value(
            "revenue",
            &[
                (period, AmountOrScalar::scalar(100_000.0)),
                (period2, AmountOrScalar::scalar(110_000.0)),
            ],
        );
        model_builder_1.build().expect("test should succeed")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).expect("test should succeed");

    let explanation =
        explain_formula(&model, &results, "revenue", &period).expect("test should succeed");

    assert_eq!(explanation.node_id, "revenue");
    assert_eq!(explanation.final_value, 100_000.0);
    assert!(matches!(explanation.node_type, NodeType::Value));
    assert!(explanation.formula_text.is_none());
    assert!(explanation.breakdown.is_empty());
    // The explanation says where the number came from.
    assert_eq!(explanation.source, Some(CellSource::Value));
    assert!(explanation.forecast.is_none());
    assert!(explanation.to_text().contains("Source: value"));
}

/// A forecast cell is explained by its source and forecast spec.
#[test]
fn test_explain_forecast_cell() {
    use finstack_quant_statements::types::{ForecastMethod, ForecastSpec};
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", Some("2025Q1"))
            .expect("test should succeed");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.forecast("revenue", ForecastSpec::growth(0.05));
        model_builder_1.build().expect("test should succeed")
    };
    let results = Evaluator::new()
        .evaluate(&model)
        .expect("test should succeed");

    let actual = explain_formula(&model, &results, "revenue", &period).expect("actual");
    assert_eq!(actual.source, Some(CellSource::Value));
    assert!(actual.forecast.is_none());

    let forecast = explain_formula(&model, &results, "revenue", &period2).expect("forecast");
    assert!((forecast.final_value - 105.0).abs() < 1e-9);
    assert_eq!(forecast.source, Some(CellSource::Forecast));
    let spec = forecast.forecast.as_ref().expect("forecast spec");
    assert_eq!(spec.method(), ForecastMethod::GrowthPct);
    assert_eq!(spec.params()["rate"], serde_json::json!(0.05));
    let text = forecast.to_text();
    assert!(text.contains("Source: forecast"), "{text}");
    assert!(
        text.contains("GrowthPct") && text.contains("rate=0.05"),
        "{text}"
    );

    let json = serde_json::to_value(&forecast).expect("serialize");
    assert_eq!(json["source"], serde_json::json!("forecast"));
    let back: Explanation = serde_json::from_value(json).expect("round trip");
    assert_eq!(back.forecast, forecast.forecast);
}

/// `cs.*` references are resolved from the result's capital-structure
/// cashflows and appear as steps.
#[test]
fn test_explain_includes_capital_structure_references() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_statements::capital_structure::{
        CapitalStructureCashflows, CashflowBreakdown,
    };

    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("test should succeed");
        model_builder_1.value_money("ebit", &[(period, Money::from((100_i64, Currency::USD)))]);
        // A capital reference names an instrument of the model.
        let mut loan =
            finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::example()
                .expect("term loan");
        loan.id = "TL".into();
        model_builder_1.add_debt(
            "TL",
            finstack_quant_statements::types::FinancialStatementInstrument::TermLoan(loan),
        );
        model_builder_1
            .compute("pretax", "ebit - cs.interest_expense.TL")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };

    let mut cashflows = CapitalStructureCashflows::new();
    cashflows.by_instrument.insert(
        "TL".into(),
        [(
            period,
            CashflowBreakdown {
                interest_expense_cash: Money::from((30_i64, Currency::USD)),
                ..CashflowBreakdown::with_currency(Currency::USD)
            },
        )]
        .into_iter()
        .collect(),
    );
    let mut results = StatementResult::default();
    results
        .set_series("ebit", [(period, 100.0)].into_iter().collect())
        .expect("finite fixture values");
    results
        .set_series("pretax", [(period, 70.0)].into_iter().collect())
        .expect("finite fixture values");
    results.cs_cashflows = Some(cashflows);

    let explanation = explain_formula(&model, &results, "pretax", &period).expect("explanation");
    // Hand-built results carry no cell source; the formula is explained.
    assert_eq!(explanation.source, None);
    let steps: Vec<(&str, f64, Option<&str>)> = explanation
        .breakdown
        .iter()
        .map(|step| {
            (
                step.component.as_str(),
                step.value,
                step.operation.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        steps,
        [
            ("ebit", 100.0, Some("+")),
            ("cs.interest_expense.TL", 30.0, Some("-"))
        ]
    );
}

/// A sum/difference formula yields a signed step per term that reconciles
/// to the value; any other formula lists components without an operation.
#[test]
fn test_explain_operations_reconcile_for_additive_formulas() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("test should succeed");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.value("cogs", &[(period, AmountOrScalar::scalar(40.0))]);
        model_builder_1.value("opex", &[(period, AmountOrScalar::scalar(25.0))]);
        model_builder_1.value("other", &[(period, AmountOrScalar::scalar(5.0))]);
        model_builder_1
            .compute("ebit", "revenue - (cogs + opex) + other")
            .expect("test should succeed");
        model_builder_1
            .compute("margin", "ebit / revenue")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };
    let results = Evaluator::new()
        .evaluate(&model)
        .expect("test should succeed");

    let ebit = explain_formula(&model, &results, "ebit", &period).expect("ebit");
    assert_eq!(ebit.source, Some(CellSource::Formula));
    let signed: Vec<(&str, &str)> = ebit
        .breakdown
        .iter()
        .map(|step| {
            (
                step.component.as_str(),
                step.operation.as_deref().expect("operation"),
            )
        })
        .collect();
    assert_eq!(
        signed,
        [
            ("revenue", "+"),
            ("cogs", "-"),
            ("opex", "-"),
            ("other", "+")
        ]
    );
    assert_eq!(
        ebit.breakdown
            .iter()
            .map(|step| step.value)
            .collect::<Vec<_>>(),
        [100.0, 40.0, 25.0, 5.0]
    );
    assert_eq!(ebit.final_value, 40.0);

    let margin = explain_formula(&model, &results, "margin", &period).expect("margin");
    assert_eq!(margin.breakdown.len(), 2);
    assert!(margin.breakdown.iter().all(|step| step.operation.is_none()));
}

#[test]
fn test_explain_calculated_node() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1.value(
            "revenue",
            &[
                (period, AmountOrScalar::scalar(100_000.0)),
                (period2, AmountOrScalar::scalar(110_000.0)),
            ],
        );
        model_builder_1
            .compute("cogs", "revenue * 0.4")
            .expect("test should succeed");
        model_builder_1
            .compute("gross_profit", "revenue - cogs")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).expect("test should succeed");

    let explanation =
        explain_formula(&model, &results, "gross_profit", &period).expect("test should succeed");

    assert_eq!(explanation.node_id, "gross_profit");
    assert_eq!(explanation.final_value, 60_000.0);
    assert!(matches!(explanation.node_type, NodeType::Calculated));
    assert_eq!(explanation.formula_text, Some("revenue - cogs".to_string()));
    assert_eq!(explanation.breakdown.len(), 2);
}

/// A `lag` node has no value at the first period; the explanation keeps
/// the NaN as the `"nan"` sentinel so its serde form round-trips.
#[test]
fn test_explain_non_finite_value_round_trips() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1.value(
            "revenue",
            &[
                (period, AmountOrScalar::scalar(100.0)),
                (period2, AmountOrScalar::scalar(110.0)),
            ],
        );
        model_builder_1
            .compute("lagged", "lag(revenue, 1)")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };
    let results = Evaluator::new()
        .evaluate(&model)
        .expect("test should succeed");
    let explanation =
        explain_formula(&model, &results, "lagged", &period).expect("test should succeed");
    assert!(explanation.final_value.is_nan());

    let json = serde_json::to_value(&explanation).expect("serialize");
    assert_eq!(json["final_value"], serde_json::json!("nan"));
    let back: Explanation = serde_json::from_value(json).expect("sentinel round-trips");
    assert!(back.final_value.is_nan());

    let step: ExplanationStep =
        serde_json::from_str(r#"{"component": "x", "value": "inf"}"#).expect("sentinel step");
    assert_eq!(step.value, f64::INFINITY);
}

#[test]
fn test_explain_to_text() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1.value(
            "revenue",
            &[
                (period, AmountOrScalar::scalar(100_000.0)),
                (period2, AmountOrScalar::scalar(110_000.0)),
            ],
        );
        model_builder_1
            .compute("cogs", "revenue * 0.4")
            .expect("test should succeed");
        model_builder_1.build().expect("test should succeed")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).expect("test should succeed");

    let explanation =
        explain_formula(&model, &results, "cogs", &period).expect("test should succeed");

    let detailed = explanation.to_text();
    assert!(detailed.contains("cogs [2025Q1]"));
    assert!(detailed.contains("Formula: revenue * 0.4"));
    assert!(detailed.contains("revenue = 100000.00"));
}

#[test]
fn test_explain_nonexistent_node() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        model_builder_1.value(
            "revenue",
            &[
                (period, AmountOrScalar::scalar(100_000.0)),
                (period2, AmountOrScalar::scalar(110_000.0)),
            ],
        );
        model_builder_1.build().expect("test should succeed")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).expect("test should succeed");

    let result = explain_formula(&model, &results, "nonexistent", &period);

    assert!(result.is_err());
}

/// A `lag(x, 1)` input is listed as `lag(x, 1)` with x's value one period
/// back, not x's value in the explained period.
///
/// `cash = coalesce(lag(cash, 1), 10) + flow` with flow 1, 2:
/// Q1 = 10 + 1 = 11 and Q2 = 11 + 2 = 13, so the Q2 lag input is 11.
/// Q1 has no earlier period, so it lists no lag input.
#[test]
fn test_explain_lag_input_reads_the_lagged_period() {
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let q2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut builder = ModelBuilder::new("lag");
        builder
            .periods("2025Q1..Q2", None)
            .expect("test should succeed");
        builder.value(
            "flow",
            &[
                (q1, AmountOrScalar::scalar(1.0)),
                (q2, AmountOrScalar::scalar(2.0)),
            ],
        );
        builder
            .compute("cash", "coalesce(lag(cash, 1), 10.0) + flow")
            .expect("test should succeed");
        builder.build().expect("test should succeed")
    };
    let results = Evaluator::new()
        .evaluate(&model)
        .expect("test should succeed");

    let steps = |period: &PeriodId| -> Vec<(String, f64)> {
        explain_formula(&model, &results, "cash", period)
            .expect("test should succeed")
            .breakdown
            .into_iter()
            .map(|step| (step.component, step.value))
            .collect()
    };
    assert_eq!(
        steps(&q2),
        vec![
            ("lag(cash, 1)".to_string(), 11.0),
            ("flow".to_string(), 2.0)
        ]
    );
    assert_eq!(steps(&q1), vec![("flow".to_string(), 1.0)]);
}
