//! Scorecard extension integration tests.
#![allow(clippy::expect_used)]

use finstack_quant_statements_analytics::extensions::{
    CreditScorecardExtension, ScorecardConfig, ScorecardMetric,
};

/// Caller-supplied test registry (agency-style labels, test-owned numbers).
fn agency_style_registry() -> finstack_quant_core::rating_scales::RatingScaleRegistry {
    finstack_quant_core::rating_scales::RatingScaleRegistry::from_json(include_str!(
        "../data/agency_style_rating_scales.json"
    ))
    .expect("valid test rating-scale registry")
}

#[test]
fn test_scorecard_extension_with_config() {
    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![ScorecardMetric {
            name: "leverage".into(),
            formula: "debt / ebitda".into(),
            weight: 0.3,
            thresholds: indexmap::IndexMap::new(),
            description: Some("Leverage ratio".into()),
        }],
        min_rating: None,
        period: None,
    };

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");
    assert_eq!(extension.config().metrics.len(), 1);
}

#[test]
fn test_scorecard_config_validation() {
    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![ScorecardMetric {
            name: "leverage".into(),
            formula: "debt / ebitda".into(),
            weight: 0.3,
            thresholds: {
                let mut t = indexmap::IndexMap::new();
                t.insert("AAA".into(), (0.0, 1.0));
                t.insert("AA".into(), (1.0, 2.0));
                t.insert("A".into(), (2.0, 3.0));
                t
            },
            description: None,
        }],
        min_rating: None,
        period: None,
    };

    assert!(config.validate(&agency_style_registry()).is_ok());
}

#[test]
fn test_scorecard_config_validation_invalid_weights() {
    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![ScorecardMetric {
            name: "leverage".into(),
            formula: "debt / ebitda".into(),
            weight: 150.0,
            thresholds: indexmap::IndexMap::new(),
            description: None,
        }],
        min_rating: None,
        period: None,
    };

    assert!(config.validate(&agency_style_registry()).is_err());
}

#[test]
fn test_scorecard_config_validation_invalid_scale() {
    let config = ScorecardConfig {
        rating_scale: "UnknownScale".into(),
        metrics: vec![],
        min_rating: None,
        period: None,
    };

    assert!(config.validate(&agency_style_registry()).is_err());
}

#[test]
fn test_scorecard_metric() {
    let metric = ScorecardMetric {
        name: "debt_to_ebitda".into(),
        formula: "total_debt / ttm(ebitda)".into(),
        weight: 0.3,
        thresholds: indexmap::IndexMap::new(),
        description: Some("Leverage ratio".into()),
    };

    assert_eq!(metric.name, "debt_to_ebitda");
    assert_eq!(metric.weight, 0.3);
}

#[test]
fn test_scorecard_config_with_thresholds() {
    let mut thresholds = indexmap::IndexMap::new();
    thresholds.insert("AAA".into(), (0.0, 1.0));
    thresholds.insert("AA".into(), (1.0, 2.0));
    thresholds.insert("A".into(), (2.0, 3.0));

    let metric = ScorecardMetric {
        name: "debt_to_ebitda".into(),
        formula: "total_debt / ttm(ebitda)".into(),
        weight: 0.3,
        thresholds,
        description: Some("Leverage ratio".into()),
    };

    assert_eq!(metric.thresholds.len(), 3);
    assert_eq!(metric.thresholds.get("AAA"), Some(&(0.0, 1.0)));
}

#[test]
fn test_scorecard_ttm_formula_uses_full_history() {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements::types::AmountOrScalar;

    let model = {
        let mut model_builder = ModelBuilder::new("scorecard-ttm");
        model_builder
            .periods("2025Q1..Q4", None)
            .expect("valid periods");
        model_builder.value(
            "ebitda",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130.0),
                ),
            ],
        );
        model_builder.value(
            "total_debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(1000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(1000.0),
                ),
            ],
        );
        model_builder.build().expect("valid model")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");

    // Thresholds must cover the expected value (~2.17): an unmatched factor
    // is excluded from metric_scores under the NM-exclusion convention.
    let mut thresholds = indexmap::IndexMap::new();
    thresholds.insert("A".into(), (2.0, 3.0));

    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![ScorecardMetric {
            name: "leverage".into(),
            formula: "total_debt / ttm(ebitda)".into(),
            weight: 1.0,
            thresholds,
            description: None,
        }],
        min_rating: None,
        period: None,
    };
    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");
    let report = extension
        .execute(&model, &results)
        .expect("scorecard should succeed");

    let score_data = report.data.get("total_score").expect("total_score");
    let leverage_data = report.data.get("metric_scores").expect("metric_scores");
    let leverage_value = leverage_data[0]["value"].as_f64().expect("leverage value");

    // ttm(ebitda) = 100 + 110 + 120 + 130 = 460
    // leverage = 1000 / 460 ≈ 2.174
    assert!(
        (leverage_value - 2.1739130434782608).abs() < 1e-12,
        "leverage should be ~2.174, got {}",
        leverage_value
    );
    assert_eq!(leverage_data[0]["score"], 75.0);
    assert_eq!(score_data.as_f64(), Some(75.0));
    assert_eq!(report.data["rating"], "A");
}

#[test]
fn test_scorecard_warns_when_thresholds_do_not_cover_metric_value() {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements::types::AmountOrScalar;

    let model = {
        let mut model_builder = ModelBuilder::new("scorecard-threshold-gap");
        model_builder
            .periods("2025Q1..Q1", None)
            .expect("valid periods");
        model_builder.value(
            "ebitda",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100.0),
            )],
        );
        model_builder.value(
            "total_debt",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(250.0),
            )],
        );
        model_builder.build().expect("valid model")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");

    let mut thresholds = indexmap::IndexMap::new();
    thresholds.insert("AAA".into(), (0.0, 1.0));

    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![
            ScorecardMetric {
                name: "leverage".into(),
                formula: "total_debt / ebitda".into(),
                weight: 0.4,
                thresholds,
                description: None,
            },
            ScorecardMetric {
                name: "earnings".into(),
                formula: "ebitda".into(),
                weight: 0.6,
                thresholds: indexmap::IndexMap::from([("AAA".into(), (50.0, 150.0))]),
                description: None,
            },
        ],
        min_rating: None,
        period: None,
    };

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");
    let report = extension
        .execute(&model, &results)
        .expect("scorecard should succeed");

    // The uncovered 40% withholds the grade even though the rest is usable.
    assert_eq!(
        report.status,
        finstack_quant_statements_analytics::extensions::ScorecardStatus::Failed
    );
    assert_eq!(report.data.get("rating"), Some(&serde_json::Value::Null));
    assert_eq!(
        report.data.get("total_score").and_then(|v| v.as_f64()),
        None
    );
    assert_eq!(
        report.data.get("partial").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        report.data.get("weight_coverage").and_then(|v| v.as_f64()),
        Some(0.6)
    );
    assert_eq!(report.warnings.len(), 1);
    assert!(report.warnings[0].contains("thresholds did not match"));
    assert!(report.warnings[0].contains("excluding factor"));
}
