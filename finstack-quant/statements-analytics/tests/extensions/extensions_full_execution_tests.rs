//! Comprehensive extension execution tests with valid configurations.
//!
//! These tests provide full coverage of the analytics extensions by executing
//! them with properly configured parameters via their inherent methods.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements_analytics::extensions::{
    AccountType, ArticulationCheck, CorkscrewAccount, CorkscrewConfig, CorkscrewExtension,
    CorkscrewStatus, CreditScorecardExtension, ScorecardConfig, ScorecardMetric, ScorecardStatus,
};
use finstack_quant_statements_analytics::templates::roll_forward;

/// Caller-supplied test registry (agency-style labels, test-owned numbers).
fn agency_style_registry() -> finstack_quant_core::rating_scales::RatingScaleRegistry {
    finstack_quant_core::rating_scales::RatingScaleRegistry::from_json(include_str!(
        "../data/agency_style_rating_scales.json"
    ))
    .expect("valid test rating-scale registry")
}

// Corkscrew Extension Full Execution Tests

#[test]
fn test_corkscrew_extension_with_valid_config() {
    // Build a model with balance sheet accounts that roll forward
    let model = {
        let mut model_builder = ModelBuilder::new("balance_sheet");
        model_builder.periods("2025Q1..2025Q3", None).unwrap();
        model_builder
            // Cash account
            .value(
                "cash",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(100_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(110_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 3).expect("valid period fixture"),
                        AmountOrScalar::scalar(115_000.0),
                    ),
                ],
            );
        model_builder
            // Cash changes
            .value(
                "cash_inflows",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(0.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(15_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 3).expect("valid period fixture"),
                        AmountOrScalar::scalar(10_000.0),
                    ),
                ],
            );
        model_builder.value(
            "cash_outflows",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(-5_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(-5_000.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Configure corkscrew extension
    let config = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "cash".into(),
            account_type: AccountType::Asset,
            changes: vec!["cash_inflows".into(), "cash_outflows".into()],
            decreases: vec![],
            beginning_balance_node: None,
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);

    // Execute extension via inherent method
    let report = extension.execute(&model, &results).unwrap();

    assert_eq!(report.status, CorkscrewStatus::Success);
    assert!(report.data.contains_key("validations"));
}

#[test]
fn test_corkscrew_with_multiple_accounts() {
    let model = {
        let mut model_builder = ModelBuilder::new("multi_account");
        model_builder.periods("2025Q1..2025Q2", None).unwrap();
        model_builder.value(
            "cash",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(50_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(55_000.0),
                ),
            ],
        );
        model_builder.value(
            "debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(200_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(190_000.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let config = CorkscrewConfig {
        accounts: vec![
            CorkscrewAccount {
                node_id: "cash".into(),
                account_type: AccountType::Asset,
                changes: vec![],
                decreases: vec![],
                beginning_balance_node: None,
            },
            CorkscrewAccount {
                node_id: "debt".into(),
                account_type: AccountType::Liability,
                changes: vec![],
                decreases: vec![],
                beginning_balance_node: None,
            },
        ],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);

    let report = extension.execute(&model, &results).unwrap();
    assert_eq!(report.status, CorkscrewStatus::Failed);
    assert_eq!(report.data["validations"].as_array().unwrap().len(), 2);
}

#[test]
fn roll_forward_inventory_pairs_with_corkscrew_decreases() {
    let mut builder = ModelBuilder::new("inventory_roll");
    builder.periods("2025Q1..Q2", None).unwrap();
    builder.value(
        "additions",
        &[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(50.0),
            ),
        ],
    );
    builder.value(
        "disposals",
        &[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(0.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(20.0),
            ),
        ],
    );
    roll_forward::add_roll_forward(
        &mut builder,
        "inventory",
        &["additions"],
        &["disposals"],
        0.0,
    );
    let model = builder.build().unwrap();

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let q2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let end = results
        .numeric_series("inventory_end")
        .expect("inventory_end");
    assert_eq!(end[&q1], 100.0);
    assert_eq!(end[&q2], 130.0);

    let paired = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "inventory_end".into(),
            account_type: AccountType::Asset,
            changes: vec!["additions".into()],
            decreases: vec!["disposals".into()],
            beginning_balance_node: Some("inventory_beg".into()),
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };
    let extension = CorkscrewExtension::new(paired);
    let report = extension.execute(&model, &results).unwrap();
    assert_eq!(
        report.data["validations"][0]["is_valid"].as_bool(),
        Some(true)
    );
    assert!(
        report
            .warnings
            .iter()
            .all(|w| !w.contains("roll-forward identity failed")),
        "roll-forward pairing must satisfy corkscrew, got {:?}",
        report.warnings
    );

    // Positive disposals in `changes` without negation break the identity.
    let flipped = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "inventory_end".into(),
            account_type: AccountType::Asset,
            changes: vec!["additions".into(), "disposals".into()],
            decreases: vec![],
            beginning_balance_node: Some("inventory_beg".into()),
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };
    let flipped_ext = CorkscrewExtension::new(flipped);
    let flipped_report = flipped_ext.execute(&model, &results).unwrap();
    assert_eq!(
        flipped_report.data["validations"][0]["is_valid"].as_bool(),
        Some(false)
    );
    assert!(
        flipped_report
            .warnings
            .iter()
            .any(|e| e.contains("roll-forward identity failed")),
        "flipping a decrease into changes without negating must fail, got {:?}",
        flipped_report.warnings
    );
}

