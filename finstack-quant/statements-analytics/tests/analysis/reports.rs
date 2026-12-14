use crate::test_support::HandSetResult;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements_analytics::analysis::{PLSummaryReport, credit_assessment};

#[test]
fn pl_summary_renders_dash_for_missing_values() {
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let q2 = PeriodId::quarter(2025, 2).expect("valid period fixture");

    let mut results = StatementResult::new();
    // revenue only exists in Q1; Q2 is missing (not zero).
    results.set_scalar("revenue", q1, 1234.5).expect("finite");

    let report = PLSummaryReport::new(&results, vec!["revenue"], vec![q1, q2]);
    let output = report.to_string();

    assert!(
        output.contains("1234.50"),
        "present value renders: {output}"
    );
    assert!(
        output.contains('-'),
        "missing value renders as dash: {output}"
    );
    assert!(
        !output.contains("0.00"),
        "missing value must not render as 0.00: {output}"
    );
}

/// An evaluated two-quarter model whose `revenue` has no observation in
/// Q2: the result holds a cell there, without a value.
fn evaluated_with_a_gap() -> StatementResult {
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::evaluator::Evaluator;
    let mut builder = ModelBuilder::new("gap");
    builder.periods("2025Q1..Q2", None).expect("periods");
    builder.value_scalar(
        "revenue",
        &[(PeriodId::quarter(2025, 1).expect("quarter"), 1234.5)],
    );
    let model = builder.build().expect("model");
    Evaluator::new().evaluate(&model).expect("evaluates")
}

#[test]
fn pl_summary_renders_dash_for_a_cell_without_a_value() {
    let results = evaluated_with_a_gap();
    let q1 = PeriodId::quarter(2025, 1).expect("quarter");
    let q2 = PeriodId::quarter(2025, 2).expect("quarter");
    let report = PLSummaryReport::new(&results, vec!["revenue"], vec![q1, q2]);
    let output = report.to_string();
    assert!(output.contains("1234.50"), "{output}");
    assert!(!output.contains("NaN"), "{output}");
}

#[test]
fn credit_assessment_requires_period_membership_without_credit_nodes() {
    let results = evaluated_with_a_gap();
    let empty = StatementResult::new();
    for (results, period) in [
        (&results, PeriodId::quarter(2025, 3).expect("quarter")),
        (&results, PeriodId::annual(2025).expect("year")),
        (&empty, PeriodId::quarter(2025, 1).expect("quarter")),
    ] {
        let error = credit_assessment(results, period).expect_err("absent");
        assert!(
            error
                .to_string()
                .contains("not a period of the statement results")
        );
    }
}
