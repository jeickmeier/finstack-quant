use super::extension::CorkscrewReport;
use super::*;
use crate::test_support::HandSetResult;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements::types::FinancialModelSpec;

#[test]
fn test_corkscrew_extension_with_config() {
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
    assert_eq!(extension.config().accounts.len(), 1);
}

#[test]
fn test_corkscrew_execute_with_empty_accounts() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder
            .periods("2025Q1..Q1", None)
            .expect("valid periods");
        model_builder.value(
            "cash",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100.0),
            )],
        );
        model_builder.build().expect("model should build")
    };
    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");

    let config = CorkscrewConfig {
        accounts: vec![],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("empty accounts should succeed");
    assert_eq!(report.status, CorkscrewStatus::Success);
}

#[test]
fn test_account_type_serialization() {
    let account_type = AccountType::Asset;
    let json = serde_json::to_string(&account_type).expect("test should succeed");
    assert_eq!(json, r#""asset""#);

    let deserialized: AccountType = serde_json::from_str(&json).expect("test should succeed");
    assert_eq!(deserialized, AccountType::Asset);
}

fn broken_rollforward_model() -> (FinancialModelSpec, StatementResult) {
    // cash: 100 → 250 with only +100 of inflows → 50 break.
    let model = {
        let mut model_builder = ModelBuilder::new("rollforward_break");
        model_builder
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
        model_builder.value(
            "cash",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(250.0),
                ),
            ],
        );
        model_builder.value(
            "inflows",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
            ],
        );
        model_builder.build().expect("model should build")
    };
    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");
    (model, results)
}

#[test]
fn rollforward_break_fails_report_in_strict_mode() {
    let (model, results) = broken_rollforward_model();

    let config = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "cash".into(),
            account_type: AccountType::Asset,
            changes: vec!["inflows".into()],
            decreases: vec![],
            beginning_balance_node: None,
        }],
        tolerance: 0.01,
        fail_on_error: true,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("extension should execute");

    assert_eq!(
        report.status,
        CorkscrewStatus::Failed,
        "a roll-forward identity break must fail the report in strict mode"
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("roll-forward identity failed"))
    );
}

#[test]
fn rollforward_break_warns_in_lenient_mode() {
    let (model, results) = broken_rollforward_model();

    let config = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "cash".into(),
            account_type: AccountType::Asset,
            changes: vec!["inflows".into()],
            decreases: vec![],
            beginning_balance_node: None,
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("extension should execute");

    assert_eq!(report.status, CorkscrewStatus::Success);
    assert_eq!(report.data["validations"][0]["type"], "asset");
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("roll-forward identity failed")),
        "break must surface as a warning, got {:?}",
        report.warnings
    );
}

#[test]
fn explicit_beginning_balance_preserves_small_movements() {
    let (model, mut results) = broken_rollforward_model();
    let q1 = PeriodId::quarter(2025, 1).expect("valid period");
    let q2 = PeriodId::quarter(2025, 2).expect("valid period");
    results
        .set_series("cash", indexmap::IndexMap::from([(q1, 1e18), (q2, 1.0)]))
        .expect("finite fixture values");
    results
        .set_series("inflows", indexmap::IndexMap::from([(q1, 0.0), (q2, 1.0)]))
        .expect("finite fixture values");
    // The beginning node is read in every period, the first included:
    // Q1 opens at 1e18 with no inflow, Q2 opens at 0 with a 1.0 inflow.
    results
        .set_series(
            "cash_beg",
            indexmap::IndexMap::from([(q1, 1e18), (q2, 0.0)]),
        )
        .expect("finite fixture values");
    let extension = CorkscrewExtension::new(CorkscrewConfig {
        accounts: vec![],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    });
    let account = CorkscrewAccount {
        node_id: "cash".into(),
        account_type: AccountType::Asset,
        changes: vec!["inflows".into()],
        decreases: vec![],
        beginning_balance_node: Some("cash_beg".into()),
    };
    let validation = extension
        .validate_account(&account, &model, &results, 0.01)
        .expect("complete roll-forward");
    assert!(validation.is_valid);
    assert_eq!(validation.max_error, 0.0);
}

#[test]
fn missing_beginning_balance_period_value_is_hard_error() {
    let (model, mut results) = broken_rollforward_model();
    // Add a beginning-balance node with NO value in Q2.
    results
        .set_series(
            "cash_beg",
            indexmap::IndexMap::from([(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                100.0,
            )]),
        )
        .expect("finite fixture values");

    let config = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "cash".into(),
            account_type: AccountType::Asset,
            changes: vec!["inflows".into()],
            decreases: vec![],
            beginning_balance_node: Some("cash_beg".into()),
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("extension should execute in lenient mode");

    assert_eq!(report.status, CorkscrewStatus::Failed);
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("cash_beg") && e.contains("no value")),
        "missing beginning-balance period value must be an error, got {:?}",
        report.errors
    );
}

