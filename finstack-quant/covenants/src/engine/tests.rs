use super::*;
use crate::metric::HashMapMetricSource;
use crate::{CovenantBreach, CovenantOutcome, TrackingScope};
use finstack_quant_core::dates::{Date, PeriodId, Tenor};
use rust_decimal_macros::dec;

fn date(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, time::Month::try_from(m).unwrap(), d).unwrap()
}

fn ratio_spec(
    covenant_type: CovenantType,
    label: &str,
    scope: CovenantScope,
    cure_period_days: Option<i32>,
    metric_id: &str,
    denominator_metric_id: &str,
) -> CovenantSpec {
    CovenantSpec::with_metric(
        Covenant::new(
            covenant_type,
            label,
            scope,
            Tenor::quarterly(),
            true,
            cure_period_days,
        ),
        metric_id,
    )
    .with_denominator_metric(denominator_metric_id)
}

#[test]
fn nan_springing_metric_is_rejected() {
    let mut spec = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "springing_leverage",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    spec.covenant = spec.covenant.with_springing_condition(SpringingCondition {
        metric_id: "revolver_utilization".into(),
        test: ThresholdTest::Minimum(CovenantValue::Scalar(0.35)),
    });
    let mut engine = CovenantEngine::default();
    engine.add_spec(spec);

    let metrics = HashMapMetricSource::from_pairs([
        ("revolver_utilization", f64::NAN),
        ("debt_to_ebitda", 3.2),
        ("ebitda", 10.0),
    ])
    .unwrap();
    let error = engine
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .expect_err("non-finite trigger must fail");
    assert!(error.to_string().contains("must be finite"));
}

#[test]
fn springing_condition_still_gates_on_finite_metrics() {
    let build = |utilization: f64| {
        let mut spec = ratio_spec(
            CovenantType::MaxDebtToEbitda { threshold: 4.5 },
            "springing_leverage",
            CovenantScope::Maintenance,
            Some(30),
            "debt_to_ebitda",
            "ebitda",
        );
        spec.covenant = spec.covenant.with_springing_condition(SpringingCondition {
            metric_id: "revolver_utilization".into(),
            test: ThresholdTest::Minimum(CovenantValue::Scalar(0.35)),
        });
        let mut engine = CovenantEngine::default();
        engine.add_spec(spec);
        let metrics = HashMapMetricSource::from_pairs([
            ("revolver_utilization", utilization),
            ("debt_to_ebitda", 5.0),
            ("ebitda", 10.0),
        ])
        .unwrap();
        engine
            .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
            .unwrap()["springing_leverage"]
            .clone()
    };

    let inactive = build(0.10);
    assert_eq!(inactive.outcome, CovenantOutcome::Untriggered);
    assert_eq!(inactive.passed(), None);
    assert_eq!(inactive.actual_value, None);

    let active = build(0.50);
    assert_eq!(active.outcome, CovenantOutcome::Breached);
    assert_eq!(active.passed(), Some(false));
    assert_eq!(active.actual_value, Some(CovenantValue::Scalar(5.0)));
}

#[test]
fn max_leverage_passes_and_breaches_around_threshold() {
    let mut engine = CovenantEngine::default();
    engine.add_spec(ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    ));

    let pass =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.2), ("ebitda", 10.0)]).unwrap();
    let pass_report = &engine
        .evaluate(&pass, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap()["max_debt_ebitda"];
    assert_eq!(pass_report.outcome, CovenantOutcome::Passed);
    assert_eq!(pass_report.actual_value, Some(CovenantValue::Scalar(3.2)));
    assert_eq!(pass_report.threshold, Some(CovenantValue::Scalar(4.5)));

    let breach =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    let breach_report = &engine
        .evaluate(&breach, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap()["max_debt_ebitda"];
    assert_eq!(breach_report.outcome, CovenantOutcome::Breached);
    assert_eq!(breach_report.actual_value, Some(CovenantValue::Scalar(5.0)));
    assert!((breach_report.headroom.unwrap() + 0.111_111_111_111_111_1).abs() < 1e-14);
}

#[test]
fn negative_gross_ratio_is_indeterminate_unless_elected_breach() {
    let mut engine = CovenantEngine::new(vec![ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    )]);
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", -1.0), ("ebitda", 10.0)]).unwrap();
    let ind = &engine
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap()["max_debt_ebitda"];
    assert_eq!(ind.outcome, CovenantOutcome::Indeterminate);
    assert_eq!(
        ind.indeterminate_reason,
        Some(IndeterminateReason::NegativeGrossLeverage)
    );
    assert_eq!(ind.actual_value, None);

    engine.specs[0].covenant.indeterminate_policy = IndeterminatePolicy::ContractualBreach;
    let br = &engine
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap()["max_debt_ebitda"];
    assert_eq!(br.outcome, CovenantOutcome::Breached);
    assert_eq!(
        br.indeterminate_reason,
        Some(IndeterminateReason::NegativeGrossLeverage)
    );
}

