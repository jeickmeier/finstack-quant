//! The pre-built check suites read standard taxonomy items from the model.
//!
#![allow(clippy::unwrap_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{CheckOutcome, CheckReport, CheckResult, Severity};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec};
use finstack_quant_statements_analytics::analysis::{
    CreditPolicy, ThreeStatementPolicy, credit_underwriting_checks, lbo_model_checks,
    three_statement_checks,
};

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid period fixture")
}

fn s(v: f64) -> AmountOrScalar {
    AmountOrScalar::scalar(v)
}

fn opening(value: f64) -> finstack_quant_statements::checks::DatedOpening {
    finstack_quant_statements::checks::DatedOpening {
        date: time::macros::date!(2025 - 01 - 01),
        value: AmountOrScalar::scalar(value),
    }
}

fn policy() -> ThreeStatementPolicy {
    ThreeStatementPolicy {
        opening_cash: Some(opening(80.0)),
        opening_retained_earnings: Some(opening(180.0)),
        opening_dividends_payable: None,
        config: Default::default(),
    }
}

/// Two quarters of the named items, each a `(Q1, Q2)` pair.
fn model(items: &[(&str, f64, f64)]) -> FinancialModelSpec {
    let mut builder = ModelBuilder::new("test");
    builder.periods("2025Q1..Q2", None).unwrap();
    for (item, q1, q2) in items {
        builder.value(*item, &[(q(1), s(*q1)), (q(2), s(*q2))]);
    }
    builder.build().unwrap()
}

/// A balance sheet and the two roll-forwards, all tying out.
const CORE: &[(&str, f64, f64)] = &[
    ("total_assets", 1000.0, 1100.0),
    ("total_liabilities", 600.0, 650.0),
    ("total_equity", 400.0, 450.0),
    ("cash", 100.0, 120.0),
    ("net_change_in_cash", 20.0, 20.0),
    ("retained_earnings", 230.0, 280.0),
    ("net_income", 50.0, 50.0),
];

fn run_three_statement(model: &FinancialModelSpec, policy: ThreeStatementPolicy) -> CheckReport {
    let results = Evaluator::new().evaluate(model).unwrap();
    three_statement_checks(model, policy)
        .expect("valid suite")
        .run(model, &results)
        .unwrap()
}

fn result<'a>(report: &'a CheckReport, id: &str) -> &'a CheckResult {
    report
        .results
        .iter()
        .find(|result| result.check_id == id)
        .unwrap_or_else(|| panic!("no check '{id}' in the report"))
}

/// The ids a skipped check names as missing.
fn missing(report: &CheckReport, id: &str) -> Vec<String> {
    let result = result(report, id);
    assert_eq!(result.outcome, CheckOutcome::Unevaluated, "{id}");
    assert_eq!(result.findings.len(), 1, "{id}");
    assert_eq!(result.findings[0].severity, Severity::Info, "{id}");
    assert!(!result.findings[0].coverage, "{id}");
    result.findings[0]
        .nodes
        .iter()
        .map(|node| node.as_str().to_string())
        .collect()
}

const THREE_STATEMENT_IDS: [&str; 12] = [
    "balance_sheet_articulation",
    "retained_earnings_reconciliation",
    "cash_reconciliation",
    "depreciation_reconciliation",
    "capex_reconciliation",
    "dividend_reconciliation",
    "interest_expense_reconciliation",
    "working_capital_consistency",
    "effective_tax_rate",
    "growth_rate_consistency",
    "non_finite",
    "missing_value",
];

#[test]
fn every_three_statement_check_is_listed_whatever_the_model_has() {
    for model in [model(&[("headcount", 10.0, 11.0)]), model(CORE)] {
        let suite = three_statement_checks(&model, policy()).expect("valid suite");
        assert_eq!(suite.check_ids(), THREE_STATEMENT_IDS);
    }
}

