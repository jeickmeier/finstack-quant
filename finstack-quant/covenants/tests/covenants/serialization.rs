//! Roundtrip serialization tests for covenant types.

use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_covenants::{
    BoundKind, Covenant, CovenantBreach, CovenantConsequence, CovenantEngine, CovenantForecast,
    CovenantForecastConfig, CovenantMetricId, CovenantReport, CovenantScope, CovenantSpec,
    CovenantType, CovenantWindow, FutureBreach, SpringingCondition, ThresholdSchedule,
    ThresholdTest,
};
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

#[test]
fn covenant_report_roundtrip() {
    let report = CovenantReport::failed("Debt/EBITDA <= 4.00")
        .with_actual(5.2)
        .with_threshold(4.0)
        .with_details("Exceeded by 1.2x")
        .with_headroom(-0.30);

    let rt = roundtrip(&report);
    assert_eq!(report, rt);
}

#[test]
fn covenant_report_passed_roundtrip() {
    let report = CovenantReport::passed("Interest Coverage >= 1.50x")
        .with_actual(2.0)
        .with_threshold(1.5)
        .with_headroom(0.33);

    let rt = roundtrip(&report);
    assert_eq!(report, rt);
}

#[test]
fn covenant_type_all_variants_roundtrip() {
    let variants = vec![
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        CovenantType::MinInterestCoverage { threshold: 1.5 },
        CovenantType::MinFixedChargeCoverage { threshold: 1.25 },
        CovenantType::MaxTotalLeverage { threshold: 6.0 },
        CovenantType::MaxSeniorLeverage { threshold: 3.5 },
        CovenantType::MinAssetCoverage { threshold: 1.1 },
        CovenantType::Negative {
            restriction: "No additional secured debt".to_string(),
        },
        CovenantType::Affirmative {
            requirement: "Maintain insurance coverage".to_string(),
        },
        CovenantType::Custom {
            metric: "custom_liquidity_ratio".to_string(),
            test: ThresholdTest::Minimum(1.0),
        },
        CovenantType::Basket {
            name: "general_debt_basket".to_string(),
            limit: 100_000_000.0,
        },
    ];

    for variant in variants {
        let rt = roundtrip(&variant);
        assert_eq!(variant, rt, "Failed for variant: {:?}", variant);
    }
}

#[test]
fn cash_consequences_reject_percentage_keys_including_defaulted_traps() {
    for (variant, key, stale) in [
        ("cash_trap", "trap_fraction", "trap_percentage"),
        ("cash_sweep", "sweep_fraction", "sweep_percentage"),
    ] {
        let wire = serde_json::json!({(variant): {(key): 0.05}});
        let value: CovenantConsequence = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(value).unwrap(), wire);
        let retired = serde_json::json!({(variant): {(stale): 0.05}});
        assert!(serde_json::from_value::<CovenantConsequence>(retired).is_err());
    }
}

#[test]
fn covenant_consequence_all_variants_roundtrip() {
    let variants = vec![
        CovenantConsequence::Default,
        CovenantConsequence::RateIncrease { bp_increase: 150.0 },
        CovenantConsequence::CashSweep {
            sweep_fraction: 0.75,
        },
        CovenantConsequence::BlockDistributions,
        CovenantConsequence::RequireCollateral {
            description: "Pledge additional real estate".to_string(),
        },
        CovenantConsequence::AccelerateMaturity {
            new_maturity: date(2025, 6, 30),
        },
    ];

    for variant in variants {
        let rt = roundtrip(&variant);
        assert_eq!(variant, rt, "Failed for variant: {:?}", variant);
    }
}

#[test]
fn springing_condition_roundtrip() {
    let condition = SpringingCondition {
        metric_id: CovenantMetricId::from("revolver_utilization"),
        test: ThresholdTest::Minimum(0.35),
    };

    let rt = roundtrip(&condition);
    assert_eq!(condition, rt);
}

