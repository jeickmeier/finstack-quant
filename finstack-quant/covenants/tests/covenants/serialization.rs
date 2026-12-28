//! Roundtrip serialization, strict duplicate-key admission, and cross-field validation tests.

use finstack_quant_core::config::{FinstackConfig, RoundingMode, results_meta};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_covenants::{
    BatchCovenantForecast, BoundKind, BreachInclusionReason, ComparisonRounding,
    ConsequenceApplication, ConsequenceApplicationOutcome, ConsequenceConflictPolicy, Covenant,
    CovenantBreach, CovenantConsequence, CovenantEngine, CovenantForecast, CovenantForecastConfig,
    CovenantOutcome, CovenantReport, CovenantScope, CovenantSpec, CovenantType, CovenantValue,
    CovenantWindow, CureBasis, CureRecord, CureRule, DatedCovenantReports, DatedMetrics,
    ForecastCoverageEntry, ForecastMode, FutureBreach, HeadroomOverflow, IndeterminateReason,
    MaturityConflictRule, MonteCarloSamplingMeta, RateConflictRule, ReportCureStatus,
    SamplingEndpointFlag, SpringingCondition, SweepConflictRule, ThresholdSchedule,
    ThresholdSource, ThresholdTest,
};
use rust_decimal_macros::dec;
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(
        year,
        Month::try_from(month).expect("Valid month (1-12)"),
        day,
    )
    .expect("Valid test date")
}

fn roundtrip<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_string_pretty(value).expect("serialize to JSON");
    serde_json::from_str(&json).expect("deserialize from JSON")
}

fn valid_report() -> CovenantReport {
    CovenantReport {
        covenant_id: "max_lev".to_string(),
        covenant_type: "Debt/EBITDA <= 4.00x".to_string(),
        as_of: date(2025, 3, 31),
        scope: CovenantScope::Maintenance,
        outcome: CovenantOutcome::Breached,
        is_actual: Some(true),
        actual_value: Some(CovenantValue::Scalar(5.2)),
        threshold: Some(CovenantValue::Scalar(4.0)),
        threshold_source: Some(ThresholdSource::Static),
        headroom: Some(-0.30),
        headroom_raw: Some(CovenantValue::Scalar(-1.2)),
        headroom_overflow: None,
        indeterminate_reason: None,
        missing_metric: None,
        cure_status: None,
        applied_rounding: None,
        source_id: Some("run-1".to_string()),
        meta: None,
        details: Some("Exceeded by 1.2x".to_string()),
    }
}

#[test]
fn covenant_report_roundtrip_preserves_provenance_without_fabricating_meta() {
    let report = valid_report();
    let json = report.to_json().expect("canonical json");
    let rt = CovenantReport::from_json(&json).expect("restore");
    assert_eq!(report, rt);
    assert_eq!(rt.meta, None);

    let mut stamped = report;
    let cfg = FinstackConfig::default();
    stamped.meta = Some(results_meta(&cfg));
    let rt_stamped = CovenantReport::from_json(&stamped.to_json().unwrap()).unwrap();
    assert_eq!(rt_stamped.meta, stamped.meta);
}

#[test]
fn covenant_type_all_variants_roundtrip() {
    let variants = vec![
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        CovenantType::MinInterestCoverage { threshold: 1.5 },
        CovenantType::MinFixedChargeCoverage { threshold: 1.25 },
        CovenantType::MinDscr { threshold: 1.2 },
        CovenantType::MaxTotalLeverage { threshold: 6.0 },
        CovenantType::MaxSeniorLeverage { threshold: 3.5 },
        CovenantType::MaxNetDebtToEbitda { threshold: 4.0 },
        CovenantType::MaxCapex {
            threshold: CovenantValue::Decimal(dec!(25000000.50)),
        },
        CovenantType::MinLiquidity {
            threshold: CovenantValue::Money(Money::from_decimal(dec!(10000000.25), Currency::USD)),
        },
        CovenantType::MinAssetCoverage { threshold: 1.1 },
        CovenantType::MaxLtv { threshold: 0.65 },
        CovenantType::MinDebtYield { threshold: 0.08 },
        CovenantType::Negative {
            restriction: "No additional secured debt".to_string(),
        },
        CovenantType::Affirmative {
            requirement: "Maintain insurance coverage".to_string(),
        },
        CovenantType::Custom {
            metric: "custom_liquidity_ratio".to_string(),
            test: ThresholdTest::Minimum(CovenantValue::Scalar(1.0)),
        },
        CovenantType::Basket {
            name: "general_debt_basket".to_string(),
            limit: CovenantValue::Decimal(dec!(100000000.01)),
        },
    ];
    for variant in variants {
        let rt = CovenantType::from_json(&variant.to_json().unwrap()).unwrap();
        assert_eq!(variant, rt);
    }
}

