//! Tests for the surrounding crate component and its documented behavior.
//!
#![allow(clippy::unwrap_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::Severity;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements_analytics::analysis::{
    CreditPolicy, ThreeStatementPolicy, credit_underwriting_checks, render_check_report_text,
    three_statement_checks,
};

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid period fixture")
}

fn s(v: f64) -> AmountOrScalar {
    AmountOrScalar::scalar(v)
}

fn policy() -> ThreeStatementPolicy {
    ThreeStatementPolicy {
        opening_cash: Some(opening(80.0)),
        opening_retained_earnings: Some(opening(180.0)),
        opening_dividends_payable: None,
        config: Default::default(),
    }
}

// Imbalanced model — intentional BS error + high leverage warning

#[test]
fn integration_imbalanced_model_catches_errors_and_warnings() {
    let model = {
        let mut model_builder = ModelBuilder::new("imbalanced_3stmt");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder
            // Balance sheet
            .value(
                "total_assets",
                &[
                    (q(1), s(1000.0)),
                    (q(2), s(1050.0)),
                    (q(3), s(1100.0)),
                    (q(4), s(1150.0)),
                ],
            );
        model_builder.value(
            "total_liabilities",
            &[
                (q(1), s(600.0)),
                (q(2), s(630.0)),
                (q(3), s(660.0)),
                (q(4), s(690.0)),
            ],
        );
        model_builder.value(
            "total_equity",
            &[
                (q(1), s(400.0)),
                (q(2), s(420.0)),
                (q(3), s(440.0)),
                (q(4), s(455.0)), // intentionally wrong — should be 460
            ],
        );
        model_builder.value(
            "cash",
            &[
                (q(1), s(100.0)),
                (q(2), s(120.0)),
                (q(3), s(135.0)),
                (q(4), s(150.0)),
            ],
        );
        model_builder.value(
            "retained_earnings",
            &[
                (q(1), s(200.0)),
                (q(2), s(220.0)),
                (q(3), s(240.0)),
                (q(4), s(255.0)),
            ],
        );
        model_builder
            // Income statement
            .value(
                "revenue",
                &[
                    (q(1), s(500.0)),
                    (q(2), s(525.0)),
                    (q(3), s(550.0)),
                    (q(4), s(575.0)),
                ],
            );
        model_builder.value(
            "net_income",
            &[
                (q(1), s(20.0)),
                (q(2), s(20.0)),
                (q(3), s(20.0)),
                (q(4), s(15.0)),
            ],
        );
        model_builder.value(
            "ebitda",
            &[
                (q(1), s(80.0)),
                (q(2), s(84.0)),
                (q(3), s(88.0)),
                (q(4), s(65.0)), // deliberately low for leverage warning
            ],
        );
        model_builder.value(
            "interest_expense",
            &[
                (q(1), s(30.0)),
                (q(2), s(30.0)),
                (q(3), s(30.0)),
                (q(4), s(30.0)),
            ],
        );
        model_builder
            // Cash flow
            .value(
                "net_change_in_cash",
                &[
                    (q(1), s(20.0)),
                    (q(2), s(20.0)),
                    (q(3), s(15.0)),
                    (q(4), s(15.0)),
                ],
            );
        model_builder
            // Debt
            .value(
                "total_debt",
                &[
                    (q(1), s(400.0)),
                    (q(2), s(420.0)),
                    (q(3), s(440.0)),
                    (q(4), s(2219.0)), // 7.0x TTM: 80+84+88+65 = 317, 317 * 7 = 2219
                ],
            );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let suite = three_statement_checks(&model, policy())
        .expect("valid suite")
        .merge(credit_underwriting_checks(&model, CreditPolicy::default()).expect("valid suite"))
        .expect("compatible suites");
    let report = suite.run(&model, &results).unwrap();

    // --- Errors ---
    assert!(report.has_errors(), "report should have errors");
    let errors = report.findings_by_severity(Severity::Error);
    assert!(
        !errors.is_empty(),
        "should have at least 1 error-level finding"
    );

    let bs_error = errors
        .iter()
        .find(|f| f.check_id == "balance_sheet_articulation")
        .expect("balance sheet articulation error expected");
    let mat = bs_error.materiality.as_ref().unwrap();
    assert!(
        (mat.absolute - 5.0).abs() < 0.1,
        "BS imbalance should be ~5.0, got {}",
        mat.absolute,
    );
    assert_eq!(bs_error.period, Some(q(4)), "BS error should be in Q4",);

    // --- Warnings ---
    assert!(report.has_warnings(), "report should have warnings");
    let warnings = report.findings_by_severity(Severity::Warning);
    assert!(
        !warnings.is_empty(),
        "should have at least 1 warning-level finding"
    );

    let leverage_warn = warnings
        .iter()
        .find(|f| f.check_id == "leverage_range")
        .expect("leverage range warning expected");
    assert_eq!(
        leverage_warn.period,
        Some(q(4)),
        "leverage warning should be in Q4",
    );
    assert!(
        leverage_warn.message.contains("2025Q4"),
        "leverage warning message should mention Q4 period",
    );

    // --- Renderer ---
    let text = render_check_report_text(&report);
    assert!(!text.is_empty(), "rendered text should not be empty");
    assert!(
        text.contains("ERRORS"),
        "rendered text should contain ERRORS section",
    );
    assert!(
        text.contains("WARNINGS"),
        "rendered text should contain WARNINGS section",
    );
}

// Balanced model — all checks pass

#[test]
fn integration_balanced_model_passes_all_checks() {
    let model = {
        let mut model_builder = ModelBuilder::new("balanced_3stmt");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder
            // Balance sheet — assets = liabilities + equity every period
            .value(
                "total_assets",
                &[
                    (q(1), s(1000.0)),
                    (q(2), s(1050.0)),
                    (q(3), s(1100.0)),
                    (q(4), s(1150.0)),
                ],
            );
        model_builder.value(
            "total_liabilities",
            &[
                (q(1), s(600.0)),
                (q(2), s(630.0)),
                (q(3), s(660.0)),
                (q(4), s(690.0)),
            ],
        );
        model_builder.value(
            "total_equity",
            &[
                (q(1), s(400.0)),
                (q(2), s(420.0)),
                (q(3), s(440.0)),
                (q(4), s(460.0)), // correctly balanced
            ],
        );
        model_builder.value(
            "cash",
            &[
                (q(1), s(100.0)),
                (q(2), s(120.0)),
                (q(3), s(135.0)),
                (q(4), s(150.0)),
            ],
        );
        model_builder
            // RE(t) = RE(t-1) + NI(t): 200+20=220, 220+20=240, 240+15=255
            .value(
                "retained_earnings",
                &[
                    (q(1), s(200.0)),
                    (q(2), s(220.0)),
                    (q(3), s(240.0)),
                    (q(4), s(255.0)),
                ],
            );
        model_builder
            // Income statement
            .value(
                "revenue",
                &[
                    (q(1), s(500.0)),
                    (q(2), s(525.0)),
                    (q(3), s(550.0)),
                    (q(4), s(575.0)),
                ],
            );
        model_builder.value(
            "net_income",
            &[
                (q(1), s(20.0)),
                (q(2), s(20.0)),
                (q(3), s(20.0)),
                (q(4), s(15.0)),
            ],
        );
        model_builder
            // EBITDA increasing — no trend warning
            .value(
                "ebitda",
                &[
                    (q(1), s(80.0)),
                    (q(2), s(84.0)),
                    (q(3), s(88.0)),
                    (q(4), s(92.0)),
                ],
            );
        model_builder.value(
            "interest_expense",
            &[
                (q(1), s(30.0)),
                (q(2), s(30.0)),
                (q(3), s(30.0)),
                (q(4), s(30.0)),
            ],
        );
        model_builder
            // Cash reconciles from the opening of 80: cash(t) = cash(t-1) + net_change_in_cash(t)
            .value(
                "net_change_in_cash",
                &[
                    (q(1), s(20.0)),
                    (q(2), s(20.0)),
                    (q(3), s(15.0)),
                    (q(4), s(15.0)),
                ],
            );
        model_builder
            // Debt decreasing — no trend warning; leverage stays within (0, 6)
            .value(
                "total_debt",
                &[
                    (q(1), s(400.0)),
                    (q(2), s(395.0)),
                    (q(3), s(390.0)),
                    (q(4), s(385.0)),
                ],
            );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let suite = three_statement_checks(&model, policy())
        .expect("valid suite")
        .merge(credit_underwriting_checks(&model, CreditPolicy::default()).expect("valid suite"))
        .expect("compatible suites");
    let report = suite.run(&model, &results).unwrap();

    assert!(
        !report.has_errors(),
        "balanced model should have no errors, got: {:?}",
        report.findings_by_severity(Severity::Error),
    );
    assert!(
        !report.has_warnings(),
        "balanced model should have no warnings, got: {:?}",
        report.findings_by_severity(Severity::Warning),
    );
    assert!(
        report.summary.total_checks > 0,
        "suite should have executed checks",
    );
    assert!(
        report.summary.passed > 0,
        "balanced model should have passing checks",
    );
}

fn opening(value: f64) -> finstack_quant_statements::checks::DatedOpening {
    finstack_quant_statements::checks::DatedOpening {
        date: time::macros::date!(2025 - 01 - 01),
        value: finstack_quant_statements::types::AmountOrScalar::scalar(value),
    }
}