#[test]
fn min_coverage_passes_and_breaches() {
    let mut engine = CovenantEngine::default();
    engine.add_spec(ratio_spec(
        CovenantType::MinInterestCoverage { threshold: 2.0 },
        "min_interest_coverage",
        CovenantScope::Maintenance,
        Some(30),
        "interest_coverage",
        "interest",
    ));
    let pass =
        HashMapMetricSource::from_pairs([("interest_coverage", 3.5), ("interest", 5.0)]).unwrap();
    assert_eq!(
        engine
            .evaluate(&pass, date(2024, 3, 31), CovenantScope::Maintenance)
            .unwrap()["min_interest_coverage"]
            .outcome,
        CovenantOutcome::Passed
    );

    let fail =
        HashMapMetricSource::from_pairs([("interest_coverage", 1.5), ("interest", 5.0)]).unwrap();
    assert_eq!(
        engine
            .evaluate(&fail, date(2024, 3, 31), CovenantScope::Maintenance)
            .unwrap()["min_interest_coverage"]
            .outcome,
        CovenantOutcome::Breached
    );
}

#[test]
fn inactive_and_waived_covenants_report_explicit_outcomes() {
    let mut inactive = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "inactive_lev",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    inactive.covenant.is_active = false;
    let waived = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "waived_lev",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    let amended = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "amended_lev",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    let mut engine = CovenantEngine::new(vec![inactive, waived, amended]);
    engine.add_waiver(CovenantWaiver {
        covenant_id: "waived_lev".into(),
        effective_date: date(2024, 1, 1),
        expiry_date: Some(date(2024, 12, 31)),
        amended_threshold: None,
        description: "Full waiver".into(),
    });
    engine.add_waiver(CovenantWaiver {
        covenant_id: "amended_lev".into(),
        effective_date: date(2024, 1, 1),
        expiry_date: Some(date(2024, 12, 31)),
        amended_threshold: Some(CovenantValue::Scalar(6.0)),
        description: "Amended to 6.0x".into(),
    });
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.5), ("ebitda", 10.0)]).unwrap();
    let reports = engine
        .evaluate(&metrics, date(2024, 6, 30), CovenantScope::Maintenance)
        .unwrap();
    assert_eq!(reports["inactive_lev"].outcome, CovenantOutcome::Inactive);
    assert_eq!(reports["waived_lev"].outcome, CovenantOutcome::Waived);
    assert_eq!(reports["amended_lev"].outcome, CovenantOutcome::Passed);
    assert_eq!(
        reports["amended_lev"].threshold,
        Some(CovenantValue::Scalar(6.0))
    );
    assert_eq!(
        reports["amended_lev"].threshold_source,
        Some(ThresholdSource::Amendment)
    );
}

#[test]
fn headroom_positive_when_passing_max_covenant_and_duplicate_keys_rejected() {
    let mut engine = CovenantEngine::new(vec![ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    )]);
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.0), ("ebitda", 10.0)]).unwrap();
    let report = &engine
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap()["max_debt_ebitda"];
    assert_eq!(report.outcome, CovenantOutcome::Passed);
    assert!((report.headroom.unwrap() - 0.333_333_333_333_333_3).abs() < 1e-14);

    engine.add_spec(ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 5.0 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    ));
    assert!(
        engine
            .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
            .is_err()
    );
}

#[test]
fn labeled_covenants_coexist() {
    let engine = CovenantEngine::new(vec![
        ratio_spec(
            CovenantType::MaxDebtToEbitda { threshold: 4.5 },
            "senior",
            CovenantScope::Maintenance,
            Some(30),
            "debt_to_ebitda",
            "ebitda",
        ),
        ratio_spec(
            CovenantType::MaxDebtToEbitda { threshold: 6.0 },
            "total",
            CovenantScope::Maintenance,
            Some(30),
            "debt_to_ebitda",
            "ebitda",
        ),
    ]);
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    let reports = engine
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap();
    assert_eq!(reports["senior"].outcome, CovenantOutcome::Breached);
    assert_eq!(reports["total"].outcome, CovenantOutcome::Passed);
}

