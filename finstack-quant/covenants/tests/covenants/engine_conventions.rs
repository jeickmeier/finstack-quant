//! Regression tests for covenant engine identity and evaluation conventions.

use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_covenants::templates::{
    self, MonetaryTemplateTerm, ProjectFinanceDscrTiers, RatioTemplateTerm, TemplateCovenantTerms,
};
use finstack_quant_covenants::{
    ConsequenceConflictPolicy, Covenant, CovenantConsequence, CovenantEngine, CovenantOutcome,
    CovenantScope, CovenantSpec, CovenantType, CovenantValue, CovenantWindow, HashMapMetricSource,
    IndeterminatePolicy, IndeterminateReason, MaturityConflictRule, RateConflictRule,
    SweepConflictRule, ThresholdSchedule, ThresholdTest, TrackingScope,
};
use rust_decimal_macros::dec;
use time::Month;

fn d(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn terms(
    label: &str,
    cure_period_days: Option<i32>,
    consequences: Vec<CovenantConsequence>,
) -> TemplateCovenantTerms {
    TemplateCovenantTerms {
        label: label.to_owned(),
        scope: CovenantScope::Maintenance,
        test_frequency: Tenor::quarterly(),
        is_active: true,
        cure_period_days,
        consequences,
        springing_condition: None,
        indeterminate_policy: IndeterminatePolicy::Indeterminate,
        comparison_rounding: None,
    }
}

fn policy() -> ConsequenceConflictPolicy {
    ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::Cumulative,
        cash_sweep: SweepConflictRule::MaxFraction,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    }
}

fn lev_spec(label: &str, threshold: f64) -> CovenantSpec {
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
fn project_finance_lockup_breach_blocks_distributions_without_default() {
    let template = templates::CovenantTemplate::ProjectFinance {
        dscr_tiers: ProjectFinanceDscrTiers {
            metric_id: "dscr".into(),
            denominator_metric_id: "debt_service".into(),
            default_dscr: 1.05,
            default_terms: terms(
                "min_dscr_default",
                Some(60),
                vec![CovenantConsequence::Default],
            ),
            lockup_dscr: 1.25,
            lockup_terms: terms(
                "min_dscr_lockup",
                None,
                vec![CovenantConsequence::BlockDistributions],
            ),
        },
        min_liquidity: MonetaryTemplateTerm {
            terms: terms("min_liquidity", Some(30), Vec::new()),
            threshold: CovenantValue::Decimal(dec!(5_000_000)),
            metric_id: "liquidity".into(),
        },
        max_net_leverage: RatioTemplateTerm {
            terms: terms("max_net_debt_ebitda", Some(30), Vec::new()),
            threshold: 6.0,
            metric_id: "net_debt_to_ebitda".into(),
            denominator_metric_id: "ebitda".into(),
        },
        conflict_policy: policy(),
    };
    let mut engine = CovenantEngine::from_template(&template).expect("valid template");
    let metrics = HashMapMetricSource::from_pairs([
        ("dscr", CovenantValue::Scalar(1.15)),
        ("debt_service", CovenantValue::Scalar(10.0)),
        ("liquidity", CovenantValue::Decimal(dec!(10_000_000))),
        ("net_debt_to_ebitda", CovenantValue::Scalar(3.0)),
        ("ebitda", CovenantValue::Scalar(100.0)),
    ])
    .unwrap();

    let reports = engine
        .evaluate_and_track(&metrics, d(2025, 3, 31), TrackingScope::Maintenance)
        .expect("evaluation succeeds");
    assert_eq!(reports.len(), 4);
    assert_eq!(reports["min_dscr_default"].outcome, CovenantOutcome::Passed);
    assert_eq!(
        reports["min_dscr_lockup"].outcome,
        CovenantOutcome::Breached
    );
    assert_eq!(engine.breach_history.len(), 1);
    assert_eq!(engine.breach_history[0].covenant_id, "min_dscr_lockup");
    assert_eq!(
        engine.breach_history[0].consequences,
        vec![CovenantConsequence::BlockDistributions]
    );
}

#[test]
fn duplicate_instance_keys_are_rejected_at_evaluation() {
    let engine = CovenantEngine::new(vec![
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinDscr { threshold: 1.05 },
                "min_dscr",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "dscr",
        )
        .with_denominator_metric("debt_service"),
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinDscr { threshold: 1.25 },
                "min_dscr",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "dscr",
        )
        .with_denominator_metric("debt_service"),
    ]);
    let metrics =
        HashMapMetricSource::from_pairs([("dscr", 1.15), ("debt_service", 10.0)]).unwrap();
    let err = engine
        .evaluate(&metrics, d(2025, 3, 31), CovenantScope::Maintenance)
        .expect_err("duplicate instance keys must error");
    assert!(err.to_string().contains("duplicate covenant instance key"));
}

