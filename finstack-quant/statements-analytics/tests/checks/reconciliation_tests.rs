//! Tests for the surrounding crate component and its documented behavior.
//!
#![allow(clippy::unwrap_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{Check, CheckContext, DatedOpening, Severity};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};
use finstack_quant_statements_analytics::analysis::{
    CapexReconciliation, DepreciationReconciliation, DividendReconciliation, DividendsPayable,
    InterestExpenseReconciliation,
};

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid period fixture")
}

fn s(v: f64) -> AmountOrScalar {
    AmountOrScalar::scalar(v)
}

// DepreciationReconciliation

#[test]
fn depreciation_reconciles_passes() {
    // PPE(t) = PPE(t-1) + Capex - D&A - Disposals
    // Q1: 1000 (seed)
    // Q2: 1000 + 200 - 50 - 10 = 1140
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("ppe", &[(q(1), s(1000.0)), (q(2), s(1140.0))]);
        model_builder.value("capex", &[(q(1), s(0.0)), (q(2), s(200.0))]);
        model_builder.value("da", &[(q(1), s(0.0)), (q(2), s(50.0))]);
        model_builder.value("disposals", &[(q(1), s(0.0)), (q(2), s(10.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = DepreciationReconciliation {
        depreciation_expense_node: NodeId::new("da"),
        ppe_node: NodeId::new("ppe"),
        capex_node: NodeId::new("capex"),
        disposals_node: Some(NodeId::new("disposals")),
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

#[test]
fn depreciation_mismatch_fails() {
    // Q2 actual PPE = 1200, expected = 1000 + 200 - 50 = 1150 → diff = 50
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("ppe", &[(q(1), s(1000.0)), (q(2), s(1200.0))]);
        model_builder.value("capex", &[(q(1), s(0.0)), (q(2), s(200.0))]);
        model_builder.value("da", &[(q(1), s(0.0)), (q(2), s(50.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = DepreciationReconciliation {
        depreciation_expense_node: NodeId::new("da"),
        ppe_node: NodeId::new("ppe"),
        capex_node: NodeId::new("capex"),
        disposals_node: None,
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
    let f = &result.findings[0];
    assert_eq!(f.period, Some(q(2)));
    assert_eq!(f.severity, Severity::Error);
    let mat = f.materiality.as_ref().unwrap();
    assert!((mat.absolute - 50.0).abs() < 0.01);
}

// InterestExpenseReconciliation

#[test]
fn reconciliation_requires_fractional_tolerance_key() {
    let mut wire = serde_json::json!({
        "interest_expense_node": "interest",
        "debt_balance_nodes": [],
        "tolerance_fraction": 0.05
    });
    let check: InterestExpenseReconciliation = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(check.tolerance_fraction, Some(0.05));
    wire["tolerance_pct"] = 5.into();
    assert!(serde_json::from_value::<InterestExpenseReconciliation>(wire).is_err());
}

#[test]
fn interest_cs_matches_passes() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("interest", &[(q(1), s(25.0)), (q(2), s(30.0))]);
        model_builder.value("cs_interest", &[(q(1), s(25.0)), (q(2), s(30.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = InterestExpenseReconciliation {
        interest_expense_node: NodeId::new("interest"),
        debt_balance_nodes: vec![],
        cs_interest_node: Some(NodeId::new("cs_interest")),
        tolerance_fraction: None,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

#[test]
fn interest_cs_mismatch_fails_with_zero_default_tolerance() {
    // The 1% difference must not pass on an implicit 5% tolerance.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("interest", &[(q(1), s(101.0))]);
        model_builder.value("cs_interest", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = InterestExpenseReconciliation {
        interest_expense_node: NodeId::new("interest"),
        debt_balance_nodes: vec![],
        cs_interest_node: Some(NodeId::new("cs_interest")),
        tolerance_fraction: None,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].period, Some(q(1)));
    assert_eq!(result.findings[0].severity, Severity::Error);
}

#[test]
fn interest_implied_rate_reasonable_passes() {
    // Debt = 1000, rate = 0.05, implied interest = 50, IS interest = 50
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("interest", &[(q(1), s(50.0))]);
        model_builder.value("debt", &[(q(1), s(1000.0))]);
        model_builder.value("rate", &[(q(1), s(0.05))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = InterestExpenseReconciliation {
        interest_expense_node: NodeId::new("interest"),
        debt_balance_nodes: vec![(NodeId::new("debt"), Some(NodeId::new("rate")))],
        cs_interest_node: None,
        tolerance_fraction: None,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

/// Implied interest must use the AVERAGE balance
/// `(B_{t-1} + B_t) / 2`, not the end-of-period balance. This test
/// constructs a period where the debt balance grew from 800 to 1200;
/// average is 1000; at a 5 % rate implied interest = 50. The interest
/// expense reported as 50 must pass — it would fail under an EOP
/// convention (which would expect 60 = 1200 × 0.05, a 20 % miss).
#[test]
fn interest_implied_rate_uses_average_balance() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("interest", &[(q(1), s(40.0)), (q(2), s(50.0))]);
        model_builder.value("debt", &[(q(1), s(800.0)), (q(2), s(1200.0))]);
        model_builder.value("rate", &[(q(1), s(0.05)), (q(2), s(0.05))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = InterestExpenseReconciliation {
        interest_expense_node: NodeId::new("interest"),
        debt_balance_nodes: vec![(NodeId::new("debt"), Some(NodeId::new("rate")))],
        cs_interest_node: None,
        tolerance_fraction: None,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    // Q2: avg balance = (800 + 1200) / 2 = 1000; implied = 1000 × 0.05
    // = 50; actual = 50 → no finding. Under the old EOP convention
    // implied would have been 1200 × 0.05 = 60, a 20 % gap that would
    // have flagged.
    let q2_findings: Vec<_> = result
        .findings
        .iter()
        .filter(|f| f.period == Some(q(2)))
        .collect();
    assert!(
        q2_findings.is_empty(),
        "Q2 should pass with average balance convention but got findings: {q2_findings:?}"
    );
}

// CapexReconciliation

#[test]
fn capex_reconciles_passes() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("capex_cf", &[(q(1), s(100.0)), (q(2), s(150.0))]);
        model_builder.value("ppe_add", &[(q(1), s(80.0)), (q(2), s(120.0))]);
        model_builder.value("intangible_add", &[(q(1), s(20.0)), (q(2), s(30.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CapexReconciliation {
        capex_cf_node: NodeId::new("capex_cf"),
        ppe_additions_node: Some(NodeId::new("ppe_add")),
        intangible_additions_node: Some(NodeId::new("intangible_add")),
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

#[test]
fn capex_mismatch_fails() {
    // CF capex = 100, but PPE add = 60, intangible add = 20 → expected = 80, diff = 20
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("capex_cf", &[(q(1), s(100.0))]);
        model_builder.value("ppe_add", &[(q(1), s(60.0))]);
        model_builder.value("intangible_add", &[(q(1), s(20.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CapexReconciliation {
        capex_cf_node: NodeId::new("capex_cf"),
        ppe_additions_node: Some(NodeId::new("ppe_add")),
        intangible_additions_node: Some(NodeId::new("intangible_add")),
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Error);
    let mat = result.findings[0].materiality.as_ref().unwrap();
    assert!((mat.absolute - 20.0).abs() < 0.01);
}

#[test]
fn capex_no_components_passes_trivially() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("capex_cf", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CapexReconciliation {
        capex_cf_node: NodeId::new("capex_cf"),
        ppe_additions_node: None,
        intangible_additions_node: None,
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    // With no component nodes there is nothing to reconcile: the check is
    // unevaluated, which is not a pass.
    assert_eq!(
        result.outcome,
        finstack_quant_statements::checks::CheckOutcome::Unevaluated
    );
    assert!(result.findings.is_empty());
}

// DividendReconciliation

#[test]
fn dividends_reconcile_passes() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("div_cf", &[(q(1), s(10.0)), (q(2), s(12.0))]);
        model_builder.value("div_eq", &[(q(1), s(10.0)), (q(2), s(12.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = DividendReconciliation {
        dividends_cf_node: NodeId::new("div_cf"),
        dividends_equity_node: NodeId::new("div_eq"),
        dividends_payable: None,
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

#[test]
fn dividends_mismatch_fails() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("div_cf", &[(q(1), s(15.0))]);
        model_builder.value("div_eq", &[(q(1), s(10.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = DividendReconciliation {
        dividends_cf_node: NodeId::new("div_cf"),
        dividends_equity_node: NodeId::new("div_eq"),
        dividends_payable: None,
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Error);
    assert!(!result.passed());
    let mat = result.findings[0].materiality.as_ref().unwrap();
    assert_eq!(mat.absolute, 5.0);
}

/// Cash paid is declared dividends plus opening payable less closing
/// payable: 5 + 30 - 12 = 23 in Q1, then 12 + 10 - 0 = 22 in Q2.
fn payable_model(paid_q2: f64) -> finstack_quant_statements::types::FinancialModelSpec {
    let mut model_builder = ModelBuilder::new("test");
    model_builder.periods("2025Q1..Q2", None).unwrap();
    model_builder.value("div_cf", &[(q(1), s(23.0)), (q(2), s(paid_q2))]);
    model_builder.value("div_eq", &[(q(1), s(30.0)), (q(2), s(10.0))]);
    model_builder.value("div_payable", &[(q(1), s(12.0)), (q(2), s(0.0))]);
    model_builder.build().unwrap()
}

fn payable_check(opening: Option<f64>) -> DividendReconciliation {
    DividendReconciliation {
        dividends_cf_node: NodeId::new("div_cf"),
        dividends_equity_node: NodeId::new("div_eq"),
        dividends_payable: Some(DividendsPayable {
            node: NodeId::new("div_payable"),
            opening: opening.map(|value| DatedOpening {
                date: finstack_quant_core::dates::Date::from_calendar_date(
                    2025,
                    time::Month::January,
                    1,
                )
                .unwrap(),
                value: s(value),
            }),
        }),
        tolerance: None,
        sign_convention: Default::default(),
    }
}

#[test]
fn dividends_payable_bridges_declaration_and_payment() {
    let model = payable_model(22.0);
    let results = Evaluator::new().evaluate(&model).unwrap();
    let ctx = CheckContext::new(&model, &results);

    let result = payable_check(Some(5.0)).execute(&ctx).unwrap();
    assert!(result.passed(), "{:?}", result.findings);
    assert!(result.findings.is_empty());
    assert_eq!(result.comparisons.len(), 2);
}

#[test]
fn dividends_payable_mismatch_fails_and_missing_opening_is_incomplete() {
    let model = payable_model(10.0);
    let results = Evaluator::new().evaluate(&model).unwrap();
    let ctx = CheckContext::new(&model, &results);

    // Q2 paid 10 against an expected 22.
    let result = payable_check(Some(5.0)).execute(&ctx).unwrap();
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Error);
    assert_eq!(result.findings[0].period, Some(q(2)));
    assert_eq!(
        result.findings[0].materiality.as_ref().unwrap().absolute,
        12.0
    );

    // Without the opening payable, Q1 is not compared.
    let result = payable_check(None).execute(&ctx).unwrap();
    assert!(
        result
            .findings
            .iter()
            .any(|f| f.coverage && f.period == Some(q(1)))
    );
    assert_eq!(result.comparisons.len(), 1);
}

#[test]
fn dividends_nan_operand_warns_and_skips() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("div_cf", &[(q(1), s(15.0))]);
        model_builder.value("div_eq", &[(q(1), s(10.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let mut results = ev.evaluate(&model).unwrap();
    results.set_cell(
        "div_eq",
        q(1),
        finstack_quant_statements::evaluator::ResultCell::unavailable(
            finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
        ),
    );

    let check = DividendReconciliation {
        dividends_cf_node: NodeId::new("div_cf"),
        dividends_equity_node: NodeId::new("div_eq"),
        dividends_payable: None,
        tolerance: None,
        sign_convention: Default::default(),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(
        result
            .findings
            .iter()
            .any(|f| f.coverage && f.message.contains("no value")),
        "a NaN dividend value must warn and skip, not silently pass: {:?}",
        result.findings
    );
    assert!(
        result.findings.iter().all(|f| f.materiality.is_none()),
        "the poisoned period must be skipped, not judged: {:?}",
        result.findings
    );
}