#[test]
fn bound_and_headroom_helpers_work_across_domains() {
    assert!(
        !evaluation::satisfies_bound(
            BoundKind::AtMost,
            CovenantValue::Scalar(4.51),
            CovenantValue::Scalar(4.5)
        )
        .unwrap()
    );
    assert!(
        evaluation::satisfies_bound(
            BoundKind::AtMost,
            CovenantValue::Scalar(4.5),
            CovenantValue::Scalar(4.5)
        )
        .unwrap()
    );
    assert!(
        !evaluation::satisfies_bound(
            BoundKind::AtLeast,
            CovenantValue::Scalar(1.99),
            CovenantValue::Scalar(2.0)
        )
        .unwrap()
    );
    assert!(
        evaluation::satisfies_bound(
            BoundKind::AtLeast,
            CovenantValue::Scalar(2.0),
            CovenantValue::Scalar(2.0)
        )
        .unwrap()
    );

    let (hr, raw, ovf) = evaluation::headroom_for(
        Some(BoundKind::AtMost),
        CovenantValue::Scalar(3.0),
        CovenantValue::Scalar(4.5),
    )
    .unwrap();
    assert!((hr.unwrap() - 0.333_333_333_333_333_3).abs() < 1e-14);
    assert_eq!(raw, Some(CovenantValue::Scalar(1.5)));
    assert_eq!(ovf, None);

    let (hr, raw, ovf) = evaluation::headroom_for(
        Some(BoundKind::AtLeast),
        CovenantValue::Scalar(3.0),
        CovenantValue::Scalar(2.0),
    )
    .unwrap();
    assert_eq!(hr, Some(0.5));
    assert_eq!(raw, Some(CovenantValue::Scalar(1.0)));
    assert_eq!(ovf, None);

    assert_eq!(
        evaluation::headroom_for(None, CovenantValue::Scalar(3.0), CovenantValue::Scalar(4.5))
            .unwrap(),
        (None, None, None)
    );
    assert_eq!(
        evaluation::headroom_for(
            Some(BoundKind::AtMost),
            CovenantValue::Scalar(1.0),
            CovenantValue::Scalar(0.0)
        )
        .unwrap(),
        (None, Some(CovenantValue::Scalar(-1.0)), None)
    );
    let (tiny_hr, tiny_raw, tiny_ovf) = evaluation::headroom_for(
        Some(BoundKind::AtMost),
        CovenantValue::Scalar(0.5e-20),
        CovenantValue::Scalar(1e-20),
    )
    .unwrap();
    assert!((tiny_hr.unwrap() - 0.5).abs() < 1e-12);
    assert_eq!(tiny_ovf, None);
    let CovenantValue::Scalar(v) = tiny_raw.unwrap() else {
        panic!("expected scalar headroom");
    };
    assert!((v - 0.5e-20).abs() < 1e-32);
    assert_eq!(
        evaluation::headroom_for(
            Some(BoundKind::AtMost),
            CovenantValue::Scalar(-f64::MAX),
            CovenantValue::Scalar(f64::MAX)
        )
        .unwrap(),
        (None, None, Some(HeadroomOverflow::AbsoluteAndRelative))
    );
}

#[test]
fn evaluate_and_track_records_breach_and_cures_on_recovery() {
    let mut engine = CovenantEngine::new(vec![ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_debt_ebitda",
        CovenantScope::Maintenance,
        Some(90),
        "debt_to_ebitda",
        "ebitda",
    )]);
    let fail =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    let reports = engine
        .evaluate_and_track(&fail, date(2024, 3, 31), TrackingScope::Maintenance)
        .unwrap();
    assert_eq!(
        reports["max_debt_ebitda"].outcome,
        CovenantOutcome::Breached
    );
    assert_eq!(engine.breach_history.len(), 1);
    assert!(!engine.breach_history[0].is_cured());

    let pass =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.0), ("ebitda", 10.0)]).unwrap();
    engine
        .evaluate_and_track(&pass, date(2024, 5, 15), TrackingScope::Maintenance)
        .unwrap();
    assert!(engine.breach_history[0].is_cured());
    assert_eq!(
        engine.breach_history[0].cure.as_ref().unwrap().basis,
        CureBasis::NumericalRecovery
    );
}