// Credit Scorecard Extension Full Execution Tests

#[test]
fn test_scorecard_extension_with_valid_config() {
    // Build a model with leverage metrics
    let model = {
        let mut model_builder = ModelBuilder::new("credit_model");
        model_builder.periods("2024Q1..2025Q2", None).unwrap();
        model_builder.value(
            "total_debt",
            &[
                (
                    PeriodId::quarter(2024, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(300_000.0),
                ),
                (
                    PeriodId::quarter(2024, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(310_000.0),
                ),
                (
                    PeriodId::quarter(2024, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(320_000.0),
                ),
                (
                    PeriodId::quarter(2024, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(330_000.0),
                ),
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(340_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(350_000.0),
                ),
            ],
        );
        model_builder.value(
            "ebitda",
            &[
                (
                    PeriodId::quarter(2024, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(25_000.0),
                ),
                (
                    PeriodId::quarter(2024, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(26_000.0),
                ),
                (
                    PeriodId::quarter(2024, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(27_000.0),
                ),
                (
                    PeriodId::quarter(2024, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(28_000.0),
                ),
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(29_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(30_000.0),
                ),
            ],
        );
        model_builder.value(
            "interest_expense",
            &[
                (
                    PeriodId::quarter(2024, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(5_000.0),
                ),
                (
                    PeriodId::quarter(2024, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(5_100.0),
                ),
                (
                    PeriodId::quarter(2024, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(5_200.0),
                ),
                (
                    PeriodId::quarter(2024, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(5_300.0),
                ),
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(5_400.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(5_500.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Configure scorecard with S&P thresholds
    let mut thresholds_debt_ebitda = indexmap::IndexMap::new();
    thresholds_debt_ebitda.insert("AAA".into(), (0.0, 1.0));
    thresholds_debt_ebitda.insert("AA".into(), (1.0, 2.0));
    thresholds_debt_ebitda.insert("A".into(), (2.0, 3.0));
    thresholds_debt_ebitda.insert("BBB".into(), (3.0, 4.0));
    thresholds_debt_ebitda.insert("BB".into(), (4.0, 6.0));
    thresholds_debt_ebitda.insert("B".into(), (6.0, 999.0));

    let mut thresholds_interest_cov = indexmap::IndexMap::new();
    thresholds_interest_cov.insert("AAA".into(), (8.0, 999.0));
    thresholds_interest_cov.insert("AA".into(), (6.0, 8.0));
    thresholds_interest_cov.insert("A".into(), (4.5, 6.0));
    thresholds_interest_cov.insert("BBB".into(), (3.0, 4.5));
    thresholds_interest_cov.insert("BB".into(), (2.0, 3.0));
    thresholds_interest_cov.insert("B".into(), (0.0, 2.0));

    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![
            ScorecardMetric {
                name: "debt_to_ebitda".into(),
                formula: "total_debt / ttm(ebitda)".into(),
                weight: 0.5,
                thresholds: thresholds_debt_ebitda,
                description: Some("Leverage ratio".into()),
            },
            ScorecardMetric {
                name: "interest_coverage".into(),
                formula: "ttm(ebitda) / ttm(interest_expense)".into(),
                weight: 0.5,
                thresholds: thresholds_interest_cov,
                description: Some("Coverage ratio".into()),
            },
        ],
        min_rating: Some("BBB".into()),
        period: None,
    };

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");

    // Execute extension via inherent method
    let report = extension.execute(&model, &results).unwrap();

    // TTM EBITDA 114k, interest 21.4k and debt 350k. The fixture
    // assigns 60 for BBB leverage and 75 for A coverage, equally weighted.
    let scores = &report.data["metric_scores"];
    assert_eq!(scores[0]["score"], 60.0);
    assert_eq!(scores[1]["score"], 75.0);
    assert_eq!(report.data["total_score"], 67.5);
    assert_eq!(report.data["rating"], "A-");
    assert!(report.warnings.is_empty());
    assert!(report.data.contains_key("metric_scores"));
}

#[test]
fn test_scorecard_moodys_rating_scale() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..2025Q4", None).unwrap();
        model_builder.value(
            "debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
            ],
        );
        model_builder.value(
            "equity",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(50.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(50.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(50.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(50.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let mut thresholds = indexmap::IndexMap::new();
    thresholds.insert("Aaa".into(), (0.0, 1.0));
    thresholds.insert("Aa1".into(), (1.0, 2.0));
    thresholds.insert("A1".into(), (2.0, 3.0));
    thresholds.insert("Baa1".into(), (3.0, 999.0));

    let config = ScorecardConfig {
        rating_scale: "moodys".into(),
        metrics: vec![ScorecardMetric {
            name: "debt_to_equity".into(),
            formula: "debt / equity".into(),
            weight: 1.0,
            thresholds,
            description: None,
        }],
        min_rating: None,
        period: None,
    };

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");

    let report = extension.execute(&model, &results).unwrap();

    // Ratio 2.0 lies on the shared boundary and takes the better band.
    assert_eq!(report.data["metric_scores"][0]["score"], 95.0);
    assert_eq!(report.data["total_score"], 95.0);
    assert_eq!(report.data["rating"], "Aa1");
    assert!(report.data.contains_key("rating"));
}

#[test]
fn test_scorecard_rejects_retired_fitch_alias() {
    let config = ScorecardConfig {
        rating_scale: "Fitch".into(),
        metrics: vec![],
        min_rating: None,
        period: None,
    };
    assert!(config.validate(&agency_style_registry()).is_err());
}

#[test]
fn test_scorecard_below_minimum_rating_fails_with_complete_grade() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..2025Q4", None).unwrap();
        model_builder.value(
            "debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(600.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(600.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(600.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(600.0),
                ),
            ],
        );
        model_builder.value(
            "ebitda",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Debt/EBITDA = 600/400 = 1.5 (AA rating range)
    let mut thresholds = indexmap::IndexMap::new();
    thresholds.insert("AAA".into(), (0.0, 1.0));
    thresholds.insert("AA".into(), (1.0, 2.0));
    thresholds.insert("A".into(), (2.0, 3.0));
    thresholds.insert("BBB".into(), (3.0, 999.0));

    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![ScorecardMetric {
            name: "leverage".into(),
            formula: "debt / ttm(ebitda)".into(),
            weight: 1.0,
            thresholds,
            description: None,
        }],
        min_rating: Some("AAA".into()), // Higher than expected
        period: None,
    };

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");

    let report = extension.execute(&model, &results).unwrap();

    assert_eq!(report.data["total_score"], 90.0);
    assert_eq!(report.data["rating"], "AA");
    assert_eq!(report.data["partial"], false);
    assert_eq!(report.status, ScorecardStatus::Failed);
    assert_eq!(
        report.errors,
        ["Credit rating AA is below minimum required AAA"]
    );
}

#[test]
fn test_scorecard_multiple_metrics_weighted() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..2025Q4", None).unwrap();
        model_builder.value(
            "metric1",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.5),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.5),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.5),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.5),
                ),
            ],
        );
        model_builder.value(
            "metric2",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(2.5),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(2.5),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(2.5),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(2.5),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let mut thresholds1 = indexmap::IndexMap::new();
    thresholds1.insert("AAA".into(), (0.0, 1.0));
    thresholds1.insert("AA".into(), (1.0, 2.0));
    thresholds1.insert("A".into(), (2.0, 3.0));

    let mut thresholds2 = indexmap::IndexMap::new();
    thresholds2.insert("AAA".into(), (0.0, 1.0));
    thresholds2.insert("AA".into(), (1.0, 2.0));
    thresholds2.insert("A".into(), (2.0, 4.0));

    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![
            ScorecardMetric {
                name: "metric1".into(),
                formula: "metric1".into(),
                weight: 0.3,
                thresholds: thresholds1,
                description: None,
            },
            ScorecardMetric {
                name: "metric2".into(),
                formula: "metric2".into(),
                weight: 0.7,
                thresholds: thresholds2,
                description: None,
            },
        ],
        min_rating: None,
        period: None,
    };

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");

    let report = extension.execute(&model, &results).unwrap();

    assert_eq!(report.status, ScorecardStatus::Success);
    assert!(report.data.contains_key("metric_scores"));
    let metric_scores = report.data.get("metric_scores").unwrap();
    assert!(metric_scores.is_array());
    assert_eq!(metric_scores.as_array().unwrap().len(), 2);
    // 30% AA and 70% A on the fixture scale give 79.5 (A+).
    assert_eq!(metric_scores[0]["score"], 90.0);
    assert_eq!(metric_scores[1]["score"], 75.0);
    assert_eq!(metric_scores[0]["weighted_score"], 27.0);
    assert_eq!(metric_scores[1]["weighted_score"], 52.5);
    assert_eq!(report.data["total_score"], 79.5);
    assert_eq!(report.data["rating"], "A+");
}

#[test]
fn test_scorecard_metric_evaluation_error_handling() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..2025Q1", None).unwrap();
        model_builder.value(
            "value",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100.0),
            )],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let config = ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![ScorecardMetric {
            name: "invalid_metric".into(),
            formula: "nonexistent_node".into(), // References non-existent node
            weight: 1.0,
            thresholds: indexmap::IndexMap::new(),
            description: None,
        }],
        min_rating: None,
        period: None,
    };

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");

    let report = extension.execute(&model, &results).unwrap();

    // Should fail due to invalid formula
    assert_eq!(report.status, ScorecardStatus::Failed);
    assert!(!report.errors.is_empty());
}

// Scorecard NM-exclusion, period selection, and partial stamping

fn two_metric_model() -> (
    finstack_quant_statements::types::FinancialModelSpec,
    finstack_quant_statements::evaluator::StatementResult,
) {
    let model = {
        let mut model_builder = ModelBuilder::new("nm_test");
        model_builder.periods("2025Q1..2025Q2", None).unwrap();
        model_builder.value(
            "debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(150.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(150.0),
                ),
            ],
        );
        model_builder.value(
            "ebitda",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                // No Q2 EBITDA observation: debt / ebitda is unavailable.
            ],
        );
        model_builder.value(
            "coverage",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(5.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(5.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };
    let mut evaluator = finstack_quant_statements::evaluator::Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();
    (model, results)
}

fn leverage_coverage_config() -> ScorecardConfig {
    let mut leverage_thresholds = indexmap::IndexMap::new();
    leverage_thresholds.insert("AAA".into(), (0.0, 1.0));
    leverage_thresholds.insert("AA".into(), (1.0, 2.0));
    leverage_thresholds.insert("A".into(), (2.0, 3.0));

    let mut coverage_thresholds = indexmap::IndexMap::new();
    coverage_thresholds.insert("AAA".into(), (8.0, 999.0));
    coverage_thresholds.insert("AA".into(), (4.0, 8.0));
    coverage_thresholds.insert("A".into(), (2.0, 4.0));

    ScorecardConfig {
        rating_scale: "sp".into(),
        metrics: vec![
            ScorecardMetric {
                name: "leverage".into(),
                formula: "debt / ebitda".into(),
                weight: 0.5,
                thresholds: leverage_thresholds,
                description: None,
            },
            ScorecardMetric {
                name: "coverage".into(),
                formula: "coverage".into(),
                weight: 0.5,
                thresholds: coverage_thresholds,
                description: None,
            },
        ],
        min_rating: None,
        period: None,
    }
}

#[test]
fn test_scorecard_non_finite_metric_withholds_grade() {
    let (model, results) = two_metric_model();

    // Default period = last (Q2): leverage has no EBITDA and is not meaningful.
    let extension =
        CreditScorecardExtension::new(leverage_coverage_config(), &agency_style_registry())
            .expect("valid scorecard");
    let report = extension.execute(&model, &results).unwrap();

    assert_eq!(report.status, ScorecardStatus::Failed);
    assert_eq!(report.data["rating"], serde_json::Value::Null);
    // The usable coverage metric does not stand in for missing leverage.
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
        Some(0.5)
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("not finite") && w.contains("excluding factor"))
    );
    // metric_scores only lists the included factor.
    let metric_scores = report
        .data
        .get("metric_scores")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(metric_scores.len(), 1);
}

#[test]
fn test_scorecard_period_selection() {
    let (model, results) = two_metric_model();

    // Explicitly rate Q1, where leverage = 150/100 = 1.5 → AA (90) and
    // coverage = 5.0 → AA (90).
    let mut config = leverage_coverage_config();
    config.period = Some("2025Q1".into());

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");
    let report = extension.execute(&model, &results).unwrap();

    assert_eq!(report.status, ScorecardStatus::Success);
    assert_eq!(
        report.data.get("period").and_then(|v| v.as_str()),
        Some("2025Q1")
    );
    assert_eq!(
        report.data.get("total_score").and_then(|v| v.as_f64()),
        Some(90.0)
    );
    assert_eq!(
        report.data.get("partial").and_then(|v| v.as_bool()),
        Some(false)
    );
    assert_eq!(
        report.data.get("weight_coverage").and_then(|v| v.as_f64()),
        Some(1.0)
    );
}

#[test]
fn test_scorecard_unknown_period_is_error() {
    let (model, results) = two_metric_model();

    let mut config = leverage_coverage_config();
    config.period = Some("2030Q4".into());

    let extension =
        CreditScorecardExtension::new(config, &agency_style_registry()).expect("valid scorecard");
    let err = extension
        .execute(&model, &results)
        .expect_err("period absent from the model must be an error");
    assert!(err.to_string().contains("not found in model periods"));
}