#[test]
fn negative_gross_leverage_is_indeterminate_unless_elected_as_breach() {
    let engine = CovenantEngine::new(vec![lev_spec("max_debt_ebitda", 4.0)]);
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", -10.0), ("ebitda", 100.0)]).unwrap();
    let report = &engine
        .evaluate(&metrics, d(2025, 3, 31), CovenantScope::Maintenance)
        .unwrap()["max_debt_ebitda"];
    assert_eq!(report.outcome, CovenantOutcome::Indeterminate);
    assert_eq!(report.passed(), None);
    assert_eq!(
        report.indeterminate_reason,
        Some(IndeterminateReason::NegativeGrossLeverage)
    );

    let mut elected = lev_spec("max_debt_ebitda", 4.0);
    elected.covenant.indeterminate_policy = IndeterminatePolicy::ContractualBreach;
    let elected_report = &CovenantEngine::new(vec![elected])
        .evaluate(&metrics, d(2025, 3, 31), CovenantScope::Maintenance)
        .unwrap()["max_debt_ebitda"];
    assert_eq!(elected_report.outcome, CovenantOutcome::Breached);
    assert_eq!(elected_report.passed(), Some(false));
    assert_eq!(
        elected_report.indeterminate_reason,
        Some(IndeterminateReason::NegativeGrossLeverage)
    );
}

#[test]
fn negative_metric_still_passes_custom_maximum_and_keeps_headroom_sign() {
    let custom_max = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::Custom {
                metric: "net_position".to_string(),
                test: ThresholdTest::Maximum(CovenantValue::Scalar(-1.0)),
            },
            "custom",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        ),
        "net_position",
    );
    let engine = CovenantEngine::new(vec![custom_max]);
    let pass_report = &engine
        .evaluate(
            &HashMapMetricSource::from_pairs([("net_position", -2.0)]).unwrap(),
            d(2025, 3, 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["custom"];
    assert_eq!(pass_report.outcome, CovenantOutcome::Passed);
    assert_eq!(pass_report.headroom, Some(1.0));
    assert_eq!(pass_report.headroom_raw, Some(CovenantValue::Scalar(1.0)));

    let fail_report = &engine
        .evaluate(
            &HashMapMetricSource::from_pairs([("net_position", -0.5)]).unwrap(),
            d(2025, 3, 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["custom"];
    assert_eq!(fail_report.outcome, CovenantOutcome::Breached);
    assert_eq!(fail_report.headroom, Some(-0.5));
    assert_eq!(fail_report.headroom_raw, Some(CovenantValue::Scalar(-0.5)));
}

#[test]
fn persistent_breach_is_one_episode_and_recovers_before_deadline() {
    let mut spec = lev_spec("max_debt_ebitda", 4.0);
    spec.covenant
        .consequences
        .push(CovenantConsequence::RateIncrease {
            bp_increase: dec!(200),
        });
    let mut engine = CovenantEngine::new(vec![spec]);
    engine
        .evaluate_and_track(
            &HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 100.0)]).unwrap(),
            d(2025, 3, 31),
            TrackingScope::Maintenance,
        )
        .unwrap();
    engine
        .evaluate_and_track(
            &HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.5), ("ebitda", 100.0)]).unwrap(),
            d(2025, 4, 10),
            TrackingScope::Maintenance,
        )
        .unwrap();
    assert_eq!(engine.breach_history.len(), 1);
    assert_eq!(engine.breach_history[0].breach_date, d(2025, 3, 31));
    assert_eq!(
        engine.breach_history[0].cure_deadline(),
        Some(d(2025, 4, 30))
    );
    assert!(!engine.breach_history[0].is_cured());

    engine
        .evaluate_and_track(
            &HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.5), ("ebitda", 100.0)]).unwrap(),
            d(2025, 4, 15),
            TrackingScope::Maintenance,
        )
        .unwrap();
    assert!(engine.breach_history[0].is_cured());
    assert_eq!(
        engine.breach_history[0].cure.as_ref().unwrap().cured_date,
        d(2025, 4, 15)
    );
}