#[test]
fn covenant_roundtrip() {
    let covenant = Covenant::new(
        CovenantType::MaxDebtToEbitda { threshold: 5.0 },
        "max_debt_ebitda",
    )
    .with_test_frequency(Tenor::quarterly())
    .with_cure_period(Some(30))
    .with_consequence(CovenantConsequence::RateIncrease { bp_increase: 100.0 })
    .with_consequence(CovenantConsequence::BlockDistributions)
    .with_scope(CovenantScope::Maintenance)
    .with_springing_condition(SpringingCondition {
        metric_id: CovenantMetricId::from("utilization"),
        test: ThresholdTest::Minimum(0.5),
    });

    let rt = roundtrip(&covenant);
    assert_eq!(covenant, rt);
}

#[test]
fn covenant_spec_roundtrip() {
    let spec = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinInterestCoverage { threshold: 1.5 },
            "min_interest_coverage",
        )
        .with_test_frequency(Tenor::quarterly()),
        CovenantMetricId::from("interest_coverage"),
    );

    let rt = roundtrip(&spec);
    assert_eq!(spec.covenant, rt.covenant);
    assert_eq!(spec.metric_id, rt.metric_id);
}

#[test]
fn covenant_window_roundtrip() {
    let window = CovenantWindow {
        start: date(2025, 1, 1),
        end: date(2025, 6, 30),
        covenants: vec![CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::Custom {
                    metric: "liquidity".to_string(),
                    test: ThresholdTest::Minimum(1.0),
                },
                "custom",
            )
            .with_test_frequency(Tenor::quarterly()),
            CovenantMetricId::from("liquidity"),
        )],
    };

    let rt = roundtrip(&window);
    assert_eq!(window.start, rt.start);
    assert_eq!(window.end, rt.end);
    assert_eq!(window.covenants.len(), rt.covenants.len());
}

#[test]
fn covenant_breach_roundtrip() {
    let breach = CovenantBreach {
        covenant_id: "max_debt_ebitda".to_string(),
        covenant_type: "Debt/EBITDA <= 5.00".to_string(),
        breach_date: date(2025, 3, 31),
        actual_value: Some(5.5),
        threshold: Some(5.0),
        cure_deadline: Some(date(2025, 4, 30)),
        is_cured: false,
        consequences: vec![
            CovenantConsequence::RateIncrease { bp_increase: 100.0 },
            CovenantConsequence::BlockDistributions,
        ],
        applied_consequences: vec![
            CovenantConsequence::RateIncrease { bp_increase: 100.0 },
            CovenantConsequence::BlockDistributions,
        ],
    };

    let rt = roundtrip(&breach);
    assert_eq!(breach, rt);
}

#[test]
fn covenant_engine_roundtrip() {
    let mut engine = CovenantEngine::default();

    engine.add_spec(CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 5.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(Tenor::quarterly())
        .with_consequence(CovenantConsequence::Default),
        CovenantMetricId::from("debt_to_ebitda"),
    ));

    engine.add_window(CovenantWindow {
        start: date(2025, 1, 1),
        end: date(2025, 12, 31),
        covenants: vec![CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinInterestCoverage { threshold: 1.25 },
                "min_interest_coverage",
            )
            .with_test_frequency(Tenor::quarterly()),
            CovenantMetricId::from("interest_coverage"),
        )],
    });

    engine.breach_history.push(CovenantBreach {
        covenant_id: "max_debt_ebitda".to_string(),
        covenant_type: "Test Breach".to_string(),
        breach_date: date(2025, 2, 28),
        actual_value: Some(6.0),
        threshold: Some(5.0),
        cure_deadline: None,
        is_cured: true,
        consequences: vec![],
        applied_consequences: vec![],
    });

    let rt = roundtrip(&engine);
    assert_eq!(engine.specs.len(), rt.specs.len());
    assert_eq!(engine.windows.len(), rt.windows.len());
    assert_eq!(engine.breach_history.len(), rt.breach_history.len());
    assert_eq!(engine.breach_history[0], rt.breach_history[0]);
}

