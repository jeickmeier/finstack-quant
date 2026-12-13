//! Standard taxonomy: derivations and metric availability resolved at build.
#![allow(clippy::expect_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::registry::Registry;
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::{ForecastSpec, NodeType, RollupMethod};

const INPUTS: [(&str, f64); 6] = [
    ("revenue", 100.0),
    ("cogs", 40.0),
    ("opex", 30.0),
    ("depreciation", 6.0),
    ("amortization", 4.0),
    ("total_debt", 200.0),
];

fn quarter(n: u8) -> PeriodId {
    PeriodId::quarter(2025, n).expect("valid quarter")
}

fn corporate() -> Taxonomy {
    Taxonomy::load("corporate").expect("bundled taxonomy")
}

/// A four-quarter builder holding `inputs` at the same value every quarter.
fn builder_with(inputs: &[(&str, f64)]) -> ModelBuilder {
    let mut builder = ModelBuilder::new("taxonomy");
    builder.periods("2025Q1..Q4", None).expect("valid periods");
    for (node, value) in inputs {
        let observations: Vec<_> = (1..=4).map(|n| (quarter(n), *value)).collect();
        builder.value_scalar(*node, &observations);
    }
    builder
}

/// Slice 1 exit evidence: revenue, costs and D&A give `ebitda` and
/// `fin.debt_to_ebitda` with no `fin.ebitda`, whatever the call order.
#[test]
fn derived_subtotals_feed_metrics_in_any_call_order() {
    let registry = Registry::with_builtins().expect("catalogue");
    for metric_first in [true, false] {
        let mut builder = ModelBuilder::new("order");
        if metric_first {
            builder
                .add_metric_from_registry("fin.debt_to_ebitda", &registry)
                .expect("metric");
            builder.taxonomy(corporate()).expect("taxonomy");
        }
        builder.periods("2025Q1..Q4", None).expect("valid periods");
        for (node, value) in INPUTS {
            let observations: Vec<_> = (1..=4).map(|n| (quarter(n), value)).collect();
            builder.value_scalar(node, &observations);
        }
        if !metric_first {
            builder.taxonomy(corporate()).expect("taxonomy");
            builder
                .add_metric_from_registry("fin.debt_to_ebitda", &registry)
                .expect("metric");
        }
        let model = builder.build().expect("model");

        assert!(!model.nodes.contains_key("fin.ebitda"));
        let ebitda = model.get_node("ebitda").expect("derived item");
        assert_eq!(ebitda.node_type, NodeType::Calculated);
        assert_eq!(
            ebitda.formula_text.as_deref(),
            Some("ebit + depreciation_amortization")
        );
        assert_eq!(ebitda.rollup, Some(RollupMethod::Sum));
        // A balance the caller defined takes its rollup from the taxonomy.
        assert_eq!(
            model.get_node("total_debt").and_then(|node| node.rollup),
            Some(RollupMethod::PeriodEnd)
        );

        let result = Evaluator::new().evaluate(&model).expect("evaluation");
        assert_eq!(result.get("gross_profit", &quarter(4)), Some(60.0));
        assert_eq!(result.get("ebitda", &quarter(4)), Some(40.0));
        assert_eq!(result.get("fin.debt_to_ebitda", &quarter(4)), Some(1.25));
    }
}

/// Slice 1 exit evidence: a metric requested by name with missing inputs
/// fails the build and names every one, through the derivations.
#[test]
fn a_named_metric_with_missing_inputs_fails_listing_all_of_them() {
    let registry = Registry::with_builtins().expect("catalogue");
    let mut builder = builder_with(&[("revenue", 100.0)]);
    builder.taxonomy(corporate()).expect("taxonomy");
    builder
        .add_metric_from_registry("fin.debt_to_ebitda", &registry)
        .expect("staging succeeds; build decides");
    builder
        .add_metric_from_registry("fin.net_debt_to_ebitda", &registry)
        .expect("staging succeeds; build decides");
    let error = builder.build().expect_err("missing inputs").to_string();
    for expected in [
        "metric 'fin.debt_to_ebitda' is missing 'total_debt', 'ebitda'",
        "derived as `ebit + depreciation_amortization` once the model defines cogs, opex, \
         depreciation, amortization",
        // The dependency imported with a metric is reported as well.
        "metric 'fin.net_debt' is missing 'total_debt', 'cash'",
        "metric 'fin.net_debt_to_ebitda' is missing 'ebitda'",
    ] {
        assert!(error.contains(expected), "{expected}\n{error}");
    }

    // Without a taxonomy the inputs are still all listed.
    let mut builder = builder_with(&[("revenue", 100.0)]);
    builder
        .add_metric_from_registry("fin.debt_to_ebitda", &registry)
        .expect("staging");
    let error = builder.build().expect_err("missing inputs").to_string();
    assert!(
        error.contains("metric 'fin.debt_to_ebitda' is missing 'total_debt', 'ebitda'"),
        "{error}"
    );
    assert!(!error.contains("derived as"), "{error}");
}