#[test]
fn single_period_model_flags_nothing_to_validate() {
    let model = {
        let mut model_builder = ModelBuilder::new("single_period");
        model_builder
            .periods("2025Q1..Q1", None)
            .expect("valid periods");
        model_builder.value(
            "cash",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100.0),
            )],
        );
        model_builder.build().expect("model should build")
    };
    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");

    let config = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "cash".into(),
            account_type: AccountType::Asset,
            changes: vec![],
            decreases: vec![],
            beginning_balance_node: None,
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("extension should execute");

    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("no roll-forward transitions")),
        "single-period run must be flagged as vacuous, got {:?}",
        report.warnings
    );
}

#[test]
fn articulation_checked_at_every_period() {
    // Balanced in the last period but imbalanced in the first — the
    // check must catch the earlier imbalance.
    let model = {
        let mut model_builder = ModelBuilder::new("articulation_all_periods");
        model_builder
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
        model_builder.value(
            "assets",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(110.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
            ],
        );
        model_builder.value(
            "liabilities",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
            ],
        );
        model_builder.build().expect("model should build")
    };
    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");

    let config = CorkscrewConfig {
        accounts: vec![
            CorkscrewAccount {
                node_id: "assets".into(),
                account_type: AccountType::Asset,
                changes: vec![],
                decreases: vec![],
                beginning_balance_node: None,
            },
            CorkscrewAccount {
                node_id: "liabilities".into(),
                account_type: AccountType::Liability,
                changes: vec![],
                decreases: vec![],
                beginning_balance_node: None,
            },
        ],
        tolerance: 0.01,
        fail_on_error: true,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("extension should execute");

    assert_eq!(report.status, CorkscrewStatus::Failed);
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("Balance sheet not articulated"))
    );
}

#[test]
fn test_corkscrew_uses_absolute_tolerance_for_articulation() {
    let model = {
        let mut model_builder = ModelBuilder::new("articulation_tolerance");
        model_builder
            .periods("2025Q1..Q1", None)
            .expect("valid periods");
        model_builder.value(
            "assets",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(1_000_000.00),
            )],
        );
        model_builder.value(
            "liabilities",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(999_999.98),
            )],
        );
        model_builder.value(
            "equity",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(0.0),
            )],
        );
        model_builder.build().expect("model should build")
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");

    let config = CorkscrewConfig {
        accounts: vec![
            CorkscrewAccount {
                node_id: "assets".into(),
                account_type: AccountType::Asset,
                changes: vec![],
                decreases: vec![],
                beginning_balance_node: None,
            },
            CorkscrewAccount {
                node_id: "liabilities".into(),
                account_type: AccountType::Liability,
                changes: vec![],
                decreases: vec![],
                beginning_balance_node: None,
            },
            CorkscrewAccount {
                node_id: "equity".into(),
                account_type: AccountType::Equity,
                changes: vec![],
                decreases: vec![],
                beginning_balance_node: None,
            },
        ],
        tolerance: 0.01,
        fail_on_error: true,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("extension should execute");

    assert_eq!(report.status, CorkscrewStatus::Failed);
    assert!(
        report
            .errors
            .iter()
            .any(|msg| msg.contains("Balance sheet not articulated")),
        "expected articulation failure, got {:?}",
        report.errors
    );
}

#[test]
fn decreases_are_subtracted_from_expected_balance() {
    let model = {
        let mut model_builder = ModelBuilder::new("decreases_identity");
        model_builder
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
        model_builder.value(
            "inventory",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(130.0),
                ),
            ],
        );
        model_builder.value(
            "additions",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(0.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(50.0),
                ),
            ],
        );
        model_builder.value(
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
        model_builder.build().expect("model should build")
    };
    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate(&model)
        .expect("evaluation should succeed");

    let config = CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "inventory".into(),
            account_type: AccountType::Asset,
            changes: vec!["additions".into()],
            decreases: vec!["disposals".into()],
            beginning_balance_node: None,
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    };

    let extension = CorkscrewExtension::new(config);
    let report = extension
        .execute(&model, &results)
        .expect("extension should execute");
    assert_eq!(
        report.data["validations"][0]["is_valid"].as_bool(),
        Some(true)
    );
    assert!(
        report
            .warnings
            .iter()
            .all(|w| !w.contains("roll-forward identity failed")),
        "decreases must keep the identity intact, got {:?}",
        report.warnings
    );
}