#[test]
fn validate_engine_json_rejects_unknown_top_level_and_nested_fields() {
    let top_level_typo = serde_json::json!({
        "specs": [],
        "breach_history": [],
        "windows": [],
        "waviers": []
    })
    .to_string();
    assert!(serde_json::from_str::<CovenantEngine>(&top_level_typo).is_err());

    let waiver_typo = serde_json::json!({
        "specs": [],
        "breach_history": [],
        "windows": [],
        "waivers": [{
            "covenant_id": "max_debt_ebitda",
            "effective_date": "2025-01-01",
            "expiry_dat": "2025-03-31",
            "amended_threshold": null,
            "description": "typo should fail"
        }]
    })
    .to_string();
    assert!(serde_json::from_str::<CovenantEngine>(&waiver_typo).is_err());
}

#[test]
fn validate_report_json_rejects_unknown_fields() {
    let report = serde_json::json!({
        "covenant_type": "Debt/EBITDA <= 5.00x",
        "passed": true,
        "surprise": true
    })
    .to_string();
    assert!(serde_json::from_str::<CovenantReport>(&report).is_err());
}

#[test]
fn validate_report_json_returns_core_canonical_order() {
    let report = r#"{
        "threshold": 4.0,
        "passed": true,
        "covenant_type": "Debt/EBITDA <= 5.00x",
        "actual_value": 3.5
    }"#;

    let parsed: CovenantReport = serde_json::from_str(report).expect("valid report");
    let canonical = String::from_utf8(
        finstack_quant_core::canonical::to_canonical_bytes(&parsed).expect("canonical report"),
    )
    .expect("canonical UTF-8");

    // `meta` is the default audit stamp filled in by `#[serde(default)]`; it
    // carries the library version, so render it rather than hard-coding it.
    let meta = String::from_utf8(
        finstack_quant_core::canonical::to_canonical_bytes(
            &finstack_quant_core::config::ResultsMeta::default(),
        )
        .expect("canonical meta"),
    )
    .expect("meta is UTF-8");

    assert_eq!(
        canonical,
        format!(
            r#"{{"actual_value":3.5,"covenant_type":"Debt/EBITDA <= 5.00x","details":null,"headroom":null,"meta":{meta},"passed":true,"threshold":4.0}}"#
        )
    );
}

#[test]
fn covenant_forecast_config_roundtrip() {
    let config = CovenantForecastConfig {
        scope: finstack_quant_covenants::CovenantScope::Maintenance,
        stochastic: true,
        num_paths: 10_000,
        volatility: Some(0.25),
        random_seed: Some(42),
        antithetic: true,
        reference_date: Some(date(2025, 1, 1)),
        breach_probability_threshold: 0.05,
    };

    let rt = roundtrip(&config);
    assert_eq!(config, rt);
}

#[test]
fn covenant_forecast_roundtrip() {
    let forecast = CovenantForecast {
        covenant_id: "Debt/EBITDA <= 5.00x".to_string(),
        covenant_description: "Debt/EBITDA <= 5.00x".to_string(),
        comparator: BoundKind::AtMost,
        test_dates: vec![date(2025, 3, 31), date(2025, 6, 30), date(2025, 9, 30)],
        projected_values: vec![Some(4.2), Some(4.5), Some(4.8)],
        thresholds: vec![5.0, 5.0, 5.0],
        headroom: vec![Some(0.16), Some(0.10), Some(0.04)],
        headroom_raw: vec![Some(0.8), Some(0.5), Some(0.2)],
        breach_probability: vec![0.0, 0.0, 0.0],
        breach_probability_stderr: vec![0.0, 0.0, 0.0],
        first_breach_date: None,
        min_headroom_date: Some(date(2025, 9, 30)),
        min_headroom_value: Some(0.04),
    };

    let rt = roundtrip(&forecast);
    assert_eq!(forecast, rt);
}