#[test]
fn validation_rejects_negative_cure_duplicate_schedule_and_overlapping_windows() {
    let bad_cure = CovenantEngine::new(vec![
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxDebtToEbitda { threshold: 4.0 },
                "max_debt_ebitda",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(-1),
            ),
            "debt_to_ebitda",
        )
        .with_denominator_metric("ebitda"),
    ]);
    assert!(bad_cure.validate().is_err());

    assert!(
        ThresholdSchedule::new(vec![
            (d(2025, 1, 1), CovenantValue::Scalar(4.5)),
            (d(2025, 1, 1), CovenantValue::Scalar(4.0)),
        ])
        .is_err()
    );
    assert!(
        ThresholdSchedule::new(vec![(d(2025, 1, 1), CovenantValue::Scalar(f64::NAN))]).is_err()
    );

    let mut overlapping = CovenantEngine::new(Vec::new());
    overlapping.add_window(CovenantWindow {
        start: d(2025, 1, 1),
        end: d(2025, 6, 30),
        covenants: vec![lev_spec("a", 4.0)],
    });
    overlapping.add_window(CovenantWindow {
        start: d(2025, 6, 30),
        end: d(2025, 12, 31),
        covenants: vec![lev_spec("a", 4.0)],
    });
    assert!(overlapping.validate().is_err());
}

#[test]
fn ltv_consequence_tracking_uses_episode_id_and_dated_records() {
    let ltv = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxLtv { threshold: 0.65 },
            "ltv_test",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(0),
        )
        .with_consequence(CovenantConsequence::DrawStop)
        .with_consequence(CovenantConsequence::CashTrap {
            reserve_id: Some("dsra".into()),
            trap_fraction: dec!(1.0),
        }),
        "ltv",
    )
    .with_denominator_metric("property_value");

    let mut engine = CovenantEngine::new(vec![ltv]);
    let test_date = d(2025, 3, 31);
    let metrics =
        HashMapMetricSource::from_pairs([("ltv", 0.72), ("property_value", 100.0)]).unwrap();
    engine
        .evaluate_and_track(&metrics, test_date, TrackingScope::Maintenance)
        .unwrap();
    let ep_id = engine.breach_history[0].episode_id.clone();

    // Same-day enforcement is blocked by Some(0) inclusive cure protection.
    assert!(
        engine
            .record_applied_consequence(&ep_id, "tl-1", test_date, CovenantConsequence::DrawStop)
            .is_err()
    );
    let exec_date = d(2025, 4, 1);
    assert!(
        engine
            .record_applied_consequence(&ep_id, "tl-1", exec_date, CovenantConsequence::DrawStop)
            .unwrap()
    );
    assert!(
        !engine
            .record_applied_consequence(&ep_id, "tl-1", exec_date, CovenantConsequence::DrawStop)
            .unwrap()
    );
    assert!(
        engine
            .record_applied_consequence(
                &ep_id,
                "tl-1",
                exec_date,
                CovenantConsequence::CashTrap {
                    reserve_id: Some("dsra".into()),
                    trap_fraction: dec!(1.0),
                },
            )
            .unwrap()
    );
    engine.validate().unwrap();
    assert_eq!(
        engine.active_breaches()[0].consequence_applications.len(),
        2
    );
}

#[test]
fn real_estate_template_matches_explicit_specs_and_policy() {
    let re = templates::CovenantTemplate::RealEstate {
        min_dscr: RatioTemplateTerm {
            terms: terms(
                "min_dscr",
                None,
                vec![CovenantConsequence::CashSweep {
                    sweep_fraction: dec!(1.0),
                }],
            ),
            threshold: 1.25,
            metric_id: "dscr".into(),
            denominator_metric_id: "debt_service".into(),
        },
        min_debt_yield: RatioTemplateTerm {
            terms: terms("min_debt_yield", Some(30), Vec::new()),
            threshold: 0.08,
            metric_id: "debt_yield".into(),
            denominator_metric_id: "debt".into(),
        },
        max_ltv: RatioTemplateTerm {
            terms: terms(
                "max_ltv",
                None,
                vec![CovenantConsequence::CashSweep {
                    sweep_fraction: dec!(0.5),
                }],
            ),
            threshold: 0.75,
            metric_id: "ltv".into(),
            denominator_metric_id: "asset_value".into(),
        },
        conflict_policy: policy(),
    };
    let specs = templates::covenant_template(&re).expect("valid template");
    assert_eq!(specs.len(), 3);
    assert_eq!(
        specs
            .iter()
            .map(|s| s.covenant.description())
            .collect::<Vec<_>>(),
        ["DSCR >= 1.25x", "Debt Yield >= 0.08", "LTV <= 0.75"]
    );
    assert_eq!(
        re.conflict_policy().cash_sweep,
        SweepConflictRule::MaxFraction
    );
}