#[test]
fn omitted_decreases_field_deserializes_as_empty() {
    let json = r#"{
        "node_id": "cash",
        "account_type": "asset",
        "changes": ["inflows"]
    }"#;
    let account: CorkscrewAccount =
        serde_json::from_str(json).expect("legacy corkscrew JSON should parse");
    assert!(account.decreases.is_empty());
    assert_eq!(account.changes, vec!["inflows".to_string()]);
}

/// Facility roll-forward: draws 10, 15, 0, 5 and repayments 5 each quarter on
/// a 100 opening balance, so the closing balances are 105, 115, 110, 110 and
/// the opening balances 100, 105, 115, 110.
fn facility_model() -> (FinancialModelSpec, StatementResult) {
    let quarter = |q| PeriodId::quarter(2024, q).expect("valid period fixture");
    let series = |values: [f64; 4]| -> Vec<(PeriodId, AmountOrScalar)> {
        (1..=4)
            .zip(values)
            .map(|(q, value)| (quarter(q), AmountOrScalar::scalar(value)))
            .collect()
    };
    let model = {
        let mut model_builder = ModelBuilder::new("facility");
        model_builder
            .periods("2024Q1..2024Q4", None)
            .expect("valid periods");
        model_builder.value("draws", &series([10.0, 15.0, 0.0, 5.0]));
        model_builder.value("repayments", &series([5.0, 5.0, 5.0, 5.0]));
        model_builder.value("balance_beg", &series([100.0, 105.0, 115.0, 110.0]));
        model_builder.value("balance_end", &series([105.0, 115.0, 110.0, 110.0]));
        model_builder.build().expect("model should build")
    };
    let results = Evaluator::new()
        .evaluate(&model)
        .expect("evaluation should succeed");
    (model, results)
}

fn facility_report(beginning_balance_node: Option<&str>) -> CorkscrewReport {
    let (model, results) = facility_model();
    CorkscrewExtension::new(CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "balance_end".into(),
            account_type: AccountType::Liability,
            changes: vec!["draws".into()],
            decreases: vec!["repayments".into()],
            beginning_balance_node: beginning_balance_node.map(Into::into),
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    })
    .execute(&model, &results)
    .expect("extension should execute")
}

fn periods_validated(report: &CorkscrewReport) -> u64 {
    report.data["validations"][0]["periods_validated"]
        .as_u64()
        .expect("periods_validated count")
}

/// With a beginning-balance node the first period has an opening balance, so
/// all four quarters are validated; without one, only the three transitions.
#[test]
fn beginning_balance_node_validates_the_first_period() {
    assert_eq!(periods_validated(&facility_report(Some("balance_beg"))), 4);
    assert_eq!(periods_validated(&facility_report(None)), 3);
}

/// A first-period break is caught only through the beginning-balance node:
/// Q1 opens at 90 instead of 100, so 90 + 10 − 5 = 95 against a 105 close.
#[test]
fn beginning_balance_node_catches_a_first_period_break() {
    let (model, mut results) = facility_model();
    let quarter = |q| PeriodId::quarter(2024, q).expect("valid period fixture");
    results
        .set_series(
            "balance_beg",
            indexmap::IndexMap::from([
                (quarter(1), 90.0),
                (quarter(2), 105.0),
                (quarter(3), 115.0),
                (quarter(4), 110.0),
            ]),
        )
        .expect("finite fixture values");
    let validation = CorkscrewExtension::new(CorkscrewConfig::default())
        .validate_account(
            &CorkscrewAccount {
                node_id: "balance_end".into(),
                account_type: AccountType::Liability,
                changes: vec!["draws".into()],
                decreases: vec!["repayments".into()],
                beginning_balance_node: Some("balance_beg".into()),
            },
            &model,
            &results,
            0.01,
        )
        .expect("complete roll-forward");
    assert!(!validation.is_valid);
    assert_eq!(validation.max_error, 10.0);
}

/// A one-sided account set cannot form a balance sheet, so a clean single
/// liability roll-forward reports no articulation warning.
#[test]
fn one_sided_accounts_skip_articulation() {
    let report = facility_report(Some("balance_beg"));
    assert_eq!(report.status, CorkscrewStatus::Success);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
}

