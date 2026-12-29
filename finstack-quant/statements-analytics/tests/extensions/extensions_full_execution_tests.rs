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
    CorkscrewStatus,
};
use finstack_quant_statements_analytics::templates::roll_forward;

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
