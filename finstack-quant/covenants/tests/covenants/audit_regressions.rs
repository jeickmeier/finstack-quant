//! Regression coverage for effective terms, execution progress, and forecast contracts.

use finstack_quant_core::dates::{Date, PeriodId, Tenor};
use finstack_quant_covenants::*;
use rust_decimal_macros::dec;
use time::macros::date;

fn leverage() -> CovenantSpec {
    CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.5 },
            "leverage",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "leverage",
    )
    .with_denominator_metric("ebitda")
}

fn source(value: f64) -> HashMapMetricSource {
    HashMapMetricSource::from_pairs([("leverage", value), ("ebitda", 100.0)]).unwrap()
}

fn engine(spec: CovenantSpec) -> CovenantEngine {
    CovenantEngine::new(vec![spec])
}

#[test]
fn window_breach_retains_cure_and_consequences_after_window_expires() {
    let mut window_spec = leverage();
    window_spec
        .covenant
        .consequences
        .push(CovenantConsequence::RateIncrease {
            bp_increase: dec!(200),
        });
    let mut eng = engine(leverage());
    eng.add_window(CovenantWindow {
        start: date!(2026 - 01 - 01),
        end: date!(2026 - 03 - 31),
        covenants: vec![window_spec],
    });
    eng.evaluate_and_track(
        &source(5.0),
        date!(2026 - 03 - 31),
        TrackingScope::Maintenance,
    )
    .unwrap();
    assert_eq!(
        eng.breach_history[0].cure_deadline(),
        Some(date!(2026 - 04 - 30))
    );
    eng.specs.clear();
    eng.windows.clear();
    assert_eq!(
        eng.breach_history[0].consequences,
        vec![CovenantConsequence::RateIncrease {
            bp_increase: dec!(200)
        }]
    );
}

#[test]
fn window_only_breach_has_cure_deadline() {
    let mut eng = CovenantEngine::new(Vec::new());
    eng.add_window(CovenantWindow {
        start: date!(2026 - 01 - 01),
        end: date!(2026 - 12 - 31),
        covenants: vec![leverage()],
    });
    eng.evaluate_and_track(
        &source(5.0),
        date!(2026 - 03 - 31),
        TrackingScope::Maintenance,
    )
    .unwrap();
    assert_eq!(
        eng.breach_history[0].cure_deadline(),
        Some(date!(2026 - 04 - 30))
    );
}

#[test]
fn non_testing_reports_do_not_cure_breaches() {
    let mut spec = leverage();
    spec.covenant.springing_condition = Some(SpringingCondition {
        metric_id: "utilization".into(),
        test: ThresholdTest::Minimum(CovenantValue::Scalar(0.35)),
    });
    let mut eng = engine(spec);
    eng.evaluate_and_track(
        &HashMapMetricSource::from_pairs([
            ("leverage", 5.0),
            ("ebitda", 100.0),
            ("utilization", 0.5),
        ])
        .unwrap(),
        date!(2026 - 03 - 31),
        TrackingScope::Maintenance,
    )
    .unwrap();
    eng.evaluate_and_track(
        &HashMapMetricSource::from_pairs([("utilization", 0.1)]).unwrap(),
        date!(2026 - 04 - 01),
        TrackingScope::Maintenance,
    )
    .unwrap();
    assert!(!eng.breach_history[0].is_cured());
    eng.add_waiver(CovenantWaiver {
        covenant_id: "leverage".into(),
        effective_date: date!(2026 - 04 - 02),
        expiry_date: None,
        amended_threshold: None,
        description: "waive future tests".into(),
    });
    eng.evaluate_and_track(
        &HashMapMetricSource::default(),
        date!(2026 - 04 - 02),
        TrackingScope::Maintenance,
    )
    .unwrap();
    assert!(!eng.breach_history[0].is_cured());
}

#[test]
fn incurrence_requires_explicit_tracking_scope_and_action_evidence() {
    let mut spec = leverage();
    spec.covenant.scope = CovenantScope::Incurrence;
    let mut eng = engine(spec);
    assert!(
        eng.evaluate_and_track(
            &source(5.0),
            date!(2026 - 03 - 31),
            TrackingScope::Maintenance
        )
        .unwrap()
        .is_empty()
    );
    assert!(eng.breach_history.is_empty());
    eng.evaluate_and_track(
        &source(5.0),
        date!(2026 - 03 - 31),
        TrackingScope::Incurrence(IncurrenceAction {
            action_id: "tx-1".into(),
            occurrence_date: date!(2026 - 03 - 31),
        }),
    )
    .unwrap();
    assert_eq!(eng.breach_history.len(), 1);
    assert_eq!(eng.breach_history[0].action_id.as_deref(), Some("tx-1"));
}