#[test]
fn available_metrics_are_the_ones_the_finished_model_supports() {
    let registry = Registry::with_builtins().expect("catalogue");
    let mut builder = ModelBuilder::new("available");
    // Offered before any node exists: the choice is made at build.
    builder.add_available_metrics(&registry);
    builder.taxonomy(corporate()).expect("taxonomy");
    builder.periods("2025Q1..Q4", None).expect("valid periods");
    for node in [
        "revenue",
        "cogs",
        "accounts_receivable",
        "inventory",
        "accounts_payable",
    ] {
        let observations: Vec<_> = (1..=4).map(|n| (quarter(n), 50.0)).collect();
        builder.value_scalar(node, &observations);
    }
    // The model's own node under a metric's id is kept.
    builder
        .compute("fin.cogs_as_pct_revenue", "cogs / revenue * 100")
        .expect("own definition");
    let model = builder.build().expect("model");

    for staged in [
        "fin.gross_margin",
        "fin.dso",
        "fin.dio",
        "fin.dpo",
        // Reads three other metrics, so it resolves on a later pass.
        "fin.cash_conversion_cycle",
    ] {
        assert!(model.nodes.contains_key(staged), "{staged}");
    }
    for left_out in ["fin.debt_to_ebitda", "fin.operating_margin", "fin.roe"] {
        assert!(!model.nodes.contains_key(left_out), "{left_out}");
    }
    assert_eq!(
        model
            .get_node("fin.cogs_as_pct_revenue")
            .and_then(|node| node.formula_text.as_deref()),
        Some("cogs / revenue * 100")
    );
    Evaluator::new().evaluate(&model).expect("evaluation");
}

#[test]
fn a_callers_node_wins_and_a_forecast_only_node_takes_the_derivation() {
    // The model's own EBITDA is the model's EBITDA.
    let mut inputs = INPUTS.to_vec();
    inputs.push(("ebitda", 55.0));
    let mut builder = builder_with(&inputs);
    builder.taxonomy(corporate()).expect("taxonomy");
    let model = builder.build().expect("model");
    let ebitda = model.get_node("ebitda").expect("own node");
    assert_eq!(ebitda.node_type, NodeType::Value);
    assert_eq!(ebitda.formula_text, None);
    assert_eq!(ebitda.rollup, Some(RollupMethod::Sum));
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    assert_eq!(result.get("ebitda", &quarter(1)), Some(55.0));

    // A forecast on an item the model does not otherwise define: the
    // derivation supplies the actuals that seed it.
    let mut builder = ModelBuilder::new("forecast");
    builder
        .periods("2025Q1..Q4", Some("2025Q2"))
        .expect("valid periods");
    for (node, value) in INPUTS {
        let observations: Vec<_> = (1..=4).map(|n| (quarter(n), value)).collect();
        builder.value_scalar(node, &observations);
    }
    builder.forecast("ebitda", ForecastSpec::growth(0.1));
    builder.taxonomy(corporate()).expect("taxonomy");
    let model = builder.build().expect("model");
    let ebitda = model.get_node("ebitda").expect("forecast node");
    assert_eq!(ebitda.node_type, NodeType::Mixed);
    assert_eq!(
        ebitda.formula_text.as_deref(),
        Some("ebit + depreciation_amortization")
    );
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    assert_eq!(result.get("ebitda", &quarter(2)), Some(40.0));
    let forecast = result.get("ebitda", &quarter(3)).expect("forecast");
    assert!((forecast - 44.0).abs() < 1e-9, "{forecast}");
}

#[test]
fn nothing_is_derived_without_a_taxonomy_or_from_an_invalid_one() {
    let model = builder_with(&[("revenue", 100.0), ("cogs", 40.0)])
        .build()
        .expect("model");
    assert_eq!(model.nodes.len(), 2);
    assert_eq!(model.get_node("revenue").and_then(|node| node.rollup), None);

    let mut invalid = corporate();
    invalid.items[0].derivation = Some("not_an_item + 1".to_string());
    let mut builder = builder_with(&[("revenue", 100.0)]);
    assert!(builder.taxonomy(invalid).is_err());
    assert_eq!(builder.build().expect("unchanged builder").nodes.len(), 1);
}
