//! Plain-text statement check rendering.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::checks::{
    CheckCategory, CheckFinding, CheckOutcome, CheckReport, CheckResult, CheckSummary, Materiality,
    Severity,
};
use finstack_quant_statements::types::NodeId;
use finstack_quant_statements_analytics::analysis::render_check_report_text;

fn sample_report() -> CheckReport {
    let error_result = CheckResult {
        check_id: "balance_sheet_articulation".into(),
        check_name: "Balance Sheet Articulation".into(),
        category: CheckCategory::AccountingIdentity,
        outcome: CheckOutcome::Fail,
        evaluated: 1,
        findings: vec![CheckFinding {
            check_id: "balance_sheet_articulation".into(),
            severity: Severity::Error,
            message: "Balance sheet does not articulate: imbalance = 50.00".into(),
            period: Some(PeriodId::quarter(2025, 1).expect("valid period fixture")),
            materiality: Some(Materiality {
                absolute: 50.0,
                relative: Some(0.025),
                reference_value: 2000.0,
                reference_label: "total_assets".into(),
            }),
            nodes: vec![
                NodeId::new("total_assets"),
                NodeId::new("total_liabilities"),
            ],
            comparison: None,
            coverage: false,
        }],
        comparisons: Vec::new(),
    };

    let warning_result = CheckResult {
        check_id: "leverage_range".into(),
        check_name: "Leverage Range".into(),
        category: CheckCategory::CreditReasonableness,
        outcome: CheckOutcome::Pass,
        evaluated: 1,
        findings: vec![CheckFinding {
            check_id: "leverage_range".into(),
            severity: Severity::Warning,
            message: "Debt/EBITDA 7.00x in 2025Q2 outside Warning range".into(),
            period: Some(PeriodId::quarter(2025, 2).expect("valid period fixture")),
            materiality: None,
            nodes: vec![NodeId::new("debt"), NodeId::new("ebitda")],
            comparison: None,
            coverage: false,
        }],
        comparisons: Vec::new(),
    };

    let passing_result = CheckResult {
        check_id: "non_finite".into(),
        check_name: "Non-Finite Value".into(),
        category: CheckCategory::DataQuality,
        outcome: CheckOutcome::Pass,
        evaluated: 1,
        findings: vec![],
        comparisons: Vec::new(),
    };

    CheckReport {
        outcome: CheckOutcome::Fail,
        results: vec![error_result, warning_result, passing_result],
        summary: CheckSummary {
            total_checks: 3,
            passed: 2,
            failed: 1,
            incomplete: 0,
            unevaluated: 0,
            errors: 1,
            warnings: 1,
            infos: 0,
        },
    }
}

// Text renderer

#[test]
fn render_text_has_header_and_summary() {
    let text = render_check_report_text(&sample_report());
    assert!(text.contains("Check Report"));
    assert!(text.contains("3 checks"));
    assert!(text.contains("2 passed"));
    assert!(text.contains("1 failed"));
}

#[test]
fn render_text_has_error_section() {
    let text = render_check_report_text(&sample_report());
    assert!(text.contains("ERRORS"));
    assert!(text.contains("[ERROR]"));
    assert!(text.contains("balance_sheet_articulation"));
    assert!(text.contains("Materiality: 50.00"));
}

#[test]
fn render_text_has_warning_section() {
    let text = render_check_report_text(&sample_report());
    assert!(text.contains("WARNINGS"));
    assert!(text.contains("[WARN]"));
    assert!(text.contains("leverage_range"));
}

#[test]
fn render_text_omits_empty_info_section() {
    let text = render_check_report_text(&sample_report());
    assert!(!text.contains("── INFO ──"));
}

#[test]
fn render_text_shows_nodes() {
    let text = render_check_report_text(&sample_report());
    assert!(text.contains("total_assets"));
    assert!(text.contains("total_liabilities"));
}