#[test]
fn cash_consequences_require_exact_decimal_fractions_and_reject_defaults() {
    let sweep = serde_json::json!({"kind": "cash_sweep", "sweep_fraction": "0.25"});
    assert_eq!(
        CovenantConsequence::from_json(&sweep.to_string()).unwrap(),
        CovenantConsequence::CashSweep {
            sweep_fraction: dec!(0.25),
        }
    );
    // Numeric JSON floats are rejected for DecimalWire fields.
    assert!(
        CovenantConsequence::from_json(r#"{"kind":"cash_sweep","sweep_fraction":0.25}"#).is_err()
    );
    // Omitted trap_fraction is rejected (no default 1.0).
    assert!(CovenantConsequence::from_json(r#"{"kind":"cash_trap"}"#).is_err());
    // Unknown field on unit variant is rejected.
    assert!(CovenantConsequence::from_json(r#"{"kind":"default","extra":1}"#).is_err());
    // Exact fractional bps preserved.
    let rate =
        CovenantConsequence::from_json(r#"{"kind":"rate_increase","bp_increase":"12.5"}"#).unwrap();
    assert_eq!(
        rate,
        CovenantConsequence::RateIncrease {
            bp_increase: dec!(12.5),
        }
    );
    assert_eq!(rate.rate_increase_decimal().unwrap(), dec!(0.00125));
}

#[test]
fn covenant_and_spec_require_all_operative_fields_on_wire() {
    let missing_cure = serde_json::json!({
        "covenant_type": {"kind": "max_debt_to_ebitda", "threshold": 4.5},
        "test_frequency": {"count": 3, "unit": "months"},
        "consequences": [],
        "is_active": true,
        "scope": "maintenance",
        "label": "lev"
    });
    assert!(Covenant::from_json(&missing_cure.to_string()).is_err());

    let mut null_cure = missing_cure.clone();
    null_cure["cure_period_days"] = serde_json::Value::Null;
    let parsed_null = Covenant::from_json(&null_cure.to_string()).unwrap();
    assert_eq!(parsed_null.cure_period_days, None);

    let mut explicit_cure = missing_cure;
    explicit_cure["cure_period_days"] = serde_json::json!(30);
    let parsed_explicit = Covenant::from_json(&explicit_cure.to_string()).unwrap();
    assert_eq!(parsed_explicit.cure_period_days, Some(30));

    let missing_template_cure = serde_json::json!({
        "label": "lev",
        "scope": "maintenance",
        "test_frequency": {"count": 3, "unit": "months"},
        "is_active": true,
        "consequences": []
    });
    assert!(
        serde_json::from_str::<finstack_quant_covenants::templates::TemplateCovenantTerms>(
            &missing_template_cure.to_string()
        )
        .is_err()
    );
    let mut null_template_cure = missing_template_cure;
    null_template_cure["cure_period_days"] = serde_json::Value::Null;
    let parsed_tpl: finstack_quant_covenants::templates::TemplateCovenantTerms =
        serde_json::from_str(&null_template_cure.to_string()).unwrap();
    assert_eq!(parsed_tpl.cure_period_days, None);

    let engine_schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../schemas/covenants/1/covenant_engine.schema.json"
    ))
    .unwrap();
    let cov_def = &engine_schema["$defs"]["Covenant"];
    let cov_required = cov_def["required"].as_array().unwrap();
    assert!(
        cov_required.iter().any(|v| v == "cure_period_days"),
        "Covenant schema must require cure_period_days"
    );
    assert!(
        cov_def["properties"]["cure_period_days"]["type"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "null"),
        "Covenant schema cure_period_days must allow null"
    );

    let template_schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../schemas/covenants/1/covenant_template.schema.json"
    ))
    .unwrap();
    let tpl_def = &template_schema["$defs"]["TemplateCovenantTerms"];
    let tpl_required = tpl_def["required"].as_array().unwrap();
    assert!(
        tpl_required.iter().any(|v| v == "cure_period_days"),
        "TemplateCovenantTerms schema must require cure_period_days"
    );
    assert!(
        tpl_def["properties"]["cure_period_days"]["type"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "null"),
        "TemplateCovenantTerms schema cure_period_days must allow null"
    );

    let missing_denom = CovenantSpec {
        covenant: Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.5 },
            "lev",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        metric_id: Some("debt_to_ebitda".into()),
        denominator_metric_id: None,
        threshold_schedule: None,
    };
    assert!(missing_denom.validate().is_err());
}

#[test]
fn forecast_config_requires_explicit_mode_and_cutoff() {
    assert!(CovenantForecastConfig::from_json("{}").is_err());
    assert!(
        CovenantForecastConfig::from_json(r#"{"scope":"maintenance","mode":{"kind":"deterministic"},"breach_probability_cutoff":0.05}"#)
            .is_err()
    );
    assert!(
        CovenantForecastConfig::from_json(
            r#"{"scope":"maintenance","mode":{"kind":"analytic","volatility":0.2,"reference_date":"2025-01-01"}}"#
        )
        .is_err()
    );
    let det = CovenantForecastConfig::from_json(
        r#"{"scope":"maintenance","mode":{"kind":"deterministic"}}"#,
    )
    .unwrap();
    assert_eq!(
        det,
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance)
    );

    let mc = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::MonteCarlo {
            volatility: 0.25,
            reference_date: date(2025, 1, 1),
            num_paths: 1000,
            seed: 42,
            antithetic: true,
        },
        Some(0.05),
    )
    .unwrap();
    let rt = CovenantForecastConfig::from_json(&mc.to_json().unwrap()).unwrap();
    assert_eq!(mc, rt);
}