#[test]
fn covenant_forecast_with_breach_roundtrip() {
    let forecast = CovenantForecast {
        covenant_id: "Interest Coverage >= 1.50x".to_string(),
        covenant_description: "Interest Coverage >= 1.50x".to_string(),
        comparator: BoundKind::AtLeast,
        test_dates: vec![date(2025, 3, 31), date(2025, 6, 30)],
        projected_values: vec![Some(1.6), Some(1.3)],
        thresholds: vec![1.5, 1.5],
        headroom: vec![Some(0.067), Some(-0.133)],
        headroom_raw: vec![Some(0.1), Some(-0.2)],
        breach_probability: vec![0.05, 0.75],
        breach_probability_stderr: vec![0.0, 0.0],
        first_breach_date: Some(date(2025, 6, 30)),
        min_headroom_date: Some(date(2025, 6, 30)),
        min_headroom_value: Some(-0.133),
    };

    let rt = roundtrip(&forecast);
    assert_eq!(forecast, rt);
}

#[test]
fn covenant_forecast_nullable_values_roundtrip_as_json_null() {
    let forecast = CovenantForecast {
        covenant_id: "max_debt_ebitda".to_string(),
        covenant_description: "Debt/EBITDA <= 4.00x".to_string(),
        comparator: BoundKind::AtMost,
        test_dates: vec![date(2025, 3, 31)],
        projected_values: vec![None],
        thresholds: vec![4.0],
        headroom: vec![None],
        headroom_raw: vec![None],
        breach_probability: vec![1.0],
        breach_probability_stderr: vec![0.0],
        first_breach_date: Some(date(2025, 3, 31)),
        min_headroom_date: None,
        min_headroom_value: None,
    };

    let json = serde_json::to_string(&forecast).expect("serialize forecast");
    assert!(json.contains("\"projected_values\":[null]"));
    assert!(json.contains("\"headroom\":[null]"));
    let restored: CovenantForecast = serde_json::from_str(&json).expect("round-trip forecast");
    assert_eq!(restored, forecast);
}

#[test]
fn future_breach_roundtrip() {
    let breach = FutureBreach {
        covenant_id: "Senior Leverage <= 3.00x".to_string(),
        covenant_description: "Senior Leverage <= 3.00x".to_string(),
        breach_date: date(2025, 9, 30),
        projected_value: Some(3.5),
        threshold: 3.0,
        headroom: Some(-0.167),
        headroom_raw: Some(-0.5),
        breach_probability: 0.85,
    };

    let rt = roundtrip(&breach);
    assert_eq!(breach, rt);
}

#[test]
fn threshold_schedule_roundtrip() {
    let schedule = ThresholdSchedule::new(vec![
        (date(2025, 1, 1), 5.0),
        (date(2025, 7, 1), 4.75),
        (date(2026, 1, 1), 4.5),
        (date(2026, 7, 1), 4.25),
    ])
    .expect("valid threshold schedule");

    let rt = roundtrip(&schedule);
    assert_eq!(schedule, rt);
}

#[test]
fn threshold_schedule_deserialization_uses_constructor_validation() {
    let duplicate_entries = vec![(date(2025, 1, 1), 5.0), (date(2025, 1, 1), 4.5)];
    let json = serde_json::to_string(&duplicate_entries).expect("serialize duplicate entries");

    let error = serde_json::from_str::<ThresholdSchedule>(&json)
        .expect_err("duplicate effective dates must be rejected");

    assert!(error.to_string().contains("duplicate date"));
}