#[test]
fn validate_rejects_negative_cure_period_and_overlapping_windows() {
    let mut bad_cure = CovenantEngine::new(vec![ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "lev",
        CovenantScope::Maintenance,
        Some(-1),
        "debt_to_ebitda",
        "ebitda",
    )]);
    assert!(bad_cure.validate().is_err());

    bad_cure.specs[0].covenant.cure_period_days = Some(30);
    let spec = bad_cure.specs[0].clone();
    bad_cure.specs.clear();
    bad_cure.add_window(CovenantWindow {
        start: date(2024, 1, 1),
        end: date(2024, 6, 30),
        covenants: vec![spec.clone()],
    });
    bad_cure.add_window(CovenantWindow {
        start: date(2024, 4, 1),
        end: date(2024, 12, 31),
        covenants: vec![spec],
    });
    assert!(bad_cure.validate().is_err());
}

#[test]
fn covenant_type_display_id_and_bound_kind() {
    let ct = CovenantType::MaxDebtToEbitda { threshold: 4.5 };
    assert_eq!(ct.to_string(), "Debt/EBITDA <= 4.50x");
    assert_eq!(ct.covenant_id(), "max_debt_ebitda");
    assert_eq!(ct.bound_kind(), Some(BoundKind::AtMost));

    let icr = CovenantType::MinInterestCoverage { threshold: 2.0 };
    assert_eq!(icr.to_string(), "Interest Coverage >= 2.00x");
    assert_eq!(icr.covenant_id(), "min_interest_coverage");
    assert_eq!(icr.bound_kind(), Some(BoundKind::AtLeast));

    assert_eq!(
        CovenantType::Negative {
            restriction: "no debt".into()
        }
        .bound_kind(),
        None
    );
}

#[test]
fn reports_include_producer_facts_only_when_requested() {
    use finstack_quant_core::config::{FinstackConfig, RoundingMode, results_meta};

    let spec = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "leverage",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.2), ("ebitda", 10.0)]).unwrap();
    let mut config = FinstackConfig::default();
    config = config
        .with_rounding_mode(Some(RoundingMode::TowardZero))
        .expect("valid mode");

    let configured = CovenantEngine::new(vec![spec.clone()]).with_config(config);
    let reports = configured
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap();
    assert_eq!(reports["leverage"].meta, Some(results_meta()));

    let unconfigured = CovenantEngine::new(vec![spec])
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap();
    assert_eq!(unconfigured["leverage"].meta, None);
}

#[test]
fn record_applied_consequence_handles_duplicate_sequence_entries() {
    let mut spec = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "lev",
        CovenantScope::Maintenance,
        None,
        "debt_to_ebitda",
        "ebitda",
    );
    spec.covenant = spec
        .covenant
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: dec!(25),
        })
        .with_consequence(CovenantConsequence::BlockDistributions)
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: dec!(25),
        });
    let mut engine = CovenantEngine::new(vec![spec]);
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    let d = date(2024, 3, 31);
    engine
        .evaluate_and_track(&metrics, d, TrackingScope::Maintenance)
        .unwrap();
    let ep_id = engine.breach_history[0].episode_id.clone();

    assert!(
        engine
            .record_applied_consequence(
                &ep_id,
                "TL-1",
                d,
                CovenantConsequence::RateIncrease {
                    bp_increase: dec!(25)
                },
            )
            .unwrap()
    );
    assert!(
        engine
            .record_applied_consequence(&ep_id, "TL-1", d, CovenantConsequence::BlockDistributions)
            .unwrap()
    );
    assert!(
        engine
            .record_applied_consequence(
                &ep_id,
                "TL-1",
                d,
                CovenantConsequence::RateIncrease {
                    bp_increase: dec!(25)
                },
            )
            .unwrap()
    );
    assert!(
        !engine
            .record_applied_consequence(
                &ep_id,
                "TL-1",
                d,
                CovenantConsequence::RateIncrease {
                    bp_increase: dec!(25)
                },
            )
            .unwrap()
    );
    assert_eq!(engine.breach_history[0].consequence_applications.len(), 3);
}