#[test]
fn report_forecast_and_breach_validate_cross_field_consistency() {
    let mut bad_passed = valid_report();
    bad_passed.outcome = CovenantOutcome::Passed;
    bad_passed.indeterminate_reason = Some(IndeterminateReason::NonPositiveDenominator);
    assert!(bad_passed.validate().is_err());

    let mut bad_indet = valid_report();
    bad_indet.outcome = CovenantOutcome::Indeterminate;
    bad_indet.indeterminate_reason = Some(IndeterminateReason::NonPositiveDenominator);
    assert!(bad_indet.validate().is_err()); // actual_value still present
    bad_indet.actual_value = None;
    bad_indet.headroom = None;
    bad_indet.headroom_raw = None;
    assert!(bad_indet.validate().is_ok());

    let mut bad_overflow = valid_report();
    bad_overflow.headroom_overflow = Some(HeadroomOverflow::RelativeOnly);
    bad_overflow.headroom = Some(-0.1);
    assert!(bad_overflow.validate().is_err());

    let mut bad_cure = valid_report();
    bad_cure.cure_status = Some(ReportCureStatus {
        episode_id: "ep1".into(),
        breach_date: date(2025, 1, 1),
        cure_deadline: Some(date(2025, 1, 31)),
        in_cure_period: true, // as_of is 2025-03-31!
    });
    assert!(bad_cure.validate().is_err());

    let fc = CovenantForecast {
        covenant_id: "lev".into(),
        covenant_description: "Debt/EBITDA <= 5.00x".into(),
        effective_descriptions: vec!["Debt/EBITDA <= 5.00x".into(), "Debt/EBITDA <= 5.00x".into()],
        comparator: Some(BoundKind::AtMost),
        resolved_config: CovenantForecastConfig::new(
            CovenantScope::Maintenance,
            ForecastMode::MonteCarlo {
                volatility: 0.2,
                reference_date: date(2025, 1, 1),
                num_paths: 100,
                seed: 7,
                antithetic: true,
            },
            Some(0.05),
        )
        .unwrap(),
        sampling_meta: Some(MonteCarloSamplingMeta {
            executed_paths: 100,
            independent_samples: 50,
            antithetic: true,
        }),
        test_dates: vec![date(2025, 3, 31), date(2025, 6, 30)],
        outcomes: vec![CovenantOutcome::Passed, CovenantOutcome::Passed],
        projected_values: vec![
            Some(CovenantValue::Scalar(4.0)),
            Some(CovenantValue::Scalar(4.2)),
        ],
        thresholds: vec![
            Some(CovenantValue::Scalar(5.0)),
            Some(CovenantValue::Scalar(5.0)),
        ],
        threshold_sources: vec![Some(ThresholdSource::Static), Some(ThresholdSource::Static)],
        headroom: vec![Some(0.2), Some(0.16)],
        headroom_raw: vec![
            Some(CovenantValue::Scalar(1.0)),
            Some(CovenantValue::Scalar(0.8)),
        ],
        headroom_overflow: vec![None, None],
        indeterminate_reasons: vec![None, None],
        missing_metrics: vec![None, None],
        breach_probability: vec![Some(0.1), Some(0.0)],
        breach_probability_stderr: vec![Some(0.02), Some(0.0)],
        sampling_endpoint_flags: vec![
            Some(SamplingEndpointFlag::Interior),
            Some(SamplingEndpointFlag::ZeroHit),
        ],
        first_breach_date: None,
        min_headroom_date: Some(date(2025, 6, 30)),
        min_headroom_value: Some(0.16),
        min_headroom_raw_date: Some(date(2025, 6, 30)),
        min_headroom_raw_value: Some(CovenantValue::Scalar(0.8)),
    };
    assert!(fc.validate().is_ok());
    let mut bad_fc_meta = fc.clone();
    bad_fc_meta.sampling_meta = None;
    assert!(bad_fc_meta.validate().is_err());

    let mut bad_fc_row = fc.clone();
    bad_fc_row.projected_values[0] = None;
    assert!(bad_fc_row.validate().is_err());
    let mut bad_fc_thr = fc.clone();
    bad_fc_thr.thresholds[0] = None;
    bad_fc_thr.threshold_sources[0] = None;
    assert!(bad_fc_thr.validate().is_err());
    let mut bad_fc_indet = fc.clone();
    bad_fc_indet.indeterminate_reasons[0] = Some(IndeterminateReason::NonPositiveDenominator);
    assert!(bad_fc_indet.validate().is_err());
    let mut bad_fc_missing = fc.clone();
    bad_fc_missing.missing_metrics[0] = Some("ebitda".into());
    assert!(bad_fc_missing.validate().is_err());
    let mut bad_fc_breach = fc.clone();
    bad_fc_breach.outcomes[0] = CovenantOutcome::Breached;
    bad_fc_breach.projected_values[0] = None;
    assert!(bad_fc_breach.validate().is_err());
    let mut bad_fc_inactive = fc.clone();
    bad_fc_inactive.outcomes[0] = CovenantOutcome::Inactive;
    bad_fc_inactive.breach_probability[0] = None;
    bad_fc_inactive.breach_probability_stderr[0] = None;
    assert!(bad_fc_inactive.validate().is_err());

    let batch = BatchCovenantForecast {
        config: fc.resolved_config.clone(),
        sampling_meta: fc.sampling_meta,
        test_dates: fc.test_dates,
        coverage: vec![ForecastCoverageEntry {
            covenant_id: "lev".into(),
            test_date: date(2025, 3, 31),
            covenant_description: "Debt/EBITDA <= 5.00x".into(),
            outcome: CovenantOutcome::Passed,
            threshold: Some(CovenantValue::Scalar(5.0)),
            threshold_source: Some(ThresholdSource::Static),
            missing_metric: None,
            breach_probability: Some(0.1),
            breach_probability_stderr: Some(0.02),
            sampling_endpoint_flag: Some(SamplingEndpointFlag::Interior),
        }],
        breaches: vec![FutureBreach {
            covenant_id: "lev".into(),
            covenant_description: "Debt/EBITDA <= 5.00x".into(),
            breach_date: date(2025, 3, 31),
            outcome: CovenantOutcome::Passed,
            projected_value: Some(CovenantValue::Scalar(4.0)),
            threshold: CovenantValue::Scalar(5.0),
            threshold_source: ThresholdSource::Static,
            headroom: Some(0.2),
            headroom_raw: Some(CovenantValue::Scalar(1.0)),
            headroom_overflow: None,
            indeterminate_reason: None,
            breach_probability: Some(0.1),
            breach_probability_stderr: Some(0.02),
            sampling_endpoint_flag: Some(SamplingEndpointFlag::Interior),
            inclusion_reasons: vec![BreachInclusionReason::ProbabilityAlert],
        }],
    };
    assert_eq!(
        BatchCovenantForecast::from_json(&batch.to_json().unwrap()).unwrap(),
        batch
    );

    let mut bad_alert = batch.breaches[0].clone();
    bad_alert.breach_probability = Some(0.0);
    assert!(bad_alert.validate().is_err());
}

