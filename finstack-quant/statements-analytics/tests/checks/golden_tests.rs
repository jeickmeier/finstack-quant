//! Tests for the surrounding crate component and its documented behavior.
//!
#![allow(clippy::unwrap_used)]

use std::path::Path;

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements_analytics::analysis::{
    CreditPolicy, ThreeStatementPolicy, credit_underwriting_checks, three_statement_checks,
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
        config: Default::default(),
    }
}

/// Build a deterministic 3-statement model (4 quarters, one intentional BS
/// imbalance in Q4) and run the combined three-statement + credit-underwriting
/// suites.
fn build_and_check_model() -> finstack_quant_statements::checks::CheckReport {
    let model = {
        let mut model_builder = ModelBuilder::new("golden_3stmt");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder
            // Balance sheet — Q4 equity is 455, not 460 → intentional imbalance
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
                (q(4), s(65.0)),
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
    suite.run(&model, &results).unwrap()
}

#[test]
fn golden_three_statement_report() {
    let report = build_and_check_model();
    let actual_json = serde_json::to_string_pretty(&report).unwrap();

    let golden_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/checks/golden/three_statement_report.json");

    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(&golden_path, &actual_json).unwrap();
        return;
    }

    let expected = std::fs::read_to_string(&golden_path).unwrap_or_else(|e| {
        panic!(
            "Golden file not found at {}: {}. Run with UPDATE_GOLDEN=1 to create it.",
            golden_path.display(),
            e,
        )
    });
    assert_eq!(
        actual_json.trim(),
        expected.trim(),
        "Golden snapshot mismatch. Run with UPDATE_GOLDEN=1 to update.",
    );
}

fn opening(value: f64) -> finstack_quant_statements::checks::DatedOpening {
    finstack_quant_statements::checks::DatedOpening {
        date: time::macros::date!(2025 - 01 - 01),
        value: finstack_quant_statements::types::AmountOrScalar::scalar(value),
    }
}