#[test]
fn evaluate_and_track_rejects_backdated_and_same_day_rebreach() {
    let mut engine = CovenantEngine::new(vec![ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "lev",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    )]);
    let fail =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    let pass =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.0), ("ebitda", 10.0)]).unwrap();
    let q1 = date(2024, 3, 31);
    let earlier = date(2024, 3, 1);

    engine
        .evaluate_and_track(&fail, q1, TrackingScope::Maintenance)
        .unwrap();
    assert!(
        engine
            .evaluate_and_track(&fail, earlier, TrackingScope::Maintenance)
            .is_err()
    );
    assert!(
        engine
            .evaluate_and_track(&pass, q1, TrackingScope::Maintenance)
            .is_err(),
        "conflicting same-day replay must be rejected"
    );
    engine
        .evaluate_and_track(&pass, date(2024, 4, 15), TrackingScope::Maintenance)
        .unwrap();
    assert!(engine.breach_history[0].is_cured());
}

#[test]
fn validate_rejects_invalid_breach_history_waivers_and_types() {
    let lev_spec = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "lev",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    let neg_spec = CovenantSpec::qualitative(Covenant::new(
        CovenantType::Negative {
            restriction: "No liens".into(),
        },
        "neg",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        None,
    ));
    let base_engine = || CovenantEngine::new(vec![lev_spec.clone(), neg_spec.clone()]);

    let mut dup = base_engine();
    for (idx, d) in [date(2024, 3, 31), date(2024, 6, 30)]
        .into_iter()
        .enumerate()
    {
        dup.breach_history.push(CovenantBreach {
            episode_id: format!("maintenance:lev:{idx}"),
            covenant_id: "lev".into(),
            scope: CovenantScope::Maintenance,
            action_id: None,
            covenant_type: "Debt/EBITDA <= 4.50x".into(),
            bound_kind: Some(BoundKind::AtMost),
            breach_date: d,
            actual_value: Some(CovenantValue::Scalar(5.0)),
            threshold: Some(CovenantValue::Scalar(4.5)),
            threshold_source: Some(ThresholdSource::Static),
            indeterminate_reason: None,
            applied_rounding: None,
            cure_rule: CureRule::NoCurePeriod,
            cure: None,
            consequences: Vec::new(),
            consequence_applications: Vec::new(),
        });
    }
    assert!(
        dup.validate()
            .unwrap_err()
            .to_string()
            .contains("multiple uncured maintenance breaches")
    );

    let mut bad_val = base_engine();
    bad_val.breach_history.push(CovenantBreach {
        episode_id: "maintenance:lev:nan".into(),
        covenant_id: "lev".into(),
        scope: CovenantScope::Maintenance,
        action_id: None,
        covenant_type: "Debt/EBITDA <= 4.50x".into(),
        bound_kind: Some(BoundKind::AtMost),
        breach_date: date(2024, 3, 31),
        actual_value: Some(CovenantValue::Scalar(f64::NAN)),
        threshold: Some(CovenantValue::Scalar(4.5)),
        threshold_source: Some(ThresholdSource::Static),
        indeterminate_reason: None,
        applied_rounding: None,
        cure_rule: CureRule::NoCurePeriod,
        cure: None,
        consequences: Vec::new(),
        consequence_applications: Vec::new(),
    });
    assert!(bad_val.validate().is_err());

    let mut blank_waiver = base_engine();
    blank_waiver.add_waiver(CovenantWaiver {
        covenant_id: "   ".into(),
        effective_date: date(2024, 1, 1),
        expiry_date: None,
        amended_threshold: None,
        description: "blank".into(),
    });
    assert!(blank_waiver.validate().is_err());

    let mut unknown_waiver = base_engine();
    unknown_waiver.add_waiver(CovenantWaiver {
        covenant_id: "missing".into(),
        effective_date: date(2024, 1, 1),
        expiry_date: None,
        amended_threshold: None,
        description: "unknown".into(),
    });
    assert!(unknown_waiver.validate().is_err());

    let mut non_num_amend = base_engine();
    non_num_amend.add_waiver(CovenantWaiver {
        covenant_id: "neg".into(),
        effective_date: date(2024, 1, 1),
        expiry_date: None,
        amended_threshold: Some(CovenantValue::Scalar(1.0)),
        description: "invalid".into(),
    });
    assert!(non_num_amend.validate().is_err());

    let mut neg_amend = base_engine();
    neg_amend.add_waiver(CovenantWaiver {
        covenant_id: "lev".into(),
        effective_date: date(2024, 1, 1),
        expiry_date: None,
        amended_threshold: Some(CovenantValue::Scalar(-1.0)),
        description: "invalid".into(),
    });
    assert!(neg_amend.validate().is_err());

    let neg_custom = CovenantEngine::new(vec![CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::Custom {
                metric: "net_spread".into(),
                test: ThresholdTest::Minimum(CovenantValue::Scalar(-0.05)),
            },
            "ok_custom",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        ),
        "net_spread",
    )]);
    assert!(neg_custom.validate().is_ok());

    let err = CovenantConsequence::CashTrap {
        reserve_id: Some("  ".into()),
        trap_fraction: dec!(0.5),
    }
    .validate()
    .unwrap_err();
    assert!(err.to_string().contains("cash_trap reserve_id"));
    let err = CovenantConsequence::CashSweep {
        sweep_fraction: dec!(1.5),
    }
    .validate()
    .unwrap_err();
    assert!(err.to_string().contains("cash_sweep sweep_fraction"));

    let bad_engine = CovenantEngine::new(vec![ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: -0.5 },
        "bad",
        CovenantScope::Maintenance,
        None,
        "debt_to_ebitda",
        "ebitda",
    )]);
    assert!(
        bad_engine
            .evaluate_series(&[], CovenantScope::Maintenance)
            .is_err()
    );

    use crate::ModelTimeSeries;
    use crate::series::DatedMetricSeries;
    let series = DatedMetricSeries::new(vec![crate::DatedMetrics {
        date: date(2024, 3, 31),
        is_actual: None,
        metrics: [("debt_to_ebitda".to_string(), CovenantValue::Scalar(3.0))]
            .into_iter()
            .collect(),
    }])
    .unwrap();
    assert!(
        series
            .period_end_date(&PeriodId::quarter(2024, 1).unwrap())
            .is_err()
    );
    assert!(
        series
            .period_end_date(&PeriodId::day(2024, 366).unwrap())
            .is_err()
    );
}

