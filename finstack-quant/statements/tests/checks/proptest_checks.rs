//! Tests for the surrounding crate component and its documented behavior.
//!
#![allow(clippy::unwrap_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::builtins::{
    BalanceSheetArticulation, NonFiniteCheck, SignConventionCheck,
};
use finstack_quant_statements::checks::{Check, CheckContext, CheckResult};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;

fn q1() -> PeriodId {
    PeriodId::quarter(2025, 1).expect("valid period fixture")
}

fn declaration_order() -> impl Strategy<Value = [usize; 3]> {
    prop::sample::select(vec![
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ])
}

fn check_balance_sheet(observations: [f64; 3], order: [usize; 3], tolerance: f64) -> CheckResult {
    let mut builder = ModelBuilder::new("proptest");
    builder.periods("2025Q1..Q1", None).unwrap();
    let ids = ["total_assets", "total_liabilities", "total_equity"];
    for index in order {
        builder.value_scalar(ids[index], &[(q1(), observations[index])]);
    }
    let model = builder.build().unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    BalanceSheetArticulation {
        assets_nodes: vec![NodeId::new("total_assets")],
        liabilities_nodes: vec![NodeId::new("total_liabilities")],
        equity_nodes: vec![NodeId::new("total_equity")],
        tolerance: Some(tolerance),
    }
    .execute(&CheckContext::new(&model, &results))
    .unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_failure_persistence(
        WithSource("proptest-regressions")
    ))]

    // Assets, liabilities and equity are independently specified. Changing
    // node declaration order must preserve the signed residual at every scale.
    #[test]
    fn balance_sheet_always_passes_when_balanced(
        order in declaration_order(),
        rows in prop::sample::select(vec![
            [1., 0., 1.],
            [1., 1., 0.],
            [100., 60., 40.],
            [100., 150., -50.],
            [1234.5, 234.25, 1000.25],
            [999_999_999., 800_000_000., 199_999_999.],
        ]),
    ) {
        let result = check_balance_sheet(rows, order, 1e-6);
        prop_assert!(result.passed(), "Expected pass for {rows:?}");
        prop_assert_eq!(result.comparisons.len(), 1);
        prop_assert_eq!(result.comparisons[0].difference.value(), 0.0);
    }

    #[test]
    fn balance_sheet_always_fails_when_imbalanced(
        order in declaration_order(),
        (rows, gap) in prop::sample::select(vec![
            ([1., 0., 2.], -1.),
            ([100., 60., 39.], 1.),
            ([100., 150., -49.], -1.),
            ([999_999_999_999., 900_000_000_000., 100_000_999_998.], -999_999.),
        ]),
    ) {
        let result = check_balance_sheet(rows, order, 0.5);
        prop_assert!(!result.passed(), "Expected fail for gap={gap}");
        prop_assert_eq!(result.comparisons.len(), 1);
        prop_assert_eq!(result.comparisons[0].difference.value(), gap);
    }

    // Non-finite values
    #[test]
    fn non_finite_always_catches_nan(
        base_val in -1e12f64..1e12,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("proptest");
            model_builder.periods("2025Q1..Q1", None).unwrap();
            model_builder.value("good_node", &[(q1(), AmountOrScalar::scalar(base_val))]);
            model_builder.build().unwrap()
        };

        let mut ev = Evaluator::new();
        let mut results = ev.evaluate(&model).unwrap();

        // A raw invalid number in a value cell, as a foreign producer could
        // write it; a typed constructor would reject it.
        let mut bad = finstack_quant_statements::evaluator::ResultCell::scalar(0.0).unwrap();
        bad.value = Some(AmountOrScalar::scalar(f64::NAN));
        results.set_cell("bad_node", q1(), bad);

        let check = NonFiniteCheck { nodes: finstack_quant_statements::checks::builtins::NodeSelection::all() };
        let ctx = CheckContext::new(&model, &results);
        let result = check.execute(&ctx).unwrap();
        prop_assert!(!result.passed(), "NonFiniteCheck should catch NaN");
    }

    #[test]
    fn non_finite_always_catches_inf(
        base_val in -1e12f64..1e12,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("proptest");
            model_builder.periods("2025Q1..Q1", None).unwrap();
            model_builder.value("good_node", &[(q1(), AmountOrScalar::scalar(base_val))]);
            model_builder.build().unwrap()
        };

        let mut ev = Evaluator::new();
        let mut results = ev.evaluate(&model).unwrap();

        // A raw invalid number in a value cell, as a foreign producer could
        // write it; a typed constructor would reject it.
        let mut bad = finstack_quant_statements::evaluator::ResultCell::scalar(0.0).unwrap();
        bad.value = Some(AmountOrScalar::scalar(f64::INFINITY));
        results.set_cell("bad_node", q1(), bad);

        let check = NonFiniteCheck { nodes: finstack_quant_statements::checks::builtins::NodeSelection::all() };
        let ctx = CheckContext::new(&model, &results);
        let result = check.execute(&ctx).unwrap();
        prop_assert!(!result.passed(), "NonFiniteCheck should catch Inf");
    }

    #[test]
    fn non_finite_always_catches_neg_inf(
        base_val in -1e12f64..1e12,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("proptest");
            model_builder.periods("2025Q1..Q1", None).unwrap();
            model_builder.value("good_node", &[(q1(), AmountOrScalar::scalar(base_val))]);
            model_builder.build().unwrap()
        };

        let mut ev = Evaluator::new();
        let mut results = ev.evaluate(&model).unwrap();

        // A raw invalid number in a value cell, as a foreign producer could
        // write it; a typed constructor would reject it.
        let mut bad = finstack_quant_statements::evaluator::ResultCell::scalar(0.0).unwrap();
        bad.value = Some(AmountOrScalar::scalar(f64::NEG_INFINITY));
        results.set_cell("bad_node", q1(), bad);

        let check = NonFiniteCheck { nodes: finstack_quant_statements::checks::builtins::NodeSelection::all() };
        let ctx = CheckContext::new(&model, &results);
        let result = check.execute(&ctx).unwrap();
        prop_assert!(!result.passed(), "NonFiniteCheck should catch -Inf");
    }

    // Sign conventions
    #[test]
    fn sign_convention_passes_when_positive(
        v1 in 0.01f64..1e12,
        v2 in 0.01f64..1e12,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("proptest");
            model_builder.periods("2025Q1..Q1", None).unwrap();
            model_builder.value("revenue", &[(q1(), AmountOrScalar::scalar(v1))]);
            model_builder.value("other_income", &[(q1(), AmountOrScalar::scalar(v2))]);
            model_builder.build().unwrap()
        };

        let mut ev = Evaluator::new();
        let results = ev.evaluate(&model).unwrap();

        let check = SignConventionCheck {
            positive_nodes: vec![NodeId::new("revenue"), NodeId::new("other_income")],
            negative_nodes: vec![],
        };

        let ctx = CheckContext::new(&model, &results);
        let result = check.execute(&ctx).unwrap();
        prop_assert!(result.passed(), "Expected pass for v1={v1}, v2={v2}");
        prop_assert!(result.findings.is_empty(), "Expected no findings");
    }

    #[test]
    fn sign_convention_warns_when_negative(
        v in -1e12f64..-0.01,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("proptest");
            model_builder.periods("2025Q1..Q1", None).unwrap();
            model_builder.value("revenue", &[(q1(), AmountOrScalar::scalar(v))]);
            model_builder.build().unwrap()
        };

        let mut ev = Evaluator::new();
        let results = ev.evaluate(&model).unwrap();

        let check = SignConventionCheck {
            positive_nodes: vec![NodeId::new("revenue")],
            negative_nodes: vec![],
        };

        let ctx = CheckContext::new(&model, &results);
        let result = check.execute(&ctx).unwrap();
        prop_assert!(!result.findings.is_empty(), "Expected warnings for v={v}");
    }
}
