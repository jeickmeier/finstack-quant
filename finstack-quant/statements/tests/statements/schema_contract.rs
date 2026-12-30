//! JSON Schema contract tests for statement model inputs and results.

use std::fs;
use std::path::{Path, PathBuf};

use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::contract::ContractDescriptor;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::money::Money;
use finstack_quant_statements::adjustments::CapBaseMode;
use finstack_quant_statements::capital_structure::{CapitalStructureCashflows, CashflowBreakdown};
use finstack_quant_statements::checks::{
    CheckCategory, CheckFinding, CheckOutcome, CheckReport, CheckResult, CheckSummary, Materiality,
    Severity,
};
use finstack_quant_statements::evaluator::{
    CapitalStructureWarning, EvalStats, EvalWarning, StatementResult,
};
use finstack_quant_statements::schema::STATEMENTS_SCHEMA_BASE;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::types::NodeValueType;
use indexmap::IndexMap;
use serde_json::{Value, json};
use time::Month;

const CANONICAL_DECIMAL_PATTERN: &str =
    r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$";

fn validate_fixture(schema: &Value, fixture: &Value) {
    let validator = jsonschema::validator_for(schema).expect("checked-in schema must compile");
    let errors: Vec<_> = validator
        .iter_errors(fixture)
        .map(|error| error.to_string())
        .collect();
    assert!(
        errors.is_empty(),
        "fixture failed schema validation: {errors:#?}"
    );
}

fn collect_schema_files(directory: &Path, paths: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("read schema directory {}: {error}", directory.display()))
        .map(|entry| {
            entry
                .unwrap_or_else(|error| {
                    panic!("read schema entry in {}: {error}", directory.display())
                })
                .path()
        })
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_schema_files(&path, paths);
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("json") {
            paths.push(path);
        }
    }
}

fn external_schema_resources() -> Vec<(String, jsonschema::Resource)> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let roots = [
        manifest_dir.join("../cashflows/schemas/cashflow/1"),
        manifest_dir.join("../valuations/schemas/common/1"),
        manifest_dir.join("../valuations/schemas/instruments/1"),
    ];
    let mut paths = Vec::new();
    for root in roots {
        collect_schema_files(&root, &mut paths);
    }
    paths
        .into_iter()
        .map(|path| {
            let raw = fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read schema {}: {error}", path.display()));
            let schema: Value = serde_json::from_str(&raw)
                .unwrap_or_else(|error| panic!("parse schema {}: {error}", path.display()));
            let id = schema
                .get("$id")
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("schema {} is missing $id", path.display()))
                .to_string();
            let resource = jsonschema::Resource::from_contents(schema);
            (id, resource)
        })
        .collect()
}

