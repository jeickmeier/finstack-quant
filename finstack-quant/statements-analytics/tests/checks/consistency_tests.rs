//! Tests for the surrounding crate component and its documented behavior.
//!
#![allow(clippy::unwrap_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{Check, CheckContext, PeriodScope};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};
use finstack_quant_statements_analytics::analysis::{
    EffectiveTaxRateCheck, GrowthRateConsistency, WorkingCapitalConsistency,
};

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid period fixture")
}

fn s(v: f64) -> AmountOrScalar {
    AmountOrScalar::scalar(v)
}

// GrowthRateConsistency

#[test]
fn growth_within_bounds_passes() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q3", None).unwrap();
        model_builder.value(
            "revenue",
            &[(q(1), s(100.0)), (q(2), s(110.0)), (q(3), s(120.0))],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = GrowthRateConsistency {
        nodes: vec![NodeId::new("revenue")],
        max_period_growth_fraction: 0.50,
        max_decline_fraction: -0.30,
        scope: PeriodScope::AllPeriods,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

#[test]
fn growth_spike_flags_warning() {
    // Q2 = 200, Q1 = 100 → 100% growth, exceeds max_period_growth_fraction = 50%
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("revenue", &[(q(1), s(100.0)), (q(2), s(200.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = GrowthRateConsistency {
        nodes: vec![NodeId::new("revenue")],
        max_period_growth_fraction: 0.50,
        max_decline_fraction: -0.30,
        scope: PeriodScope::AllPeriods,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].period, Some(q(2)));
}

#[test]
fn sharp_decline_flags_warning() {
    // Q2 = 50, Q1 = 100 → -50% decline, exceeds max_decline_fraction = -30%
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("revenue", &[(q(1), s(100.0)), (q(2), s(50.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = GrowthRateConsistency {
        nodes: vec![NodeId::new("revenue")],
        max_period_growth_fraction: 0.50,
        max_decline_fraction: -0.30,
        scope: PeriodScope::AllPeriods,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
}

// EffectiveTaxRateCheck

#[test]
fn etr_within_range_passes() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("tax", &[(q(1), s(25.0)), (q(2), s(30.0))]);
        model_builder.value("pretax", &[(q(1), s(100.0)), (q(2), s(120.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = EffectiveTaxRateCheck {
        tax_expense_node: NodeId::new("tax"),
        pretax_income_node: NodeId::new("pretax"),
        expected_range: (0.15, 0.40),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

#[test]
fn etr_outside_range_flags_info() {
    // ETR = 5/100 = 5%, below 15% floor
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("tax", &[(q(1), s(5.0))]);
        model_builder.value("pretax", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = EffectiveTaxRateCheck {
        tax_expense_node: NodeId::new("tax"),
        pretax_income_node: NodeId::new("pretax"),
        expected_range: (0.15, 0.40),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
}

#[test]
fn etr_skips_negative_pretax() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("tax", &[(q(1), s(-10.0))]);
        model_builder.value("pretax", &[(q(1), s(-50.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = EffectiveTaxRateCheck {
        tax_expense_node: NodeId::new("tax"),
        pretax_income_node: NodeId::new("pretax"),
        expected_range: (0.15, 0.40),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

// WorkingCapitalConsistency

#[test]
fn wc_consistent_passes() {
    // NWC(Q1) = 200 - 100 = 100, NWC(Q2) = 220 - 110 = 110
    // ΔNWC = 110 - 100 = 10
    // Expected WC change on CFS = -10
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("wc_cf", &[(q(1), s(0.0)), (q(2), s(-10.0))]);
        model_builder.value("ar", &[(q(1), s(200.0)), (q(2), s(220.0))]);
        model_builder.value("ap", &[(q(1), s(100.0)), (q(2), s(110.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = WorkingCapitalConsistency {
        wc_change_cf_node: NodeId::new("wc_cf"),
        current_assets_nodes: vec![NodeId::new("ar")],
        current_liabilities_nodes: vec![NodeId::new("ap")],
        tolerance: None,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

#[test]
fn wc_mismatch_fails() {
    // NWC(Q1) = 200 - 100 = 100, NWC(Q2) = 220 - 110 = 110
    // Expected WC change on CFS = -10, but CFS shows 0 → diff = 10
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("wc_cf", &[(q(1), s(0.0)), (q(2), s(0.0))]);
        model_builder.value("ar", &[(q(1), s(200.0)), (q(2), s(220.0))]);
        model_builder.value("ap", &[(q(1), s(100.0)), (q(2), s(110.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = WorkingCapitalConsistency {
        wc_change_cf_node: NodeId::new("wc_cf"),
        current_assets_nodes: vec![NodeId::new("ar")],
        current_liabilities_nodes: vec![NodeId::new("ap")],
        tolerance: None,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.outcome,
        finstack_quant_statements::checks::CheckOutcome::Fail
    );
    let mat = result.findings[0].materiality.as_ref().unwrap();
    assert!((mat.absolute - 10.0).abs() < 0.01);
}

#[test]
fn wc_missing_balance_is_not_a_zero_balance() {
    let mut builder = ModelBuilder::new("test");
    builder.periods("2025Q1..Q2", None).unwrap();
    builder.value("wc_cf", &[(q(2), s(100.0))]);
    builder.value("ar", &[(q(1), s(100.0))]);
    builder.value("ap", &[(q(1), s(50.0)), (q(2), s(50.0))]);
    let model = builder.build().unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    let check = WorkingCapitalConsistency {
        wc_change_cf_node: NodeId::new("wc_cf"),
        current_assets_nodes: vec![NodeId::new("ar")],
        current_liabilities_nodes: vec![NodeId::new("ap")],
        tolerance: None,
    };
    let result = check.execute(&CheckContext::new(&model, &results)).unwrap();
    assert_eq!(
        result.outcome,
        finstack_quant_statements::checks::CheckOutcome::Incomplete
    );
    assert_eq!(result.findings[0].nodes[0].as_str(), "ar");
    assert_eq!(result.findings[0].period, Some(q(2)));
}