/// A partial two-sided set over two quarters: cash (asset) 50 then 60 with a
/// 10 inflow, debt (liability) 200 in both. Both roll-forwards hold, but the
/// set is not the whole balance sheet: assets − liabilities is −150 in Q1
/// and −140 in Q2, so an articulation check reports a 150.00 imbalance.
fn cash_and_debt_report(articulation: ArticulationCheck) -> CorkscrewReport {
    let quarter = |q| PeriodId::quarter(2024, q).expect("valid period fixture");
    let series = |values: [f64; 2]| -> Vec<(PeriodId, AmountOrScalar)> {
        (1..=2)
            .zip(values)
            .map(|(q, value)| (quarter(q), AmountOrScalar::scalar(value)))
            .collect()
    };
    let mut model_builder = ModelBuilder::new("cash_and_debt");
    model_builder
        .periods("2024Q1..2024Q2", None)
        .expect("valid periods");
    model_builder.value("cash", &series([50.0, 60.0]));
    model_builder.value("cash_inflow", &series([0.0, 10.0]));
    model_builder.value("debt", &series([200.0, 200.0]));
    let model = model_builder.build().expect("model should build");
    let results = Evaluator::new()
        .evaluate(&model)
        .expect("evaluation should succeed");
    let account = |node_id: &str, account_type, changes: Vec<String>| CorkscrewAccount {
        node_id: node_id.into(),
        account_type,
        changes,
        decreases: vec![],
        beginning_balance_node: None,
    };
    CorkscrewExtension::new(CorkscrewConfig {
        accounts: vec![
            account("cash", AccountType::Asset, vec!["cash_inflow".into()]),
            account("debt", AccountType::Liability, vec![]),
        ],
        tolerance: 0.01,
        fail_on_error: false,
        articulation,
    })
    .execute(&model, &results)
    .expect("extension should execute")
}

/// The same partial cash-and-debt set warns under `auto` (it is two-sided)
/// and is clean under `skip`, so the option is what removes the warning.
#[test]
fn skip_articulation_marks_a_partial_two_sided_set() {
    let auto = cash_and_debt_report(ArticulationCheck::Auto);
    assert_eq!(
        auto.warnings,
        vec!["Balance sheet not articulated. Total imbalance: 150.00".to_string()]
    );

    let skipped = cash_and_debt_report(ArticulationCheck::Skip);
    assert_eq!(skipped.status, CorkscrewStatus::Success);
    assert!(skipped.warnings.is_empty(), "{:?}", skipped.warnings);
    assert!(skipped.errors.is_empty(), "{:?}", skipped.errors);
}

/// `required` on a one-sided set (a single liability roll-forward) is an
/// articulation error: reported with a `Failed` status, or returned in
/// strict mode. Under `auto` the same set is clean.
#[test]
fn required_articulation_rejects_a_one_sided_set() {
    let (model, results) = facility_model();
    let config = |articulation, fail_on_error| CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "balance_end".into(),
            account_type: AccountType::Liability,
            changes: vec!["draws".into()],
            decreases: vec!["repayments".into()],
            beginning_balance_node: None,
        }],
        tolerance: 0.01,
        fail_on_error,
        articulation,
    };

    let report = CorkscrewExtension::new(config(ArticulationCheck::Required, false))
        .execute(&model, &results)
        .expect("non-strict mode reports the error");
    assert_eq!(report.status, CorkscrewStatus::Failed);
    assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
    assert!(
        report.errors[0].contains("articulation is required")
            && report.errors[0].contains("one side"),
        "{:?}",
        report.errors
    );

    let strict = CorkscrewExtension::new(config(ArticulationCheck::Required, true))
        .execute(&model, &results);
    assert!(
        strict.is_err_and(|e| e.to_string().contains("articulation is required")),
        "strict mode must return the articulation error"
    );

    let auto = CorkscrewExtension::new(config(ArticulationCheck::Auto, false))
        .execute(&model, &results)
        .expect("auto skips a one-sided set");
    assert_eq!(auto.status, CorkscrewStatus::Success);
    assert!(auto.errors.is_empty(), "{:?}", auto.errors);
}

/// The wire field is optional and defaults to `auto`; its values are the
/// snake_case names and anything else is rejected.
#[test]
fn articulation_wire_field_defaults_to_auto() {
    let omitted: CorkscrewConfig =
        serde_json::from_str(r#"{"accounts": []}"#).expect("field is optional");
    assert_eq!(omitted.articulation, ArticulationCheck::Auto);
    let skip: CorkscrewConfig =
        serde_json::from_str(r#"{"articulation": "skip"}"#).expect("skip parses");
    assert_eq!(skip.articulation, ArticulationCheck::Skip);
    let required: CorkscrewConfig =
        serde_json::from_str(r#"{"articulation": "required"}"#).expect("required parses");
    assert_eq!(required.articulation, ArticulationCheck::Required);
    assert!(serde_json::from_str::<CorkscrewConfig>(r#"{"articulation": "partial"}"#).is_err());
}