#[test]
fn non_numeric_inactive_waived_and_springing_outcomes() {
    let neg = CovenantSpec::qualitative(Covenant::new(
        CovenantType::Negative {
            restriction: "No additional liens".into(),
        },
        "neg_liens",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        None,
    ));
    let mut inactive = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "inactive",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    inactive.covenant.is_active = false;
    let waived = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "waived",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    let mut springing = ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "springing",
        CovenantScope::Maintenance,
        Some(30),
        "debt_to_ebitda",
        "ebitda",
    );
    springing.covenant = springing
        .covenant
        .with_springing_condition(SpringingCondition {
            metric_id: "util".into(),
            test: ThresholdTest::Minimum(CovenantValue::Scalar(0.5)),
        });

    let mut engine = CovenantEngine::new(vec![neg, inactive, waived, springing]);
    engine.add_waiver(CovenantWaiver {
        covenant_id: "waived".into(),
        effective_date: date(2024, 1, 1),
        expiry_date: None,
        amended_threshold: None,
        description: "full waiver".into(),
    });
    let metrics = HashMapMetricSource::from_pairs([("util", 0.1)]).unwrap();
    let selected: Vec<String> = ["neg_liens", "inactive", "waived", "springing"]
        .into_iter()
        .map(String::from)
        .collect();
    let assessed = engine
        .assess_selected(
            &metrics,
            date(2024, 3, 31),
            CovenantScope::Maintenance,
            &selected,
        )
        .unwrap();
    assert_eq!(
        assessed[0].outcome,
        CovenantOutcome::RequiresExternalAssessment
    );
    assert_eq!(assessed[0].effective_threshold, None);
    assert_eq!(assessed[1].outcome, CovenantOutcome::Inactive);
    assert_eq!(assessed[1].effective_threshold, None);
    assert_eq!(assessed[2].outcome, CovenantOutcome::Waived);
    assert_eq!(assessed[2].effective_threshold, None);
    assert_eq!(assessed[3].outcome, CovenantOutcome::Untriggered);
    assert_eq!(assessed[3].effective_threshold, None);
}

#[test]
fn cure_status_reported_separately_from_indeterminate_detail() {
    let mut engine = CovenantEngine::new(vec![ratio_spec(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "lev",
        CovenantScope::Maintenance,
        Some(60),
        "debt_to_ebitda",
        "ebitda",
    )]);
    engine.specs[0].covenant.indeterminate_policy = IndeterminatePolicy::ContractualBreach;
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", -1.0), ("ebitda", 10.0)]).unwrap();
    engine
        .evaluate_and_track(&metrics, date(2024, 3, 31), TrackingScope::Maintenance)
        .unwrap();
    let reports = engine
        .evaluate_and_track(&metrics, date(2024, 4, 15), TrackingScope::Maintenance)
        .unwrap();
    let rep = &reports["lev"];
    assert_eq!(
        rep.indeterminate_reason,
        Some(IndeterminateReason::NegativeGrossLeverage)
    );
    assert!(rep.cure_status.as_ref().unwrap().in_cure_period);
}