#[test]
fn canonical_json_preserves_exact_decimal_and_semantic_array_order() {
    let eng = CovenantEngine::new(vec![CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxCapex {
                threshold: CovenantValue::Decimal(dec!(100000000.01)),
            },
            "capex_cap",
            CovenantScope::Maintenance,
            Tenor::annual(),
            true,
            Some(30),
        )
        .with_consequence(CovenantConsequence::DrawStop)
        .with_consequence(CovenantConsequence::BlockDistributions)
        .with_comparison_rounding(ComparisonRounding {
            scale: 2,
            mode: RoundingMode::Bankers,
        }),
        "capex",
    )]);
    let canonical = eng.to_json().unwrap();
    assert!(canonical.contains(r#""100000000.01""#));
    let draw_pos = canonical.find(r#""draw_stop""#).unwrap();
    let block_pos = canonical.find(r#""block_distributions""#).unwrap();
    assert!(draw_pos < block_pos);
    let rt = CovenantEngine::from_json(&canonical).unwrap();
    assert_eq!(rt, eng);
}

#[test]
fn breach_and_schedule_and_dated_rows_roundtrip_strictly() {
    // 1. Valid numerical cure within deadline with no post-cure consequence applications.
    let cured_breach = CovenantBreach {
        episode_id: "maintenance:max_lev:2025-03-31".into(),
        covenant_id: "max_lev".into(),
        scope: CovenantScope::Maintenance,
        action_id: None,
        covenant_type: "Debt/EBITDA <= 5.00x".into(),
        bound_kind: Some(BoundKind::AtMost),
        breach_date: date(2025, 3, 31),
        actual_value: Some(CovenantValue::Scalar(5.5)),
        threshold: Some(CovenantValue::Scalar(5.0)),
        threshold_source: Some(ThresholdSource::Static),
        indeterminate_reason: None,
        applied_rounding: None,
        cure_rule: CureRule::NumericalRecovery {
            cure_period_days: 30,
            deadline: date(2025, 4, 30),
        },
        cure: Some(CureRecord {
            cured_date: date(2025, 4, 20),
            basis: CureBasis::NumericalRecovery,
            observed_value: Some(CovenantValue::Scalar(4.8)),
            evidence: "Q1 cure certificate".into(),
        }),
        consequences: vec![CovenantConsequence::DrawStop],
        consequence_applications: Vec::new(),
    };
    assert_eq!(
        CovenantBreach::from_json(&cured_breach.to_json().unwrap()).unwrap(),
        cured_breach
    );

    // 2. Valid consequence application followed by a later documented cure.
    let applied_then_cured = CovenantBreach {
        cure: Some(CureRecord {
            cured_date: date(2025, 5, 15),
            basis: CureBasis::DocumentedCure,
            observed_value: None,
            evidence: "Lender cure confirmation".into(),
        }),
        consequence_applications: vec![ConsequenceApplication {
            episode_id: "maintenance:max_lev:2025-03-31".into(),
            action_index: 0,
            instrument_id: "rcf-1".into(),
            applied_date: date(2025, 5, 1),
            consequence: CovenantConsequence::DrawStop,
            outcome: ConsequenceApplicationOutcome::Applied,
        }],
        ..cured_breach.clone()
    };
    assert_eq!(
        CovenantBreach::from_json(&applied_then_cured.to_json().unwrap()).unwrap(),
        applied_then_cured
    );

    // Post-cure consequence application rejected on strict JSON restore.
    let mut post_cure = cured_breach;
    post_cure
        .consequence_applications
        .push(ConsequenceApplication {
            episode_id: "maintenance:max_lev:2025-03-31".into(),
            action_index: 0,
            instrument_id: "rcf-1".into(),
            applied_date: date(2025, 5, 1),
            consequence: CovenantConsequence::DrawStop,
            outcome: ConsequenceApplicationOutcome::Applied,
        });
    assert!(CovenantBreach::from_json(&serde_json::to_string(&post_cure).unwrap()).is_err());

    // Non-monotonic consequence application dates rejected.
    let non_monotonic = CovenantBreach {
        consequences: vec![
            CovenantConsequence::DrawStop,
            CovenantConsequence::BlockDistributions,
        ],
        consequence_applications: vec![
            ConsequenceApplication {
                episode_id: "maintenance:max_lev:2025-03-31".into(),
                action_index: 0,
                instrument_id: "rcf-1".into(),
                applied_date: date(2025, 5, 2),
                consequence: CovenantConsequence::DrawStop,
                outcome: ConsequenceApplicationOutcome::Applied,
            },
            ConsequenceApplication {
                episode_id: "maintenance:max_lev:2025-03-31".into(),
                action_index: 1,
                instrument_id: "rcf-1".into(),
                applied_date: date(2025, 5, 1),
                consequence: CovenantConsequence::BlockDistributions,
                outcome: ConsequenceApplicationOutcome::Applied,
            },
        ],
        cure: None,
        ..applied_then_cured
    };
    assert!(CovenantBreach::from_json(&serde_json::to_string(&non_monotonic).unwrap()).is_err());

    let sched = ThresholdSchedule::new(vec![
        (date(2025, 1, 1), CovenantValue::Decimal(dec!(10.50))),
        (date(2025, 7, 1), CovenantValue::Decimal(dec!(9.25))),
    ])
    .unwrap();
    assert_eq!(
        ThresholdSchedule::from_json(&sched.to_json().unwrap()).unwrap(),
        sched
    );
    assert!(
        ThresholdSchedule::new(vec![
            (date(2025, 1, 1), CovenantValue::Decimal(dec!(10.0))),
            (date(2025, 7, 1), CovenantValue::Scalar(9.0)),
        ])
        .is_err()
    );

    let row = DatedMetrics::from_json(
        r#"{"date":"2026-03-31","is_actual":false,"metrics":{"debt_to_ebitda":4.0}}"#,
    )
    .unwrap();
    assert_eq!(row.is_actual, Some(false));
    assert!(
        DatedMetrics::from_json(r#"{"date":"2026-03-31","metrics":{"a":1.0,"a":2.0}}"#).is_err()
    );

    let empty_reports: DatedCovenantReports = roundtrip(&DatedCovenantReports {
        as_of: date(2026, 3, 31),
        is_actual: Some(false),
        reports: Default::default(),
    });
    assert!(empty_reports.validate().is_ok());

    let _ = (
        ConsequenceConflictPolicy {
            rate_increase: RateConflictRule::Cumulative,
            cash_sweep: SweepConflictRule::MaxFraction,
            cash_trap: SweepConflictRule::MaxFraction,
            accelerate_maturity: MaturityConflictRule::EarliestDate,
        },
        SpringingCondition {
            metric_id: "util".into(),
            test: ThresholdTest::Minimum(CovenantValue::Scalar(0.35)),
        },
        CovenantWindow {
            start: date(2025, 1, 1),
            end: date(2025, 6, 30),
            covenants: Vec::new(),
        },
    );
}