#[test]
fn validation_rejects_invalid_triggers_consequences_and_overlapping_waivers() {
    let mut spec = leverage();
    spec.covenant.springing_condition = Some(SpringingCondition {
        metric_id: "utilization".into(),
        test: ThresholdTest::Minimum(CovenantValue::Scalar(f64::NAN)),
    });
    assert!(engine(spec).validate().is_err());
    for consequence in [
        CovenantConsequence::RateIncrease {
            bp_increase: dec!(-1),
        },
        CovenantConsequence::CashSweep {
            sweep_fraction: dec!(1.5),
        },
        CovenantConsequence::CashTrap {
            reserve_id: None,
            trap_fraction: dec!(0),
        },
    ] {
        let mut spec = leverage();
        spec.covenant.consequences.push(consequence);
        assert!(engine(spec).validate().is_err());
    }
    let mut eng = engine(leverage());
    for effective_date in [date!(2026 - 01 - 01), date!(2026 - 02 - 01)] {
        eng.add_waiver(CovenantWaiver {
            covenant_id: "leverage".into(),
            effective_date,
            expiry_date: None,
            amended_threshold: Some(CovenantValue::Scalar(6.0)),
            description: String::new(),
        });
    }
    assert!(eng.validate().is_err());
}

#[test]
fn cure_date_overflow_leaves_history_unchanged() {
    let mut eng = engine(leverage());
    assert!(
        eng.evaluate_and_track(&source(5.0), Date::MAX, TrackingScope::Maintenance)
            .is_err()
    );
    assert!(eng.breach_history.is_empty());
}

fn periods() -> Vec<PeriodId> {
    vec![
        PeriodId::day(2026, 90).unwrap(),
        PeriodId::day(2026, 181).unwrap(),
    ]
}

fn dated_series() -> DatedMetricSeries {
    let row = |date| DatedMetrics {
        date,
        is_actual: Some(false),
        metrics: [
            ("leverage".to_string(), CovenantValue::Scalar(5.0)),
            (
                "net_debt_to_ebitda".to_string(),
                CovenantValue::Scalar(-1.0),
            ),
            ("ebitda".to_string(), CovenantValue::Scalar(50.0)),
        ]
        .into_iter()
        .collect(),
    };
    DatedMetricSeries::new(vec![row(date!(2026 - 03 - 31)), row(date!(2026 - 06 - 30))]).unwrap()
}

#[test]
fn net_cash_passes_but_non_positive_denominator_is_indeterminate() {
    let spec = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxNetDebtToEbitda { threshold: 4.5 },
            "net",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "net_debt_to_ebitda",
    )
    .with_denominator_metric("ebitda");
    let eng = engine(spec.clone());
    let metrics_ok =
        HashMapMetricSource::from_pairs([("net_debt_to_ebitda", -1.0), ("ebitda", 50.0)]).unwrap();
    let report_ok = &eng
        .evaluate(
            &metrics_ok,
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["net"];
    assert_eq!(report_ok.outcome, CovenantOutcome::Passed);
    assert_eq!(report_ok.headroom, Some(1.2222222222222223));

    for earnings in [-50.0, 0.0, -0.0] {
        let metrics =
            HashMapMetricSource::from_pairs([("net_debt_to_ebitda", -1.0), ("ebitda", earnings)])
                .unwrap();
        let report = &eng
            .evaluate(&metrics, date!(2026 - 03 - 31), CovenantScope::Maintenance)
            .unwrap()["net"];
        assert_eq!(report.outcome, CovenantOutcome::Indeterminate);
        assert_eq!(report.passed(), None);
        assert_eq!(
            report.indeterminate_reason,
            Some(IndeterminateReason::NonPositiveDenominator)
        );
        assert_eq!(report.actual_value, None);
        assert_eq!(report.headroom, None);
        assert_eq!(report.headroom_raw, None);
    }
    let missing_denom = HashMapMetricSource::from_pairs([("net_debt_to_ebitda", -1.0)]).unwrap();
    let incomplete = &eng
        .evaluate(
            &missing_denom,
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["net"];
    assert_eq!(incomplete.outcome, CovenantOutcome::Incomplete);

    let forecast = forecast_covenant(
        &spec,
        &dated_series(),
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .unwrap();
    assert_eq!(forecast.breach_probability, vec![Some(0.0), Some(0.0)]);
    assert_eq!(forecast.headroom, [Some(1.2222222222222223); 2]);
}

#[test]
fn forecasts_respect_windows_waivers_and_inactivity() {
    let mut eng = CovenantEngine::new(Vec::new());
    eng.add_window(CovenantWindow {
        start: date!(2026 - 01 - 01),
        end: date!(2026 - 12 - 31),
        covenants: vec![leverage()],
    });
    let det = CovenantForecastConfig::deterministic(CovenantScope::Maintenance);
    assert_eq!(
        forecast_breaches_generic(&eng, &dated_series(), &periods(), det.clone())
            .unwrap()
            .breaches
            .len(),
        2
    );
    eng.add_waiver(CovenantWaiver {
        covenant_id: "leverage".into(),
        effective_date: date!(2026 - 01 - 01),
        expiry_date: Some(date!(2026 - 03 - 31)),
        amended_threshold: Some(CovenantValue::Scalar(6.0)),
        description: String::new(),
    });
    let batch = forecast_breaches_generic(&eng, &dated_series(), &periods(), det.clone()).unwrap();
    assert_eq!(batch.breaches.len(), 1);
    assert_eq!(batch.breaches[0].breach_date, date!(2026 - 06 - 30));
    assert_eq!(batch.coverage.len(), 2);
    assert_eq!(
        batch.coverage[0].threshold_source,
        Some(ThresholdSource::Amendment)
    );
    assert_eq!(batch.coverage[0].outcome, CovenantOutcome::Passed);

    let mut inactive = leverage();
    inactive.covenant.is_active = false;
    inactive.metric_id = Some("missing".into());
    let forecast = forecast_covenant(&inactive, &dated_series(), det).unwrap();
    assert_eq!(
        forecast.outcomes,
        vec![CovenantOutcome::Inactive, CovenantOutcome::Inactive]
    );
    assert_eq!(forecast.projected_values, vec![None, None]);
    assert_eq!(forecast.breach_probability, vec![None, None]);
}

#[test]
fn stochastic_cutoff_never_hides_base_case_breaches() {
    let config = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.5,
            reference_date: date!(2025 - 03 - 31),
        },
        Some(0.99),
    )
    .unwrap();
    let batch = forecast_breaches_generic(&engine(leverage()), &dated_series(), &periods(), config)
        .unwrap();
    assert_eq!(batch.breaches.len(), 2);
    assert_eq!(batch.breaches[0].breach_date, date!(2026 - 03 - 31));
    assert_eq!(
        batch.breaches[0].inclusion_reasons,
        vec![BreachInclusionReason::BaseCaseBreach]
    );
    assert_eq!(batch.breaches[1].breach_date, date!(2026 - 06 - 30));
    assert!((batch.breaches[0].breach_probability.unwrap() - 0.48439686190753717).abs() < 1e-12);
    assert!((batch.breaches[1].breach_probability.unwrap() - 0.4638474352778487).abs() < 1e-12);
}