#[test]
fn reports_table_future_breach_table_and_from_template_work() {
    use crate::forward::{BreachInclusionReason, FutureBreach};
    use crate::report::reports_table;
    use crate::templates::{
        CovenantTemplate, MonetaryTemplateTerm, RatioTemplateTerm, TemplateCovenantTerms,
    };

    let terms = |label: &str| TemplateCovenantTerms {
        label: label.into(),
        scope: CovenantScope::Maintenance,
        test_frequency: Tenor::quarterly(),
        is_active: true,
        cure_period_days: Some(30),
        consequences: Vec::new(),
        springing_condition: None,
        indeterminate_policy: IndeterminatePolicy::Indeterminate,
        comparison_rounding: None,
    };
    let template = CovenantTemplate::LboStandard {
        debt_to_ebitda: RatioTemplateTerm {
            terms: terms("max_debt_ebitda"),
            threshold: 5.0,
            metric_id: "debt_to_ebitda".into(),
            denominator_metric_id: "ebitda".into(),
        },
        interest_coverage: RatioTemplateTerm {
            terms: terms("min_interest_coverage"),
            threshold: 2.0,
            metric_id: "interest_coverage".into(),
            denominator_metric_id: "interest".into(),
        },
        fixed_charge_coverage: RatioTemplateTerm {
            terms: terms("min_fcc"),
            threshold: 1.25,
            metric_id: "fixed_charge_coverage".into(),
            denominator_metric_id: "fixed_charges".into(),
        },
        max_capex: MonetaryTemplateTerm {
            terms: terms("max_capex"),
            threshold: CovenantValue::Decimal(dec!(25)),
            metric_id: "capex".into(),
        },
        conflict_policy: ConsequenceConflictPolicy {
            rate_increase: RateConflictRule::Cumulative,
            cash_sweep: SweepConflictRule::MaxFraction,
            cash_trap: SweepConflictRule::MaxFraction,
            accelerate_maturity: MaturityConflictRule::EarliestDate,
        },
    };
    let engine = CovenantEngine::from_template(&template).unwrap();
    let metrics = HashMapMetricSource::from_pairs([
        ("debt_to_ebitda", CovenantValue::Scalar(4.0)),
        ("ebitda", CovenantValue::Scalar(100.0)),
        ("interest_coverage", CovenantValue::Scalar(2.5)),
        ("interest", CovenantValue::Scalar(40.0)),
        ("fixed_charge_coverage", CovenantValue::Scalar(1.5)),
        ("fixed_charges", CovenantValue::Scalar(50.0)),
        ("capex", CovenantValue::Decimal(dec!(20))),
    ])
    .unwrap();
    let reports = engine
        .evaluate(&metrics, date(2024, 3, 31), CovenantScope::Maintenance)
        .unwrap();
    let table = reports_table(reports.iter().map(|(k, v)| (k.as_str(), v))).unwrap();
    assert_eq!(table.get_columns()[0].name, "covenant");
    assert_eq!(reports.len(), 4);

    let breach = FutureBreach {
        covenant_id: "lev".into(),
        covenant_description: "Debt/EBITDA <= 5.00x".into(),
        breach_date: date(2024, 6, 30),
        outcome: CovenantOutcome::Breached,
        projected_value: Some(CovenantValue::Scalar(5.5)),
        threshold: CovenantValue::Scalar(5.0),
        threshold_source: ThresholdSource::Static,
        headroom: Some(-0.1),
        headroom_raw: Some(CovenantValue::Scalar(-0.5)),
        headroom_overflow: None,
        indeterminate_reason: None,
        breach_probability: Some(1.0),
        breach_probability_stderr: Some(0.0),
        sampling_endpoint_flag: None,
        inclusion_reasons: vec![BreachInclusionReason::BaseCaseBreach],
    };
    let breach_table = FutureBreach::to_table([&breach]).unwrap();
    assert_eq!(breach_table.get_columns().len(), 12);
}
