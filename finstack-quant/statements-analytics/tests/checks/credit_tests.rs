//! Tests for the surrounding crate component and its documented behavior.
//!
#![allow(clippy::unwrap_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{Check, CheckContext, Severity};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};
use finstack_quant_statements_analytics::analysis::{
    CoverageFloorCheck, FcfSignCheck, LeverageRangeCheck, LiquidityRunwayCheck, TrendCheck,
    TrendDirection,
};

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid period fixture")
}

fn y() -> PeriodId {
    PeriodId::annual(2025).expect("valid annual period")
}

fn s(v: f64) -> AmountOrScalar {
    AmountOrScalar::scalar(v)
}

// LeverageRangeCheck

#[test]
fn leverage_within_range_passes() {
    // Annual window size 1: Debt/TTM EBITDA = 500/200 = 2.5x
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value("debt", &[(y(), s(500.0))]);
        model_builder.value("ebitda", &[(y(), s(200.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LeverageRangeCheck {
        debt_node: NodeId::new("debt"),
        ebitda_node: NodeId::new("ebitda"),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 10.0),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

/// A configured input with no value leaves the check incomplete: it names
/// the gap and does not pass the period unexamined.
#[test]
fn leverage_without_a_debt_value_is_incomplete_not_a_pass() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value_scalar("debt", &[]);
        model_builder.value("ebitda", &[(y(), s(200.0))]);
        model_builder.build().unwrap()
    };
    let results = Evaluator::new().evaluate(&model).unwrap();
    let check = LeverageRangeCheck {
        debt_node: NodeId::new("debt"),
        ebitda_node: NodeId::new("ebitda"),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 10.0),
    };
    let result = check.execute(&CheckContext::new(&model, &results)).unwrap();
    assert!(!result.passed());
    assert_eq!(
        result.outcome,
        finstack_quant_statements::checks::CheckOutcome::Incomplete
    );
    assert!(result.findings[0].coverage);
    assert_eq!(result.findings[0].nodes, vec![NodeId::new("debt")]);
}

#[test]
fn leverage_above_warn_flags_warning() {
    // Annual window size 1: Debt/TTM EBITDA = 1400/200 = 7.0x → above warn 6.0, below error 10.0
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value("debt", &[(y(), s(1400.0))]);
        model_builder.value("ebitda", &[(y(), s(200.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LeverageRangeCheck {
        debt_node: NodeId::new("debt"),
        ebitda_node: NodeId::new("ebitda"),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 10.0),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed()); // warnings don't cause failure
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Warning);
}

#[test]
fn leverage_above_error_flags_error() {
    // Annual window size 1: Debt/TTM EBITDA = 2200/200 = 11.0x → above error 10.0
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value("debt", &[(y(), s(2200.0))]);
        model_builder.value("ebitda", &[(y(), s(200.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LeverageRangeCheck {
        debt_node: NodeId::new("debt"),
        ebitda_node: NodeId::new("ebitda"),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 10.0),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.passed());
    assert_eq!(result.findings[0].severity, Severity::Error);
}

#[test]
fn leverage_flags_non_positive_ebitda_as_error() {
    // Debt/TTM EBITDA is undefined when TTM EBITDA <= 0; the check must
    // surface this as a high-severity finding rather than silently passing.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value("debt", &[(y(), s(500.0))]);
        model_builder.value("ebitda", &[(y(), s(-100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LeverageRangeCheck {
        debt_node: NodeId::new("debt"),
        ebitda_node: NodeId::new("ebitda"),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 10.0),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.passed());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Error);
    assert!(result.findings[0].message.contains("undefined"));
}

#[test]
fn leverage_skips_incomplete_quarterly_ttm() {
    // Quarterly window is 4 periods. A single quarter must not be treated as
    // annual EBITDA (500/200 = 2.5x would otherwise pass).
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("debt", &[(q(1), s(500.0))]);
        model_builder.value("ebitda", &[(q(1), s(200.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LeverageRangeCheck {
        debt_node: NodeId::new("debt"),
        ebitda_node: NodeId::new("ebitda"),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 10.0),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

#[test]
fn leverage_uses_four_quarter_ttm() {
    // Debt 1400 / TTM EBITDA 200 = 7.0x at Q4; Q1–Q3 are incomplete and skipped.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "debt",
            &[
                (q(1), s(1400.0)),
                (q(2), s(1400.0)),
                (q(3), s(1400.0)),
                (q(4), s(1400.0)),
            ],
        );
        model_builder.value(
            "ebitda",
            &[
                (q(1), s(50.0)),
                (q(2), s(50.0)),
                (q(3), s(50.0)),
                (q(4), s(50.0)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LeverageRangeCheck {
        debt_node: NodeId::new("debt"),
        ebitda_node: NodeId::new("ebitda"),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 10.0),
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Warning);
    assert_eq!(result.findings[0].period, Some(q(4)));
}

// CoverageFloorCheck

#[test]
fn coverage_above_floor_passes() {
    // Ratio = 300/100 = 3.0x, above both floors
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("ebitda", &[(q(1), s(300.0))]);
        model_builder.value("debt_service", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CoverageFloorCheck {
        numerator_node: NodeId::new("ebitda"),
        denominator_node: NodeId::new("debt_service"),
        min_warning: 1.5,
        min_error: 1.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

#[test]
fn coverage_below_warning_flags() {
    // Ratio = 120/100 = 1.2x, below 1.5 warning but above 1.0 error
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("ebitda", &[(q(1), s(120.0))]);
        model_builder.value("debt_service", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CoverageFloorCheck {
        numerator_node: NodeId::new("ebitda"),
        denominator_node: NodeId::new("debt_service"),
        min_warning: 1.5,
        min_error: 1.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Warning);
}

#[test]
fn coverage_below_error_flags() {
    // Ratio = 80/100 = 0.8x, below 1.0 error
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("ebitda", &[(q(1), s(80.0))]);
        model_builder.value("debt_service", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CoverageFloorCheck {
        numerator_node: NodeId::new("ebitda"),
        denominator_node: NodeId::new("debt_service"),
        min_warning: 1.5,
        min_error: 1.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.passed());
    assert_eq!(result.findings[0].severity, Severity::Error);
}

#[test]
fn coverage_negative_denominator_is_error() {
    // Negative debt service makes the ratio undefined — must surface as an
    // Error finding (consistent with LeverageRangeCheck), not a silent skip.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("ebitda", &[(q(1), s(300.0))]);
        model_builder.value("debt_service", &[(q(1), s(-100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CoverageFloorCheck {
        numerator_node: NodeId::new("ebitda"),
        denominator_node: NodeId::new("debt_service"),
        min_warning: 1.5,
        min_error: 1.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.passed());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Error);
    assert!(result.findings[0].message.contains("undefined"));
}

#[test]
fn coverage_zero_denominator_is_skipped() {
    // Zero debt service: nothing to cover — documented skip.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("ebitda", &[(q(1), s(300.0))]);
        model_builder.value("debt_service", &[(q(1), s(0.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = CoverageFloorCheck {
        numerator_node: NodeId::new("ebitda"),
        denominator_node: NodeId::new("debt_service"),
        min_warning: 1.5,
        min_error: 1.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

// FcfSignCheck

#[test]
fn fcf_positive_passes() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "fcf",
            &[
                (q(1), s(10.0)),
                (q(2), s(20.0)),
                (q(3), s(15.0)),
                (q(4), s(25.0)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = FcfSignCheck {
        fcf_node: NodeId::new("fcf"),
        consecutive_negative_warning: 2,
        consecutive_negative_error: 4,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

#[test]
fn fcf_consecutive_negative_warning() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "fcf",
            &[
                (q(1), s(10.0)),
                (q(2), s(-5.0)),
                (q(3), s(-10.0)),
                (q(4), s(5.0)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = FcfSignCheck {
        fcf_node: NodeId::new("fcf"),
        consecutive_negative_warning: 2,
        consecutive_negative_error: 4,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    let warnings: Vec<_> = result
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Warning)
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].period, Some(q(3)));
}

#[test]
fn fcf_consecutive_negative_error() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "fcf",
            &[
                (q(1), s(-1.0)),
                (q(2), s(-2.0)),
                (q(3), s(-3.0)),
                (q(4), s(-4.0)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = FcfSignCheck {
        fcf_node: NodeId::new("fcf"),
        consecutive_negative_warning: 2,
        consecutive_negative_error: 4,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.passed());
    let errors: Vec<_> = result
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .collect();
    assert!(!errors.is_empty());
}

// TrendCheck

#[test]
fn trend_improving_passes() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "coverage",
            &[
                (q(1), s(1.5)),
                (q(2), s(1.6)),
                (q(3), s(1.7)),
                (q(4), s(1.8)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = TrendCheck {
        id: "trend".into(),
        node: NodeId::new("coverage"),
        direction: TrendDirection::IncreasingIsGood,
        lookback_periods: 3,
        severity: Severity::Warning,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

#[test]
fn trend_deteriorating_flags() {
    // 3 consecutive decreases when IncreasingIsGood
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "coverage",
            &[
                (q(1), s(2.0)),
                (q(2), s(1.8)),
                (q(3), s(1.5)),
                (q(4), s(1.2)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = TrendCheck {
        id: "trend".into(),
        node: NodeId::new("coverage"),
        direction: TrendDirection::IncreasingIsGood,
        lookback_periods: 3,
        severity: Severity::Warning,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.findings.is_empty());
    assert_eq!(result.findings[0].period, Some(q(4)));
}

#[test]
fn trend_decreasing_is_good_deterioration() {
    // Leverage increasing = bad when DecreasingIsGood
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "leverage",
            &[
                (q(1), s(3.0)),
                (q(2), s(3.5)),
                (q(3), s(4.0)),
                (q(4), s(4.5)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = TrendCheck {
        id: "trend".into(),
        node: NodeId::new("leverage"),
        direction: TrendDirection::DecreasingIsGood,
        lookback_periods: 2,
        severity: Severity::Warning,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.findings.is_empty());
}

// LiquidityRunwayCheck

#[test]
fn liquidity_runway_adequate_passes() {
    // Quarterly model: runway = (1200 / 100) quarters * 3 months = 36 months,
    // above both thresholds.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("cash", &[(q(1), s(1200.0))]);
        model_builder.value("burn", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LiquidityRunwayCheck {
        cash_node: NodeId::new("cash"),
        cash_burn_node: NodeId::new("burn"),
        min_months_warning: 6.0,
        min_months_error: 3.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert!(result.findings.is_empty());
}

#[test]
fn liquidity_runway_below_warning() {
    // Quarterly model: runway = (150 / 100) quarters * 3 months = 4.5
    // months, below 6 warning but above 3 error.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("cash", &[(q(1), s(150.0))]);
        model_builder.value("burn", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LiquidityRunwayCheck {
        cash_node: NodeId::new("cash"),
        cash_burn_node: NodeId::new("burn"),
        min_months_warning: 6.0,
        min_months_error: 3.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.passed());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].severity, Severity::Warning);
}

#[test]
fn liquidity_runway_below_error() {
    // Quarterly model: runway = (50 / 100) quarters * 3 months = 1.5
    // months, below 3 error.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("cash", &[(q(1), s(50.0))]);
        model_builder.value("burn", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LiquidityRunwayCheck {
        cash_node: NodeId::new("cash"),
        cash_burn_node: NodeId::new("burn"),
        min_months_warning: 6.0,
        min_months_error: 3.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(!result.passed());
    assert_eq!(result.findings[0].severity, Severity::Error);
}

#[test]
fn liquidity_runway_converts_periods_to_months() {
    // Regression for periods-as-months bug: a quarterly model with exactly
    // 2 periods of runway has 6 months — at the 6-month warning floor it
    // must pass (not be treated as "2 months" and error).
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("cash", &[(q(1), s(200.0))]);
        model_builder.value("burn", &[(q(1), s(100.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LiquidityRunwayCheck {
        cash_node: NodeId::new("cash"),
        cash_burn_node: NodeId::new("burn"),
        min_months_warning: 6.0,
        min_months_error: 3.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(
        result.passed(),
        "6 months runway must not breach a 3-month error floor"
    );
    assert!(
        result.findings.is_empty(),
        "6 months runway is not below the 6-month warning floor: {:?}",
        result.findings
    );
}

#[test]
fn liquidity_runway_skips_no_burn() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("cash", &[(q(1), s(200.0))]);
        model_builder.value("burn", &[(q(1), s(0.0))]);
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let results = ev.evaluate(&model).unwrap();

    let check = LiquidityRunwayCheck {
        cash_node: NodeId::new("cash"),
        cash_burn_node: NodeId::new("burn"),
        min_months_warning: 6.0,
        min_months_error: 3.0,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(result.findings.is_empty());
}

#[test]
fn liquidity_runway_rejects_negative_cash_even_without_burn() {
    let mut builder = ModelBuilder::new("negative-cash");
    builder.periods("2025Q1..Q2", None).unwrap();
    builder.value("cash", &[(q(1), s(-10.0)), (q(2), s(-10.0))]);
    builder.value("burn", &[(q(1), s(0.0)), (q(2), s(-5.0))]);
    let model = builder.build().unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    let check = LiquidityRunwayCheck {
        cash_node: NodeId::new("cash"),
        cash_burn_node: NodeId::new("burn"),
        min_months_warning: 6.0,
        min_months_error: 3.0,
    };
    let result = check.execute(&CheckContext::new(&model, &results)).unwrap();
    assert_eq!(result.findings.len(), 2);
    assert!(
        result
            .findings
            .iter()
            .all(|f| f.severity == Severity::Error)
    );
    assert_eq!(result.findings[0].period, Some(q(1)));
    assert_eq!(result.findings[1].period, Some(q(2)));
}

#[test]
fn trend_nan_period_warns_and_resets() {
    // Q3 is NaN: the streak must reset (no deterioration finding) and the
    // poisoned period must be reported rather than silently swallowed.
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "coverage",
            &[
                (q(1), s(2.0)),
                (q(2), s(1.8)),
                (q(3), s(1.5)),
                (q(4), s(1.2)),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut ev = Evaluator::new();
    let mut results = ev.evaluate(&model).unwrap();
    results.set_cell(
        "coverage",
        q(3),
        finstack_quant_statements::evaluator::ResultCell::unavailable(
            finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
        ),
    );

    let check = TrendCheck {
        id: "trend".into(),
        node: NodeId::new("coverage"),
        direction: TrendDirection::IncreasingIsGood,
        lookback_periods: 3,
        severity: Severity::Error,
    };

    let ctx = CheckContext::new(&model, &results);
    let result = check.execute(&ctx).unwrap();

    assert!(
        result
            .findings
            .iter()
            .any(|f| f.coverage && f.message.contains("no value")),
        "a NaN period must be reported: {:?}",
        result.findings
    );
    assert!(
        !result
            .findings
            .iter()
            .any(|f| f.severity == Severity::Error),
        "a NaN period must not be judged as deterioration: {:?}",
        result.findings
    );
}
