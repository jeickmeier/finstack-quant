//! Integration tests for covenant report invariants, explicit specs, and
//! instance-label identity.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_covenants::{
    Covenant, CovenantConsequence, CovenantEngine, CovenantOutcome, CovenantReport, CovenantScope,
    CovenantSpec, CovenantType, CovenantValue, HashMapMetricSource, ThresholdSource, ThresholdTest,
};
use rust_decimal_macros::dec;
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::March, 31).unwrap()
}

fn leverage_spec(label: &str, threshold: f64) -> CovenantSpec {
    CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold },
            label,
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "debt_to_ebitda",
    )
    .with_denominator_metric("ebitda")
}

#[test]
fn covenant_report_passed_with_all_fields() {
    let report = CovenantReport {
        covenant_id: "min_ic".to_owned(),
        covenant_type: "Interest Coverage >= 1.50x".to_owned(),
        as_of: test_date(),
        scope: CovenantScope::Maintenance,
        outcome: CovenantOutcome::Passed,
        is_actual: Some(true),
        actual_value: Some(CovenantValue::Scalar(2.5)),
        threshold: Some(CovenantValue::Scalar(1.5)),
        threshold_source: Some(ThresholdSource::Static),
        headroom: Some(0.666_666_666_666_666_6),
        headroom_raw: Some(CovenantValue::Scalar(1.0)),
        headroom_overflow: None,
        indeterminate_reason: None,
        missing_metric: None,
        cure_status: None,
        applied_rounding: None,
        source_id: Some("desk-run-1".to_owned()),
        meta: None,
        details: Some("Comfortably above threshold".to_owned()),
    };
    report.validate().expect("valid report");
    assert_eq!(report.passed(), Some(true));
    assert_eq!(report.actual_value, Some(CovenantValue::Scalar(2.5)));
    assert_eq!(report.threshold, Some(CovenantValue::Scalar(1.5)));
    assert_eq!(report.meta, None);
}

#[test]
fn covenant_report_breached_with_negative_headroom() {
    // A reported breach is still a breach when the optional distances are absent.
    let report = CovenantReport {
        covenant_id: "max_lev".to_owned(),
        covenant_type: "Debt/EBITDA <= 5.00x".to_owned(),
        as_of: test_date(),
        scope: CovenantScope::Maintenance,
        outcome: CovenantOutcome::Breached,
        is_actual: None,
        actual_value: Some(CovenantValue::Scalar(5.5)),
        threshold: Some(CovenantValue::Scalar(5.0)),
        threshold_source: Some(ThresholdSource::Static),
        headroom: None,
        headroom_raw: None,
        headroom_overflow: None,
        indeterminate_reason: None,
        missing_metric: None,
        cure_status: None,
        applied_rounding: None,
        source_id: None,
        meta: None,
        details: None,
    };
    report.validate().expect("valid breached report");
    assert_eq!(report.passed(), Some(false));

    // A 5.5x observation exceeds the 5x ceiling by 0.5x, or 10% of the ceiling.
    let engine = CovenantEngine::new(vec![leverage_spec("max_lev", 5.0)]);
    let metrics = HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.5), ("ebitda", 100.0)])
        .expect("valid leverage inputs");
    let reports = engine
        .evaluate(&metrics, test_date(), CovenantScope::Maintenance)
        .expect("evaluate leverage");
    let evaluated = &reports["max_lev"];
    evaluated.validate().expect("valid breach with headroom");
    assert_eq!(evaluated.passed(), Some(false));
    assert_eq!(evaluated.headroom, Some(-0.10));
    assert_eq!(evaluated.headroom_raw, Some(CovenantValue::Scalar(-0.5)));
}

#[test]
fn covenant_engine_add_specs() {
    let mut engine = CovenantEngine::new(Vec::new());
    engine.add_spec(leverage_spec("max_debt_ebitda", 5.0));
    engine.add_spec(
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinInterestCoverage { threshold: 1.5 },
                "min_interest_coverage",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "interest_coverage",
        )
        .with_denominator_metric("cash_interest"),
    );
    assert_eq!(engine.specs.len(), 2);
}

#[test]
fn same_type_covenants_with_distinct_labels_do_not_collide() {
    let engine = CovenantEngine::new(vec![
        leverage_spec("senior_leverage", 4.0),
        leverage_spec("total_leverage", 4.0),
    ]);
    let metrics = HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 100.0)])
        .expect("valid metrics");
    let reports = engine
        .evaluate(&metrics, test_date(), CovenantScope::Maintenance)
        .expect("evaluate");

    assert_eq!(reports.len(), 2);
    assert!(reports.contains_key("senior_leverage"));
    assert!(reports.contains_key("total_leverage"));
    assert!(
        reports
            .values()
            .all(|r| r.outcome == CovenantOutcome::Breached)
    );
}

#[test]
fn covenant_description_formatting_and_effective_alignment() {
    let leverage = Covenant::new(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        Some(30),
    );
    assert_eq!(leverage.description(), "Debt/EBITDA <= 4.50x");
    assert_eq!(
        leverage.description_with_threshold(Some(CovenantValue::Scalar(4.25))),
        "Debt/EBITDA <= 4.25x"
    );

    let custom = Covenant::new(
        CovenantType::Custom {
            metric: "DSCR".to_string(),
            test: ThresholdTest::Minimum(CovenantValue::Scalar(1.2)),
        },
        "custom",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        None,
    );
    assert_eq!(custom.description(), "DSCR >= 1.20");
}

#[test]
fn covenant_with_multiple_consequences_and_explicit_decimal_bps() {
    let covenant = Covenant::new(
        CovenantType::MaxDebtToEbitda { threshold: 5.0 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        Some(30),
    )
    .with_consequence(CovenantConsequence::RateIncrease {
        bp_increase: dec!(112.5),
    })
    .with_consequence(CovenantConsequence::BlockDistributions);

    assert_eq!(covenant.consequences.len(), 2);
    assert_eq!(covenant.cure_period_days, Some(30));
    assert_eq!(
        covenant.consequences[0].rate_increase_decimal().unwrap(),
        dec!(0.01125)
    );
}

#[test]
fn covenant_scope_maintenance_vs_incurrence_and_basket_money() {
    let maintenance = Covenant::new(
        CovenantType::MaxDebtToEbitda { threshold: 5.0 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        Some(30),
    );
    assert_eq!(maintenance.scope, CovenantScope::Maintenance);

    let incurrence = Covenant::new(
        CovenantType::MaxTotalLeverage { threshold: 6.0 },
        "max_total_leverage",
        CovenantScope::Incurrence,
        Tenor::annual(),
        true,
        None,
    );
    assert_eq!(incurrence.scope, CovenantScope::Incurrence);

    let basket = Covenant::new(
        CovenantType::Basket {
            name: "permitted_investments".to_string(),
            limit: CovenantValue::Money(Money::from_decimal(dec!(50_000_000.25), Currency::USD)),
        },
        "basket",
        CovenantScope::Incurrence,
        Tenor::quarterly(),
        true,
        None,
    );
    assert_eq!(
        basket.description(),
        "permitted_investments Utilization <= USD 50000000.25"
    );
}
