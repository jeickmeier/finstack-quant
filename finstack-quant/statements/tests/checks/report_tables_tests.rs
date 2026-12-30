//! Columnar table exports of [`CheckReport`].

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::builtins::BalanceSheetArticulation;
use finstack_quant_statements::checks::{CheckReport, CheckSuite};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};

const CHECK_ID: &str = "balance_sheet_articulation";

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid period")
}

fn usd(value: f64) -> AmountOrScalar {
    AmountOrScalar::amount(value, Currency::USD).expect("money")
}

fn run(suite: CheckSuite) -> CheckReport {
    let mut builder = ModelBuilder::new("report_tables");
    builder.periods("2025Q1..Q2", None).expect("periods");
    builder.value("total_assets", &[(q(1), usd(1000.0)), (q(2), usd(1100.0))]);
    builder.value(
        "total_liabilities",
        &[(q(1), usd(600.0)), (q(2), usd(700.0))],
    );
    // Q1 is out of balance by 100; Q2 balances.
    builder.value("total_equity", &[(q(1), usd(300.0)), (q(2), usd(400.0))]);
    let model = builder.build().expect("model");
    Evaluator::new()
        .with_checks(suite)
        .evaluate(&model)
        .expect("evaluate")
        .check_report
        .expect("report")
}

fn imbalanced_report() -> CheckReport {
    run(CheckSuite::builder("inline")
        .add_check(BalanceSheetArticulation {
            assets_nodes: vec![NodeId::new("total_assets")],
            liabilities_nodes: vec![NodeId::new("total_liabilities")],
            equity_nodes: vec![NodeId::new("total_equity")],
            tolerance: None,
        })
        .build()
        .expect("suite"))
}

fn names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

fn texts<'a>(table: &'a TableEnvelope, name: &str) -> &'a [Option<String>] {
    match &table.column(name).expect("column").data {
        TableColumnData::NullableString(values) => values,
        other => panic!("{name} is not NullableString: {other:?}"),
    }
}

fn nums<'a>(table: &'a TableEnvelope, name: &str) -> &'a [Option<f64>] {
    match &table.column(name).expect("column").data {
        TableColumnData::NullableFloat64(values) => values,
        other => panic!("{name} is not NullableFloat64: {other:?}"),
    }
}

fn ints<'a>(table: &'a TableEnvelope, name: &str) -> &'a [Option<i64>] {
    match &table.column(name).expect("column").data {
        TableColumnData::NullableInt64(values) => values,
        other => panic!("{name} is not NullableInt64: {other:?}"),
    }
}

fn some(value: &str) -> Option<String> {
    Some(value.to_owned())
}

#[test]
fn to_table_summarises_each_check() {
    let report = imbalanced_report();
    let table = report.to_table().expect("summary table");

    assert_eq!(
        names(&table),
        [
            "check_id",
            "check_name",
            "category",
            "outcome",
            "evaluated",
            "finding_count"
        ]
    );
    assert_eq!(table.get_row_count(), 1);
    assert!(table.get_columns().iter().all(|c| c.len() == 1));
    let result = &report.results[0];
    assert_eq!(texts(&table, "check_id"), [some(CHECK_ID)]);
    assert_eq!(
        texts(&table, "check_name"),
        [Some(result.check_name.clone())]
    );
    assert_eq!(texts(&table, "category"), [some("accounting_identity")]);
    assert_eq!(texts(&table, "outcome"), [some("fail")]);
    assert_eq!(ints(&table, "evaluated"), [Some(2)]);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(ints(&table, "finding_count"), [Some(1)]);
}