#[test]
fn forecast_rejects_reversed_dates_future_reference_and_one_independent_sample() {
    let mut dates = periods();
    dates.reverse();
    assert!(
        forecast_breaches_generic(
            &engine(leverage()),
            &dated_series(),
            &dates,
            CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
        )
        .is_err()
    );
    for (count, antithetic) in [(1, false), (2, true), (3, true)] {
        let err = CovenantForecastConfig::new(
            CovenantScope::Maintenance,
            ForecastMode::MonteCarlo {
                volatility: 0.2,
                reference_date: date!(2025 - 12 - 31),
                num_paths: count,
                seed: 42,
                antithetic,
            },
            Some(0.05),
        )
        .expect_err("invalid MC count must fail");
        assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
    }
    let config = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.2,
            reference_date: date!(2027 - 01 - 01),
        },
        Some(0.05),
    )
    .unwrap();
    let err = forecast_covenant(&leverage(), &dated_series(), config)
        .expect_err("reference date after forecast dates must fail");
    assert!(err.to_string().contains("on or after reference_date"));
}

#[test]
fn threshold_test_labels_round_trip_and_reject_unknown_labels() {
    for (label, test) in [
        (
            "maximum",
            ThresholdTest::Maximum(CovenantValue::Scalar(0.75)),
        ),
        (
            "minimum",
            ThresholdTest::Minimum(CovenantValue::Scalar(0.75)),
        ),
    ] {
        assert_eq!(ThresholdTest::new(label, 0.75).expect("known label"), test);
        assert_eq!(
            (test.label(), test.value()),
            (label, CovenantValue::Scalar(0.75))
        );
        let wire = serde_json::to_value(test).expect("serialize test");
        assert_eq!(wire, serde_json::json!({ "kind": label, "value": 0.75 }));
    }
    assert!(matches!(
        ThresholdTest::new("Maximum", 0.75).unwrap_err(),
        finstack_quant_core::Error::Validation(_)
    ));
}

#[test]
fn typed_evaluate_ignores_unread_nan_and_rejects_read_nan() {
    let eng = engine(leverage());
    let as_of = date!(2025 - 03 - 31);
    let unread_nan = HashMapMetricSource::from_pairs([
        ("leverage", 3.0),
        ("ebitda", 100.0),
        ("unused", f64::NAN),
    ])
    .unwrap();
    let reports = eng
        .evaluate(&unread_nan, as_of, CovenantScope::Maintenance)
        .expect("unread NaN is ignored");
    assert_eq!(reports["leverage"].outcome, CovenantOutcome::Passed);

    let read_nan = source(f64::NAN);
    let err = eng
        .evaluate(&read_nan, as_of, CovenantScope::Maintenance)
        .expect_err("NaN read");
    assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
}