#[test]
fn complex_covenant_package_roundtrip() {
    let mut engine = CovenantEngine::default();

    // Leverage covenant with step-downs implied via multiple specs
    engine.add_spec(CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 5.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(Tenor::quarterly())
        .with_cure_period(Some(30))
        .with_consequence(CovenantConsequence::Default)
        .with_scope(CovenantScope::Maintenance),
        CovenantMetricId::from("debt_to_ebitda"),
    ));

    // Interest coverage covenant
    engine.add_spec(CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinInterestCoverage { threshold: 1.5 },
            "min_interest_coverage",
        )
        .with_test_frequency(Tenor::quarterly())
        .with_consequence(CovenantConsequence::RateIncrease { bp_increase: 100.0 })
        .with_consequence(CovenantConsequence::BlockDistributions),
        CovenantMetricId::from("interest_coverage"),
    ));

    // Springing covenant based on revolver utilization
    engine.add_spec(CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxSeniorLeverage { threshold: 3.0 },
            "max_senior_leverage",
        )
        .with_test_frequency(Tenor::quarterly())
        .with_springing_condition(SpringingCondition {
            metric_id: CovenantMetricId::from("revolver_utilization"),
            test: ThresholdTest::Minimum(0.35),
        }),
        CovenantMetricId::from("senior_leverage"),
    ));

    // Negative covenant
    engine.add_spec(CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::Negative {
                restriction: "No additional secured debt without consent".to_string(),
            },
            "negative",
        )
        .with_test_frequency(Tenor::annual())
        .with_scope(CovenantScope::Incurrence),
        CovenantMetricId::from("negative_debt_incurrence"),
    ));

    // Basket covenant
    engine.add_spec(CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::Basket {
                name: "permitted_investments".to_string(),
                limit: 50_000_000.0,
            },
            "basket",
        )
        .with_test_frequency(Tenor::quarterly()),
        CovenantMetricId::from("permitted_investments"),
    ));

    // Add some breach history
    engine.breach_history.push(CovenantBreach {
        covenant_id: "max_debt_ebitda".to_string(),
        covenant_type: "Debt/EBITDA <= 5.00".to_string(),
        breach_date: date(2024, 12, 31),
        actual_value: Some(5.2),
        threshold: Some(5.0),
        cure_deadline: Some(date(2025, 1, 30)),
        is_cured: true,
        consequences: vec![],
        applied_consequences: vec![],
    });

    let rt = roundtrip(&engine);

    assert_eq!(engine.specs.len(), rt.specs.len());
    assert_eq!(engine.breach_history.len(), rt.breach_history.len());
    assert_eq!(engine.breach_history[0], rt.breach_history[0]);

    // Verify each spec roundtripped correctly
    for (original, restored) in engine.specs.iter().zip(rt.specs.iter()) {
        assert_eq!(original.covenant, restored.covenant);
        assert_eq!(original.metric_id, restored.metric_id);
    }
}

#[test]
fn forecast_config_wire_defaults_every_field_and_rejects_unknown_ones() {
    let empty: CovenantForecastConfig = serde_json::from_str("{}").expect("empty config parses");
    assert_eq!(empty, CovenantForecastConfig::default());

    let partial: CovenantForecastConfig =
        serde_json::from_str(r#"{"stochastic":true,"volatility":0.2}"#).expect("partial parses");
    assert_eq!(
        partial,
        CovenantForecastConfig {
            stochastic: true,
            volatility: Some(0.2),
            ..CovenantForecastConfig::default()
        }
    );

    assert!(serde_json::from_str::<CovenantForecastConfig>(r#"{"paths":10}"#).is_err());
}

#[test]
fn dated_metrics_and_reports_round_trip_with_iso_dates() {
    use finstack_quant_covenants::{DatedCovenantReports, DatedMetrics};

    let row: DatedMetrics =
        serde_json::from_str(r#"{"date":"2026-03-31","metrics":{"debt_to_ebitda":4.0}}"#)
            .expect("row parses");
    assert_eq!(row.metrics["debt_to_ebitda"], 4.0);
    assert_eq!(
        serde_json::to_string(&row).expect("serialize"),
        r#"{"date":"2026-03-31","metrics":{"debt_to_ebitda":4.0}}"#
    );
    assert!(
        serde_json::from_str::<DatedMetrics>(r#"{"date":"2026-03-31","metrics":{},"x":1}"#)
            .is_err()
    );

    let reports: DatedCovenantReports =
        serde_json::from_str(r#"{"as_of":"2026-03-31","reports":{}}"#).expect("reports parse");
    assert_eq!(reports.as_of.to_string(), "2026-03-31");
}