#[test]
fn to_findings_table_flattens_findings_with_materiality_and_comparison() {
    let report = imbalanced_report();
    let findings: Vec<_> = report.findings().collect();
    let table = report.to_findings_table().expect("findings table");

    assert_eq!(
        names(&table),
        [
            "check_id",
            "check_name",
            "category",
            "severity",
            "message",
            "period",
            "nodes",
            "materiality_absolute",
            "materiality_relative",
            "materiality_reference_value",
            "materiality_reference_label",
            "comparison_actual",
            "comparison_expected",
            "comparison_tolerance",
            "comparison_currency",
        ]
    );
    assert_eq!(table.get_row_count(), findings.len());
    assert_eq!(findings.len(), 1);

    let row = findings
        .iter()
        .position(|f| f.period == Some(q(1)))
        .expect("Q1 finding");
    let finding = findings[row];
    assert_eq!(texts(&table, "check_id")[row], some(CHECK_ID));
    assert_eq!(texts(&table, "severity")[row], some("error"));
    assert_eq!(texts(&table, "message")[row], Some(finding.message.clone()));
    assert_eq!(texts(&table, "period")[row], some("2025Q1"));
    assert_eq!(
        texts(&table, "nodes")[row],
        Some(
            finding
                .nodes
                .iter()
                .map(|n| n.as_str())
                .collect::<Vec<_>>()
                .join(",")
        )
    );

    let materiality = finding.materiality.as_ref().expect("materiality");
    // Q1 assets of USD 1,000 exceed liabilities and equity by USD 100.
    assert_eq!(materiality.relative, Some(0.1));
    assert_eq!(materiality.reference_value, 1000.0);
    assert_eq!(materiality.reference_label, "total_assets");
    assert_eq!(
        nums(&table, "materiality_absolute")[row],
        Some(materiality.absolute)
    );
    assert!((materiality.absolute - 100.0).abs() < 1e-9);
    assert_eq!(
        nums(&table, "materiality_relative")[row],
        materiality.relative
    );
    assert_eq!(
        nums(&table, "materiality_reference_value")[row],
        Some(materiality.reference_value)
    );
    assert_eq!(
        texts(&table, "materiality_reference_label")[row],
        Some(materiality.reference_label.clone())
    );

    let comparison = finding.comparison.as_ref().expect("comparison");
    assert_eq!(comparison.actual.value(), 1000.0);
    assert_eq!(comparison.expected.value(), 900.0);
    assert_eq!(comparison.tolerance.value(), 0.0);
    assert_eq!(
        nums(&table, "comparison_actual")[row],
        Some(comparison.actual.value())
    );
    assert_eq!(
        nums(&table, "comparison_expected")[row],
        Some(comparison.expected.value())
    );
    assert_eq!(
        nums(&table, "comparison_tolerance")[row],
        Some(comparison.tolerance.value())
    );
    assert_eq!(texts(&table, "comparison_currency")[row], some("USD"));
}

#[test]
fn to_comparisons_table_includes_passing_and_failing_periods() {
    let report = imbalanced_report();
    let table = report.to_comparisons_table().expect("comparisons table");
    let comparisons = &report.results[0].comparisons;

    assert_eq!(
        names(&table),
        [
            "check_id",
            "check_name",
            "category",
            "identity",
            "period",
            "actual",
            "expected",
            "difference",
            "tolerance",
            "currency",
            "within_tolerance",
        ]
    );
    assert_eq!(table.get_row_count(), comparisons.len());
    assert_eq!(comparisons.len(), 2);
    assert_eq!(texts(&table, "period"), [some("2025Q1"), some("2025Q2")]);
    assert!(texts(&table, "currency").iter().all(|c| c == &some("USD")));
    assert!(
        texts(&table, "category")
            .iter()
            .all(|c| c == &some("accounting_identity"))
    );
    for (i, comparison) in comparisons.iter().enumerate() {
        assert_eq!(
            texts(&table, "identity")[i],
            Some(comparison.identity.clone())
        );
        assert_eq!(nums(&table, "actual")[i], Some(comparison.actual.value()));
        assert_eq!(
            nums(&table, "expected")[i],
            Some(comparison.expected.value())
        );
        assert_eq!(
            nums(&table, "difference")[i],
            Some(comparison.difference.value())
        );
        assert_eq!(
            nums(&table, "tolerance")[i],
            Some(comparison.tolerance.value())
        );
    }
    assert_eq!(nums(&table, "actual"), [Some(1000.0), Some(1100.0)]);
    assert_eq!(nums(&table, "expected"), [Some(900.0), Some(1100.0)]);
    assert_eq!(nums(&table, "difference"), [Some(100.0), Some(0.0)]);
    assert_eq!(nums(&table, "tolerance"), [Some(0.0), Some(0.0)]);
    let TableColumnData::NullableBoolean(within) =
        &table.column("within_tolerance").expect("within").data
    else {
        panic!("within_tolerance must be NullableBoolean");
    };
    assert_eq!(within, &[Some(false), Some(true)]);
}

#[test]
fn empty_report_tables_keep_their_schemas() {
    let report = run(CheckSuite::builder("empty").build().expect("suite"));
    assert!(report.results.is_empty());

    for (table, columns) in [
        (report.to_table().expect("summary"), 6),
        (report.to_findings_table().expect("findings"), 15),
        (report.to_comparisons_table().expect("comparisons"), 11),
    ] {
        assert_eq!(table.get_row_count(), 0);
        assert_eq!(table.get_columns().len(), columns);
        assert_eq!(texts(&table, "check_id").len(), 0);
    }
}
