//! Property tests for valid formulas. Invalid syntax is covered in dsl_tests.

use finstack_quant_core::expr::BinOp;
use finstack_quant_statements::dsl::{StmtExpr, parse_formula};
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;

fn valid_identifier() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{0,15}".prop_filter("exclude reserved words", |s| {
        !matches!(s.as_str(), "if" | "and" | "or" | "not" | "nan" | "inf")
    })
}

fn simple_binary_expr() -> impl Strategy<Value = String> {
    (valid_identifier(), "[+\\-*/]", 0.0..1_000_000.0_f64)
        .prop_map(|(id, op, value)| format!("{id} {op} {value}"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_failure_persistence(
        WithSource("proptest-regressions")
    ))]

    #[test]
    fn parse_simple_formula_always_succeeds(
        identifier in valid_identifier(),
        value in 0.0..1_000_000.0_f64
    ) {
        let formula = format!("{identifier} + {value}");
        let parsed = parse_formula(&formula)?;
        prop_assert_eq!(
            parsed,
            StmtExpr::bin_op(BinOp::Add, StmtExpr::NodeRef(identifier.into()), StmtExpr::Literal(value))
        );
    }

    #[test]
    fn parse_deterministic(formula in simple_binary_expr()) {
        let first = parse_formula(&formula)?;
        let second = parse_formula(&formula)?;
        prop_assert_eq!(first, second);
    }

    #[test]
    fn operator_precedence_consistent(
        a in valid_identifier(),
        b in valid_identifier(),
        c in 0.0..1_000_000.0_f64
    ) {
        let parsed = parse_formula(&format!("{a} + {b} * {c}"))?;
        let product = StmtExpr::bin_op(BinOp::Mul, StmtExpr::NodeRef(b.into()), StmtExpr::Literal(c));
        let expected = StmtExpr::bin_op(BinOp::Add, StmtExpr::NodeRef(a.into()), product);
        prop_assert_eq!(parsed, expected);
    }

    #[test]
    fn parentheses_parsing_consistent(formula in simple_binary_expr()) {
        let plain = parse_formula(&formula)?;
        let grouped = parse_formula(&format!("({formula})"))?;
        prop_assert_eq!(plain, grouped);
    }
}