#[test]
fn a_mapped_core_model_passes_with_no_node_argument() {
    let report = run_three_statement(&model(CORE), policy());
    for id in [
        "balance_sheet_articulation",
        "retained_earnings_reconciliation",
        "cash_reconciliation",
    ] {
        assert_eq!(result(&report, id).outcome, CheckOutcome::Pass, "{id}");
    }
    // The optional checks are reported as skipped, and do not hold the
    // suite back.
    assert_eq!(report.outcome, CheckOutcome::Pass);
    assert_eq!(
        missing(&report, "depreciation_reconciliation"),
        ["ppe", "depreciation", "ppe_additions"]
    );
    assert_eq!(
        missing(&report, "dividend_reconciliation"),
        ["dividends", "dividends_declared"]
    );
    assert_eq!(
        missing(&report, "effective_tax_rate"),
        ["tax_expense", "ebt"]
    );
    assert_eq!(
        missing(&report, "working_capital_consistency"),
        [
            "change_in_working_capital",
            "accounts_receivable",
            "accounts_payable"
        ]
    );
    assert_eq!(missing(&report, "capex_reconciliation"), ["capex"]);
    assert_eq!(
        missing(&report, "interest_expense_reconciliation"),
        ["interest_expense"]
    );
}

#[test]
fn cash_dividends_do_not_substitute_for_declared_dividends() {
    let mut items = CORE.to_vec();
    items[5] = ("retained_earnings", 220.0, 260.0);
    items.push(("dividends", 0.0, 0.0));
    let report = run_three_statement(&model(&items), policy());
    let check = result(&report, "retained_earnings_reconciliation");
    assert_eq!(check.outcome, CheckOutcome::Incomplete);
    assert_eq!(report.outcome, CheckOutcome::Incomplete);
    assert_eq!(check.findings[0].nodes[0].as_str(), "dividends_declared");

    items.push(("dividends_declared", 10.0, 10.0));
    let report = run_three_statement(&model(&items), policy());
    assert_eq!(
        result(&report, "retained_earnings_reconciliation").outcome,
        CheckOutcome::Pass
    );
}

#[test]
fn a_skipped_check_says_why_when_no_item_is_missing() {
    let mut items = CORE.to_vec();
    items.push(("capex", 10.0, 10.0));
    items.push(("interest_expense", 5.0, 5.0));
    let report = run_three_statement(&model(&items), ThreeStatementPolicy::default());

    for (id, reason) in [
        ("capex_reconciliation", "neither 'ppe_additions' nor"),
        ("interest_expense_reconciliation", "no capital structure"),
    ] {
        assert!(missing(&report, id).is_empty(), "{id}");
        let message = &result(&report, id).findings[0].message;
        assert!(message.contains(reason), "{id}: {message}");
    }
    // The two roll-forwards are core: without a dated opening the suite is
    // incomplete, and the finding says which opening is missing.
    for (id, reason) in [
        ("cash_reconciliation", "no opening_cash"),
        (
            "retained_earnings_reconciliation",
            "no opening_retained_earnings",
        ),
    ] {
        let skipped = result(&report, id);
        assert_eq!(skipped.outcome, CheckOutcome::Incomplete, "{id}");
        let message = &skipped.findings[0].message;
        assert!(message.contains(reason), "{id}: {message}");
    }
    assert_eq!(report.outcome, CheckOutcome::Incomplete);
}

#[test]
fn the_reconciliations_run_once_their_items_exist() {
    let mut items = CORE.to_vec();
    items.extend([
        ("capex", 30.0, 30.0),
        ("ppe_additions", 25.0, 25.0),
        ("intangible_additions", 5.0, 5.0),
        ("dividends", 0.0, 0.0),
        ("dividends_declared", 0.0, 0.0),
        ("tax_expense", 15.0, 15.0),
        ("ebt", 65.0, 65.0),
        ("accounts_receivable", 80.0, 90.0),
        ("inventory", 40.0, 45.0),
        ("accounts_payable", 50.0, 55.0),
        // Receivables and inventory up 15, payables up 5: a build of 10.
        ("change_in_working_capital", 0.0, -10.0),
    ]);
    let report = run_three_statement(&model(&items), policy());
    for id in [
        "capex_reconciliation",
        "dividend_reconciliation",
        "effective_tax_rate",
        "working_capital_consistency",
    ] {
        assert_eq!(result(&report, id).outcome, CheckOutcome::Pass, "{id}");
    }
}