fn validate_model_fixture(fixture: &Value) -> Result<(), Vec<String>> {
    let registry = jsonschema::Registry::new()
        .extend(external_schema_resources())
        .and_then(jsonschema::RegistryBuilder::prepare)
        .expect("external schemas should register");
    let validator = jsonschema::options()
        .with_registry(&registry)
        .build(&checked_in_schema("financial_model_spec.schema.json"))
        .expect("financial model schema and external references compile");
    let errors: Vec<_> = validator
        .iter_errors(fixture)
        .map(|error| error.to_string())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn model_fixture_with_bond() -> Value {
    let mut model: Value =
        serde_json::from_str(include_str!("../data/canonical/financial_model.json"))
            .expect("canonical financial model fixture parses");
    let bond_envelope: Value = serde_json::from_str(include_str!(
        "../../../valuations/tests/instruments/json_examples/bond.json"
    ))
    .expect("canonical bond fixture parses");
    model["capital_structure"] = json!({
        "debt_instruments": [{
            "id": "US912828XG33",
            "spec": bond_envelope["instrument"].clone()
        }]
    });
    model
}

fn normalization_fixture() -> Value {
    json!({
        "target_node": "ebitda",
        "output_node": "adjusted_ebitda",
        "adjustments": [
            {
                "id": "restructuring",
                "name": "Restructuring add-back",
                "value": {
                    "type": "fixed",
                    "amounts": {
                        "2025Q1": 50.0,
                        "2025Q2": 45.0,
                        "2025Q3": 40.0
                    }
                },
                "cap": {
                    "type": "reference",
                    "base_node": "ebitda",
                    "fraction": 0.10
                }
            },
            {
                "id": "management_fee",
                "name": "Management fee",
                "value": {
                    "type": "fraction_of_node",
                    "node_id": "revenue",
                    "fraction": 0.01
                }
            }
        ]
    })
}

fn representative_statement_result() -> StatementResult {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let usd = Money::new(100_000.0, Currency::USD).expect("valid money fixture");
    let mut result = StatementResult::default();
    result.set_cell(
        "revenue",
        period,
        finstack_quant_statements::evaluator::ResultCell::money(usd),
    );
    result.node_value_types.insert(
        "revenue".to_string(),
        NodeValueType::Monetary {
            currency: Currency::USD,
        },
    );

    let breakdown = CashflowBreakdown {
        interest_expense_cash: Money::new(5_000.0, Currency::USD).expect("valid money fixture"),
        interest_income_cash: Some(Money::new(250.0, Currency::USD).expect("valid money fixture")),
        interest_expense_pik: Money::new(500.0, Currency::USD).expect("valid money fixture"),
        principal_payment: Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
        fees: Money::new(100.0, Currency::USD).expect("valid money fixture"),
        debt_balance: Money::new(990_000.0, Currency::USD).expect("valid money fixture"),
        accrued_interest: Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        opening_balance: None,
        scheduled_principal: None,
        mandatory_prepayment: None,
        sweep_prepayment: None,
        voluntary_prepayment: None,
        interest_arrears: None,
        principal_pending: None,
        principal_arrears: None,
        principal_advance_reserve: None,
        scheduled_cash_interest_due: None,
        scheduled_principal_due: None,
        fee_rebates: None,
        repayment_refunds: None,
        funding_proceeds: None,
        funding_principal: None,
        commitment: None,
        lc_outstanding: None,
        undrawn_capacity: None,
        revolver_draw: None,
        prepayment_premium: None,
        distress_cash: None,
        oid_amortization: None,
        oid_write_off: None,
        unamortized_oid: None,
    };
    let mut cashflows = CapitalStructureCashflows::new();
    cashflows.by_instrument.insert(
        "US912828XG33".to_string(),
        IndexMap::from([(period, breakdown.clone())]),
    );
    cashflows.totals.insert(period, breakdown);
    cashflows.reporting_currency = Some(Currency::USD);
    cashflows.equity_distribution.insert(
        period,
        Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
    );
    result.cs_cashflows = Some(cashflows);

    result.check_report = Some(CheckReport {
        outcome: CheckOutcome::Fail,
        results: vec![CheckResult {
            check_id: "balance-sheet".to_string(),
            check_name: "Balance sheet balances".to_string(),
            category: CheckCategory::AccountingIdentity,
            outcome: CheckOutcome::Fail,
            evaluated: 1,
            findings: vec![CheckFinding {
                check_id: "balance-sheet".to_string(),
                severity: Severity::Warning,
                message: "Assets differ from liabilities and equity".to_string(),
                period: Some(period),
                materiality: Some(Materiality {
                    absolute: 100.0,
                    relative: Some(0.0001),
                    reference_value: 1_000_000.0,
                    reference_label: "total_assets".to_string(),
                }),
                nodes: vec!["total_assets".into(), "total_liabilities".into()],
                comparison: None,
                coverage: false,
            }],
            comparisons: Vec::new(),
        }],
        summary: CheckSummary {
            total_checks: 1,
            passed: 0,
            failed: 1,
            incomplete: 0,
            unevaluated: 0,
            errors: 0,
            warnings: 1,
            infos: 0,
        },
    });
    result.meta = EvalStats {
        eval_time_ms: Some(3),
        num_nodes: 1,
        num_periods: 1,
        parallel: false,
        warnings: vec![EvalWarning::DivisionByZero {
            node_id: "interest_coverage".to_string(),
            period,
        }],
    };
    result
}

/// Render a checked-in artifact through the registry.
///
/// The registry supplies metadata and the exact published examples.
fn checked_in_schema(filename: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("schemas/statements/1")
        .join(filename);
    serde_json::from_str(&fs::read_to_string(path).expect("checked-in schema exists"))
        .expect("checked-in schema parses")
}

fn expected_schema(filename: &str) -> Value {
    finstack_quant_statements::schema::ARTIFACTS
        .iter()
        .find(|artifact| artifact.relative_path.ends_with(filename))
        .unwrap_or_else(|| panic!("no registry entry for {filename}"))
        .generate()
        .expect("registry artifact renders")
}

#[test]
fn root_types_generate_typed_schemas() {
    let model = serde_json::to_value(schemars::schema_for!(FinancialModelSpec))
        .expect("financial model schema serializes");
    let result = serde_json::to_value(schemars::schema_for!(StatementResult))
        .expect("statement result schema serializes");

    assert_eq!(model["title"], "FinancialModelSpec");
    assert_eq!(result["title"], "StatementResult");
    assert_eq!(model["properties"]["periods"]["$ref"], "#/$defs/PeriodPlan");
    assert!(model["$defs"]["PeriodPlan"]["properties"]["calendar"].is_object());
    assert!(model["$defs"]["PeriodPlan"]["properties"]["periods"]["items"].is_object());
    assert!(result["properties"]["meta"].is_object());
    assert_eq!(
        model["$defs"]["DebtInstrumentSpec"]["properties"]["spec"]["$ref"],
        "#/$defs/FinancialStatementInstrument"
    );
    let supported_types = model["$defs"]["FinancialStatementInstrument"]["oneOf"]
        .as_array()
        .expect("financial statement instrument schema should be a oneOf")
        .iter()
        .map(|variant| {
            variant["properties"]["type"]["const"]
                .as_str()
                .expect("instrument variant should have a type discriminator")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        supported_types,
        vec![
            "bond",
            "convertible_bond",
            "revolving_credit",
            "term_loan",
            "interest_rate_swap",
            "cap_floor",
            "swaption",
        ]
    );
    assert!(model["$defs"].get("InstrumentJson").is_none());
    assert!(model["$defs"].get("RangeAccrual").is_none());
    assert_eq!(model["$defs"]["SchemaVersion"]["minimum"], 1);
    assert_eq!(
        model["$defs"]["SchemaVersion"]["maximum"],
        ContractDescriptor::VERSION
    );
}

#[test]
fn capital_structure_warning_uses_typed_canonical_values() {
    let warning = EvalWarning::CapitalStructure {
        period: PeriodId::quarter(2025, 1).expect("valid period fixture"),
        warning: CapitalStructureWarning::InterestShortfall {
            instrument_id: "TL".into(),
            amount: 1.5,
        },
    };

    let json = serde_json::to_value(warning).expect("warning should serialize");
    assert_eq!(
        json["capital_structure"]["warning"]["kind"],
        "interest_shortfall"
    );
    assert_eq!(json["capital_structure"]["warning"]["amount"], 1.5);
    // The opening-balance rescaling warning is gone: a mismatch is an error.
    assert!(
        serde_json::from_value::<CapitalStructureWarning>(serde_json::json!({
            "kind": "residual_scale_mismatch",
            "applied_ratio": 1.5
        }))
        .is_err()
    );
}

/// Distress cash keeps its instrument, kind, payment date and signed amount.
#[test]
fn distress_cashflow_uses_typed_canonical_values() {
    let row = finstack_quant_statements::capital_structure::DistressCashflow {
        instrument_id: "TL".into(),
        payment_date: Date::from_calendar_date(2025, Month::March, 31).expect("valid date"),
        kind: CFKind::Recovery,
        amount: finstack_quant_core::money::Money::new(
            -15.0,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("valid money"),
    };
    let json = serde_json::to_value(&row).expect("row should serialize");
    assert_eq!(json["kind"], "recovery");
    assert_eq!(json["payment_date"], "2025-03-31");
    assert_eq!(json["amount"]["amount"], "-15");
    let back: finstack_quant_statements::capital_structure::DistressCashflow =
        serde_json::from_value(json).expect("round trip");
    assert_eq!(back, row);
}

#[test]
fn checked_in_schemas_have_stable_metadata() {
    let model = &checked_in_schema("financial_model_spec.schema.json");
    let result = &checked_in_schema("statement_result.schema.json");

    assert_eq!(
        model["$id"],
        format!("{STATEMENTS_SCHEMA_BASE}financial_model_spec.schema.json")
    );
    assert_eq!(
        result["$id"],
        format!("{STATEMENTS_SCHEMA_BASE}statement_result.schema.json")
    );
    assert_eq!(
        model["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(
        result["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );

    let normalization = &checked_in_schema("normalization_config.schema.json");
    assert_eq!(
        normalization["$id"],
        format!("{STATEMENTS_SCHEMA_BASE}normalization_config.schema.json")
    );
    assert_eq!(
        normalization["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
}

#[test]
fn checked_in_schemas_apply_canonical_decimal_and_date_normalization() {
    let model = &checked_in_schema("financial_model_spec.schema.json");

    assert_eq!(
        model.pointer("/$defs/DecimalWire/pattern"),
        Some(&json!(CANONICAL_DECIMAL_PATTERN))
    );
    let date = jsonschema::options()
        .should_validate_formats(true)
        .build(&model["$defs"]["DateWire"])
        .expect("canonical date schema compiles");
    assert!(date.is_valid(&json!("-0001-01-01")));
    assert!(date.is_valid(&json!("0000-01-01")));
    assert!(!date.is_valid(&json!("-0000-01-01")));
    assert!(!date.is_valid(&json!("2025-13-31")));
}

#[test]
fn normalization_config_schema_exposes_base_mode_reported_default() {
    let schema = &checked_in_schema("normalization_config.schema.json");
    let default_mode =
        serde_json::to_value(CapBaseMode::default()).expect("CapBaseMode default serializes");
    // Pin the wire value so a future default-variant change is caught here,
    // not just in the schema comparison below.
    assert_eq!(default_mode, json!("reported"));
    assert_eq!(
        schema["$defs"]["AdjustmentCap"]["oneOf"][1]["properties"]["base_mode"]["default"],
        default_mode
    );
}

#[test]
fn normalization_config_schema_matches_generated_type() {
    let expected = expected_schema("normalization_config.schema.json");
    assert_eq!(
        &checked_in_schema("normalization_config.schema.json"),
        &expected
    );
}

#[test]
fn normalization_config_schema_validates_supported_variants() {
    validate_fixture(
        &checked_in_schema("normalization_config.schema.json"),
        &normalization_fixture(),
    );
}

#[test]
fn normalization_config_schema_rejects_unknown_adjustment_variant() {
    let mut fixture = normalization_fixture();
    fixture["adjustments"][0]["value"]["type"] = json!("run_rate");
    let validator =
        jsonschema::validator_for(&checked_in_schema("normalization_config.schema.json"))
            .expect("checked-in normalization schema must compile");
    assert!(
        validator.iter_errors(&fixture).next().is_some(),
        "an unsupported AdjustmentValue tag must be rejected"
    );
}

#[test]
fn checked_in_schemas_match_generated_types() {
    let expected_model = expected_schema("financial_model_spec.schema.json");
    let expected_result = expected_schema("statement_result.schema.json");

    assert_eq!(
        &checked_in_schema("financial_model_spec.schema.json"),
        &expected_model
    );
    assert_eq!(
        &checked_in_schema("statement_result.schema.json"),
        &expected_result
    );
}

#[test]
fn checked_in_schemas_validate_canonical_fixtures() {
    let model_fixture = model_fixture_with_bond();
    let result_fixture = serde_json::to_value(representative_statement_result())
        .expect("representative result serializes");

    validate_model_fixture(&model_fixture)
        .unwrap_or_else(|errors| panic!("financial model fixture failed validation: {errors:#?}"));
    validate_fixture(
        &checked_in_schema("statement_result.schema.json"),
        &result_fixture,
    );
    assert_eq!(result_fixture["schema_version"], 1);
}

#[test]
fn financial_model_schema_rejects_invalid_versions_and_debt_specs() {
    let mut fixture = model_fixture_with_bond();
    fixture["schema_version"] = json!(0);
    assert!(
        validate_model_fixture(&fixture).is_err(),
        "schema_version 0 must be rejected"
    );

    fixture["schema_version"] = json!(ContractDescriptor::VERSION + 1);
    assert!(
        validate_model_fixture(&fixture).is_err(),
        "schema versions above the current version must be rejected"
    );

    fixture["schema_version"] = json!(ContractDescriptor::VERSION);
    fixture["capital_structure"]["debt_instruments"][0]["spec"] =
        json!({"type": "bond", "spec": {}});
    assert!(
        validate_model_fixture(&fixture).is_err(),
        "typed debt instruments must satisfy the canonical instrument schema"
    );

    fixture["capital_structure"]["debt_instruments"][0]["spec"] = json!({
        "type": "range_accrual",
        "spec": {}
    });
    assert!(
        validate_model_fixture(&fixture).is_err(),
        "financial statement debt instruments must reject unsupported instrument types"
    );
}