/// Retained earnings fall by the dividend declared, not the cash paid, and
/// PP&E rises by its own additions, not by capex that includes intangibles.
#[test]
fn the_roll_forwards_read_the_declared_dividend_and_the_ppe_additions() {
    let mut items = CORE.to_vec();
    // Opening 180: plus 50 of income, less 10 declared, each period.
    items[5] = ("retained_earnings", 220.0, 260.0);
    items.extend([
        ("dividends_declared", 10.0, 10.0),
        ("dividends", 0.0, 10.0),
        // PP&E 100 to 110: additions of 20 less depreciation of 10.
        ("ppe", 100.0, 110.0),
        ("depreciation", 10.0, 10.0),
        ("ppe_additions", 20.0, 20.0),
        ("intangible_additions", 5.0, 5.0),
        ("capex", 25.0, 25.0),
    ]);
    let report = run_three_statement(&model(&items), policy());
    for id in [
        "retained_earnings_reconciliation",
        "depreciation_reconciliation",
        "capex_reconciliation",
    ] {
        assert_eq!(result(&report, id).outcome, CheckOutcome::Pass, "{id}");
    }
}

#[test]
fn a_broken_identity_still_fails() {
    let mut items = CORE.to_vec();
    items[2] = ("total_equity", 400.0, 445.0);
    let report = run_three_statement(&model(&items), policy());
    assert_eq!(
        result(&report, "balance_sheet_articulation").outcome,
        CheckOutcome::Fail
    );
    assert_eq!(report.outcome, CheckOutcome::Fail);
}

const CREDIT_IDS: [&str; 7] = [
    "credit_inputs_non_finite",
    "leverage_range",
    "coverage_floor",
    "fcf_sign",
    "liquidity_runway",
    "trend_ebitda",
    "trend_total_debt",
];

#[test]
fn every_credit_check_is_listed_and_skips_name_their_items() {
    let model = model(&[("total_debt", 400.0, 390.0), ("ebitda", 80.0, 84.0)]);
    let suite = credit_underwriting_checks(&model, CreditPolicy::default()).expect("valid suite");
    assert_eq!(suite.check_ids(), CREDIT_IDS);

    let results = Evaluator::new().evaluate(&model).unwrap();
    let report = suite.run(&model, &results).unwrap();
    // Coverage is a core credit check: without it the suite is incomplete.
    let coverage = result(&report, "coverage_floor");
    assert_eq!(coverage.outcome, CheckOutcome::Incomplete);
    assert!(coverage.findings[0].coverage);
    assert_eq!(coverage.findings[0].nodes[0].as_str(), "interest_expense");
    assert_eq!(report.outcome, CheckOutcome::Incomplete);
    assert_eq!(missing(&report, "fcf_sign"), ["free_cash_flow"]);
    assert_eq!(missing(&report, "liquidity_runway"), ["cash", "cash_burn"]);
    assert_ne!(
        result(&report, "leverage_range").outcome,
        CheckOutcome::Unevaluated
    );
}

#[test]
fn bundled_interest_coverage_uses_aligned_trailing_earnings_and_interest() {
    let mut builder = ModelBuilder::new("ttm-coverage");
    builder.periods("2025Q1..Q4", None).unwrap();
    builder.value(
        "ebitda",
        &[
            (q(1), s(5.0)),
            (q(2), s(5.0)),
            (q(3), s(5.0)),
            (q(4), s(80.0)),
        ],
    );
    builder.value(
        "interest_expense",
        &[
            (q(1), s(40.0)),
            (q(2), s(40.0)),
            (q(3), s(40.0)),
            (q(4), s(40.0)),
        ],
    );
    let model = builder.build().unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    let report = credit_underwriting_checks(&model, CreditPolicy::default())
        .unwrap()
        .run(&model, &results)
        .unwrap();
    let coverage = result(&report, "coverage_floor");
    assert_eq!(coverage.outcome, CheckOutcome::Fail);
    assert_eq!(coverage.findings.len(), 1);
    let finding = &coverage.findings[0];
    assert_eq!(finding.period, Some(q(4)));
    assert_eq!(finding.severity, Severity::Error);
    // The trailing ratio is 95 / 160; Q4 alone would pass at 2x.
    assert_eq!(finding.materiality.as_ref().unwrap().absolute, 0.59375);
}

#[test]
fn lbo_suite_merges_both() {
    let model = model(CORE);
    let suite = lbo_model_checks(&model, policy(), CreditPolicy::default()).expect("valid suite");
    let ids = suite.check_ids();
    assert_eq!(ids.len(), 19);
    assert_eq!(ids[..12], THREE_STATEMENT_IDS);
    assert_eq!(ids[12..], CREDIT_IDS);
}
