//! Schema contract tests for the checked-in margin JSON Schema.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_margin::schema::MarginEnvelope;
use finstack_quant_margin::schema::{ARTIFACTS, MARGIN_SCHEMA_DESCRIPTION, MARGIN_SCHEMA_TITLE};
use finstack_quant_margin::types::{
    CollateralAssetClass, CollateralEligibility, CsaSpec, EligibleCollateralSchedule, ImParameters,
    MarginCall, MaturityConstraints, OtcMarginSpec,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt::Debug;
use time::macros::date;

const CANONICAL_DECIMAL_PATTERN: &str =
    r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$";

fn margin_schema() -> Value {
    serde_json::from_str(include_str!("../../schemas/margin/1/margin.schema.json"))
        .expect("schema JSON should be valid")
}

/// The published `common/1` artifacts margin schemas reference by `$id`.
///
/// They are published by the valuations crate; reading the checked-in files
/// keeps this test on the same documents a host resolver serves. Only the
/// self-contained scalar artifacts margin embeds are loaded: others (such as
/// `instrument_json`) reference further families.
fn common_schema_resources() -> Vec<(String, jsonschema::Resource)> {
    [
        "currency.schema.json",
        "date.schema.json",
        "decimal.schema.json",
        "id.schema.json",
        "money.schema.json",
    ]
    .into_iter()
    .map(|filename| {
        let schema = common_schema(filename);
        let id = schema["$id"]
            .as_str()
            .unwrap_or_else(|| panic!("{filename} is missing $id"))
            .to_string();
        (id, jsonschema::Resource::from_contents(schema))
    })
    .collect()
}

fn common_schema(filename: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../valuations/schemas/common/1")
        .join(filename);
    serde_json::from_str(&std::fs::read_to_string(&path).expect("read common schema"))
        .expect("common schema JSON should be valid")
}

fn validate_fixture(schema: &Value, fixture: &Value) -> Result<(), Vec<String>> {
    let registry = jsonschema::Registry::new()
        .extend(common_schema_resources())
        .and_then(jsonschema::RegistryBuilder::prepare)
        .expect("common schemas should register");
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(schema)
        .expect("checked-in schema should compile");
    let errors = validator
        .iter_errors(fixture)
        .map(|error| error.to_string())
        .collect::<Vec<_>>();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn csa_fixture() -> Value {
    json!({
        "schema": "finstack_quant.margin/1",
        "csa_spec": CsaSpec::usd_regulatory("USD-OIS").expect("embedded margin registry should load"),
    })
}

fn margin_call_fixture() -> Value {
    json!({
        "schema": "finstack_quant.margin/1",
        "margin_call": MarginCall::vm_post(
            date!(2026 - 07 - 30),
            date!(2026 - 07 - 31),
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
            Money::new(0.0, Currency::USD).expect("valid money fixture"),
            Money::new(250_000.0, Currency::USD).expect("valid money fixture"),
        ),
    })
}

fn assert_fixtures_rejected(schema: &Value, fixtures: Vec<(&str, Value)>) {
    let accepted = fixtures
        .into_iter()
        .filter_map(|(name, fixture)| validate_fixture(schema, &fixture).is_ok().then_some(name))
        .collect::<Vec<_>>();
    assert!(
        accepted.is_empty(),
        "invalid fixtures were accepted: {accepted:?}"
    );
}

fn assert_csa_fixtures_rejected_by_schema_and_serde(
    schema: &Value,
    fixtures: Vec<(&str, &str, Value)>,
) {
    for (name, field, fixture) in fixtures {
        assert!(
            validate_fixture(schema, &fixture).is_err(),
            "{name} must be rejected by the published schema"
        );
        let error = serde_json::from_value::<CsaSpec>(fixture["csa_spec"].clone())
            .expect_err("invalid CSA must fail deserialization");
        assert!(
            error.to_string().contains(field),
            "{name} deserialization error must identify {field}: {error}"
        );
    }
}

fn assert_round_trip<T>(value: &T)
where
    T: Debug + DeserializeOwned + PartialEq + Serialize,
{
    let json = serde_json::to_value(value).expect("valid margin value must serialize");
    let round_tripped =
        serde_json::from_value::<T>(json).expect("serialized margin value must deserialize");
    assert_eq!(&round_tripped, value);
}

fn assert_serialization_rejects<T: Serialize>(value: &T, field: &str) {
    let error = serde_json::to_value(value).expect_err("invalid margin value must not serialize");
    assert!(
        error.to_string().contains(field),
        "serialization error must identify {field}: {error}"
    );
}

fn assert_described_one_of_enum(schema_name: &str, schema: &Value) {
    assert!(
        schema.get("enum").is_none(),
        "{schema_name} should use oneOf/const variants instead of enum"
    );
    let variants = schema
        .get("oneOf")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("{schema_name} should declare oneOf variants"));
    assert!(
        variants.iter().all(|variant| {
            variant.get("const").and_then(Value::as_str).is_some()
                && variant.get("description").and_then(Value::as_str).is_some()
        }),
        "{schema_name} oneOf variants should have const and description"
    );
}

#[test]
fn checked_in_schema_matches_generated_margin_contract() {
    assert_eq!(
        margin_schema(),
        ARTIFACTS[0]
            .generate()
            .expect("margin schema should generate")
    );
}

#[test]
fn margin_schema_preserves_canonical_metadata_and_nested_types() {
    let schema = margin_schema();
    assert_eq!(schema["$id"], ARTIFACTS[0].id);
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(schema["title"], MARGIN_SCHEMA_TITLE);
    assert_eq!(schema["description"], MARGIN_SCHEMA_DESCRIPTION);
    let root_variants = schema["anyOf"]
        .as_array()
        .expect("serde-derived untagged root should be an anyOf union");
    assert_eq!(root_variants.len(), 3);
    for variant in root_variants {
        assert_eq!(variant["additionalProperties"], false);
        assert_eq!(
            variant["properties"]["schema"]["$ref"],
            "#/$defs/MarginSchema"
        );
    }
    // The marker is a one-variant enum, so the emitter collapses schemars'
    // single-branch `oneOf` wrapper and the `const` sits on the definition.
    assert_eq!(
        schema["$defs"]["MarginSchema"]["const"],
        "finstack_quant.margin/1"
    );
    assert!(
        schema["$defs"]["MarginSchema"].get("oneOf").is_none(),
        "a single-branch union must not survive into a published artifact"
    );
    assert_eq!(
        schema["$defs"]["OtcMarginSpec"]["properties"]["csa"]["$ref"],
        "#/$defs/CsaSpec"
    );
    assert_eq!(
        schema["$defs"]["VmParameters"]["properties"]["threshold"]["$ref"],
        "https://finstack_quant.dev/schemas/common/1/money.schema.json",
        "Money amounts reference the published common artifact"
    );
    for shared in ["Currency", "DateWire", "DecimalWire", "Id", "Money"] {
        assert!(
            schema["$defs"].get(shared).is_none(),
            "{shared} must be referenced from common/1, not duplicated locally"
        );
    }
    assert_eq!(
        schema["$defs"]["MarginCall"]["properties"]["call_type"]["$ref"],
        "#/$defs/MarginCallType"
    );
    let asset_class = &schema["$defs"]["CollateralAssetClass"];
    let values: Vec<&str> = asset_class["oneOf"]
        .as_array()
        .expect("derived collateral variants")
        .iter()
        .filter_map(|variant| variant["const"].as_str())
        .collect();
    assert_eq!(
        values,
        [
            "cash",
            "government_bonds",
            "agency_bonds",
            "covered_bonds",
            "corporate_bonds",
            "equity",
            "gold",
            "mutual_funds",
        ]
    );
}

#[test]
fn margin_schema_applies_canonical_decimal_and_date_normalization() {
    let schema = margin_schema();
    let date_ref = json!("https://finstack_quant.dev/schemas/common/1/date.schema.json");

    assert_eq!(
        common_schema("money.schema.json").pointer("/$defs/DecimalWire/pattern"),
        Some(&json!(CANONICAL_DECIMAL_PATTERN))
    );
    assert_eq!(
        common_schema("date.schema.json").pointer("/format"),
        Some(&json!("date"))
    );
    assert_eq!(
        schema.pointer("/$defs/MarginCall/properties/call_date/$ref"),
        Some(&date_ref)
    );
    assert_eq!(
        schema.pointer("/$defs/MarginCall/properties/settlement_date/$ref"),
        Some(&date_ref)
    );

    let vm_schema = registered_schema("VmResult");
    assert_eq!(vm_schema.pointer("/properties/date/$ref"), Some(&date_ref));
    assert_eq!(
        vm_schema.pointer("/properties/settlement_date/$ref"),
        Some(&date_ref)
    );

    let im_schema = registered_schema("ImResult");
    assert_eq!(im_schema.pointer("/properties/as_of/$ref"), Some(&date_ref));
}

#[test]
fn described_margin_enums_use_one_of_const_style() {
    let schema = margin_schema();
    for schema_name in ["ImMethodology", "MarginTenor", "MarginCallType"] {
        let enum_schema = schema
            .pointer(&format!("/$defs/{schema_name}"))
            .unwrap_or_else(|| panic!("{schema_name} should exist in schema"));
        assert_described_one_of_enum(schema_name, enum_schema);
    }
}

#[test]
fn synthetic_margin_schema_validates_representative_union_variants() {
    let schema = margin_schema();
    let csa = CsaSpec::usd_regulatory("USD-OIS").expect("embedded margin registry should load");
    let csa_json = serde_json::to_value(&csa).expect("representative CSA serializes");
    serde_json::from_value::<CsaSpec>(csa_json)
        .expect("representative CSA must satisfy serde constraints");
    let otc = OtcMarginSpec::bilateral_simm(csa.clone());
    let margin_call = MarginCall::vm_post(
        date!(2026 - 07 - 30),
        date!(2026 - 07 - 31),
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        Money::new(250_000.0, Currency::USD).expect("valid money fixture"),
    );
    let fixtures = [
        json!({
            "schema": "finstack_quant.margin/1",
            "otc_margin_spec": otc,
        }),
        json!({
            "schema": "finstack_quant.margin/1",
            "csa_spec": csa,
        }),
        json!({
            "schema": "finstack_quant.margin/1",
            "margin_call": margin_call,
        }),
    ];

    for fixture in fixtures {
        validate_fixture(&schema, &fixture)
            .unwrap_or_else(|errors| panic!("valid fixture was rejected: {errors:#?}"));
        serde_json::from_value::<MarginEnvelope>(fixture)
            .expect("valid fixture should deserialize through the root envelope");
    }
}

#[test]
fn constrained_public_margin_values_serialize_and_round_trip() {
    let maturity = MaturityConstraints {
        min_remaining_years: Some(0.0),
        max_remaining_years: Some(30.0),
    };
    let eligibility = CollateralEligibility {
        asset_class: CollateralAssetClass::GovernmentBonds,
        min_rating: Some("A-".to_string()),
        maturity_constraints: Some(maturity.clone()),
        haircut: 0.02,
        fx_haircut_addon: 0.08,
        concentration_limit: Some(0.5),
    };
    let schedule = EligibleCollateralSchedule {
        eligible: vec![eligibility.clone()],
        default_haircut: Some(0.25),
    };
    let im = ImParameters::for_methodology(
        finstack_quant_margin::types::ImMethodology::Simm,
        Currency::USD,
    )
    .expect("embedded margin registry should load");

    assert_round_trip(&maturity);
    assert_round_trip(&MaturityConstraints::max_maturity(10.0).expect("valid max maturity"));
    assert_round_trip(&eligibility);
    assert_round_trip(&CollateralEligibility::government_bonds(0.02).expect("valid haircut"));
    assert_round_trip(&schedule);
    assert_round_trip(&im);
}

#[test]
fn constrained_public_margin_values_fail_serialization_with_field_names() {
    assert_serialization_rejects(
        &MaturityConstraints {
            min_remaining_years: None,
            max_remaining_years: Some(-0.01),
        },
        "max_remaining_years",
    );

    let maturity = MaturityConstraints {
        min_remaining_years: Some(-0.01),
        ..MaturityConstraints::default()
    };
    assert_serialization_rejects(&maturity, "min_remaining_years");

    let inverted = MaturityConstraints {
        min_remaining_years: Some(5.0),
        max_remaining_years: Some(1.0),
    };
    assert_serialization_rejects(&inverted, "min_remaining_years");
    assert!(
        serde_json::from_str::<MaturityConstraints>(
            r#"{"min_remaining_years":5.0,"max_remaining_years":1.0}"#
        )
        .is_err()
    );

    let mut eligibility = CollateralEligibility::government_bonds(0.02).expect("valid haircut");
    eligibility.haircut = -0.01;
    assert_serialization_rejects(&eligibility, "haircut");
    eligibility.haircut = 0.02;
    eligibility.fx_haircut_addon = 1.01;
    assert_serialization_rejects(&eligibility, "fx_haircut_addon");
    eligibility.fx_haircut_addon = 0.08;
    eligibility.haircut = 0.95;
    assert_serialization_rejects(&eligibility, "fx_haircut_addon");
    eligibility.haircut = 0.02;
    eligibility.concentration_limit = Some(-0.01);
    assert_serialization_rejects(&eligibility, "concentration_limit");

    let schedule = EligibleCollateralSchedule {
        default_haircut: Some(1.01),
        ..EligibleCollateralSchedule::default()
    };
    assert_serialization_rejects(&schedule, "default_haircut");

    let mut im = ImParameters::for_methodology(
        finstack_quant_margin::types::ImMethodology::Simm,
        Currency::USD,
    )
    .expect("embedded margin registry should load");
    im.mpor_days = 0;
    assert_serialization_rejects(&im, "mpor_days");
}

#[test]
fn margin_schema_rejects_invalid_versions_shapes_and_nested_values() {
    let schema = margin_schema();
    let csa = CsaSpec::usd_regulatory("USD-OIS").expect("embedded margin registry should load");
    let invalid_fixtures = [
        json!({
            "schema": "finstack_quant.margin/2",
            "csa_spec": csa,
        }),
        json!({
            "schema": "finstack_quant.margin/1",
            "otc_margin_spec": {
                "settlement_lag": 1
            },
        }),
        json!({
            "schema": "finstack_quant.margin/1",
            "margin_call": {
                "call_date": "2026-07-30",
                "settlement_date": "2026-07-31",
                "call_type": "UnknownCallType",
                "amount": {"amount": "1000000", "currency": "USD"},
                "mtm_trigger": {"amount": "1250000", "currency": "USD"},
                "threshold": {"amount": "0", "currency": "USD"},
                "mta_applied": {"amount": "250000", "currency": "USD"}
            },
        }),
    ];

    for fixture in invalid_fixtures {
        assert!(
            validate_fixture(&schema, &fixture).is_err(),
            "invalid fixture was accepted: {fixture}"
        );
    }
}

#[test]
fn margin_schema_and_serde_reject_non_positive_mpor() {
    let schema = margin_schema();
    let mut fixture = csa_fixture();
    fixture["csa_spec"]["im_params"]["mpor_days"] = json!(0);

    assert_csa_fixtures_rejected_by_schema_and_serde(
        &schema,
        vec![("zero mpor_days", "mpor_days", fixture)],
    );
}

#[test]
fn margin_schema_rejects_non_iso_margin_call_dates() {
    let schema = margin_schema();
    let mut invalid_call_date = margin_call_fixture();
    invalid_call_date["margin_call"]["call_date"] = json!("not-a-date");
    let mut invalid_settlement_date = margin_call_fixture();
    invalid_settlement_date["margin_call"]["settlement_date"] = json!("07/31/2026");

    assert_fixtures_rejected(
        &schema,
        vec![
            ("non-ISO call_date", invalid_call_date),
            ("non-ISO settlement_date", invalid_settlement_date),
        ],
    );
}

#[test]
fn margin_schema_and_serde_reject_out_of_range_collateral_ratios() {
    let schema = margin_schema();
    let mut negative_haircut = csa_fixture();
    negative_haircut["csa_spec"]["eligible_collateral"]["eligible"][0]["haircut"] = json!(-0.01);
    let mut excessive_haircut = csa_fixture();
    excessive_haircut["csa_spec"]["eligible_collateral"]["eligible"][0]["haircut"] = json!(1.01);
    let mut negative_fx_addon = csa_fixture();
    negative_fx_addon["csa_spec"]["eligible_collateral"]["eligible"][0]["fx_haircut_addon"] =
        json!(-0.01);
    let mut excessive_fx_addon = csa_fixture();
    excessive_fx_addon["csa_spec"]["eligible_collateral"]["eligible"][0]["fx_haircut_addon"] =
        json!(1.01);
    let mut negative_concentration = csa_fixture();
    negative_concentration["csa_spec"]["eligible_collateral"]["eligible"][0]["concentration_limit"] =
        json!(-0.01);
    let mut excessive_concentration = csa_fixture();
    excessive_concentration["csa_spec"]["eligible_collateral"]["eligible"][0]["concentration_limit"] =
        json!(1.01);
    let mut negative_default_haircut = csa_fixture();
    negative_default_haircut["csa_spec"]["eligible_collateral"]["default_haircut"] = json!(-0.01);
    let mut excessive_default_haircut = csa_fixture();
    excessive_default_haircut["csa_spec"]["eligible_collateral"]["default_haircut"] = json!(1.01);

    assert_csa_fixtures_rejected_by_schema_and_serde(
        &schema,
        vec![
            ("negative haircut", "haircut", negative_haircut),
            ("excessive haircut", "haircut", excessive_haircut),
            (
                "negative FX haircut add-on",
                "fx_haircut_addon",
                negative_fx_addon,
            ),
            (
                "excessive FX haircut add-on",
                "fx_haircut_addon",
                excessive_fx_addon,
            ),
            (
                "negative concentration limit",
                "concentration_limit",
                negative_concentration,
            ),
            (
                "excessive concentration limit",
                "concentration_limit",
                excessive_concentration,
            ),
            (
                "negative default haircut",
                "default_haircut",
                negative_default_haircut,
            ),
            (
                "excessive default haircut",
                "default_haircut",
                excessive_default_haircut,
            ),
        ],
    );
}

#[test]
fn margin_schema_and_serde_reject_negative_maturity_years() {
    let schema = margin_schema();
    let mut negative_minimum_maturity = csa_fixture();
    negative_minimum_maturity["csa_spec"]["eligible_collateral"]["eligible"][0]["maturity_constraints"] =
        json!({"min_remaining_years": -0.01});
    let mut negative_maximum_maturity = csa_fixture();
    negative_maximum_maturity["csa_spec"]["eligible_collateral"]["eligible"][0]["maturity_constraints"] =
        json!({"max_remaining_years": -0.01});

    assert_csa_fixtures_rejected_by_schema_and_serde(
        &schema,
        vec![
            (
                "negative minimum maturity",
                "min_remaining_years",
                negative_minimum_maturity,
            ),
            (
                "negative maximum maturity",
                "max_remaining_years",
                negative_maximum_maturity,
            ),
        ],
    );
}

/// Render one registered margin artifact by its Rust type name.
fn registered_schema(type_name: &str) -> Value {
    finstack_quant_margin::schema::ARTIFACTS
        .iter()
        .find(|artifact| artifact.type_name() == type_name)
        .unwrap_or_else(|| panic!("{type_name} is not registered"))
        .generate()
        .expect("schema renders")
}

/// Serialize, validate against the registered schema, read back and require
/// the second serialization to match the first.
fn assert_wire_matches_registered_schema<T: Serialize + DeserializeOwned>(
    type_name: &str,
    value: &T,
) -> Value {
    let wire = serde_json::to_value(value).expect("serialize");
    validate_fixture(&registered_schema(type_name), &wire)
        .unwrap_or_else(|errors| panic!("{type_name}: {errors:?}\n{wire}"));
    let back: T = serde_json::from_value(wire.clone()).expect("deserialize");
    assert_eq!(serde_json::to_value(&back).expect("reserialize"), wire);
    wire
}

#[test]
fn schedule_asset_class_schema_matches_its_string_wire() {
    use finstack_quant_margin::calculators::im::ScheduleAssetClass;

    for class in [
        ScheduleAssetClass::InterestRate,
        ScheduleAssetClass::Fx,
        ScheduleAssetClass::Custom("cash_equity".to_string()),
    ] {
        assert_wire_matches_registered_schema("ScheduleAssetClass", &class);
    }
    let schema = registered_schema("ScheduleAssetClass");
    assert!(validate_fixture(&schema, &json!("custom_")).is_err());
    assert!(validate_fixture(&schema, &json!({ "Custom": "x" })).is_err());
}

#[test]
fn frtb_sensitivities_schema_matches_its_sorted_tuple_wire() {
    use finstack_quant_margin::regulatory::frtb::FrtbSensitivities;

    let mut sensitivities = FrtbSensitivities::new(Currency::USD);
    sensitivities
        .add_girr_delta(Currency::USD, "USD-OIS", "5Y", 1_250.0)
        .expect("valid GIRR delta");
    sensitivities
        .add_csr_nonsec_delta("ACME", 3, "5Y", "bond", -400.0)
        .expect("valid CSR delta");
    sensitivities
        .add_equity_delta("SPX", 11, 900.0)
        .expect("valid equity delta");
    sensitivities
        .add_fx_delta(Currency::EUR, Currency::USD, 50.0)
        .expect("valid FX delta");
    sensitivities
        .add_girr_curvature(Currency::USD, 10.0, -12.0)
        .expect("valid GIRR curvature");
    let wire = assert_wire_matches_registered_schema("FrtbSensitivities", &sensitivities);
    assert_eq!(
        wire["girr_delta"],
        json!([["USD", "USD-OIS", "5Y", 1250.0]])
    );
}

#[test]
fn margin_utilization_schema_matches_its_amount_only_wire() {
    use finstack_quant_margin::metrics::MarginUtilization;

    let utilization = MarginUtilization::new(
        Money::new(1_200_000.0, Currency::USD).expect("valid money"),
        Money::new(1_000_000.0, Currency::USD).expect("valid money"),
    )
    .expect("valid utilization");
    let wire = assert_wire_matches_registered_schema("MarginUtilization", &utilization);
    assert!(wire.get("ratio").is_none(), "ratio is derived on decode");
}

#[test]
fn csa_spec_artifact_is_the_envelope_csa_branch_standing_alone() {
    let schema = registered_schema("CsaSpec");
    assert_eq!(
        schema["$id"],
        "https://finstack_quant.dev/schemas/margin/1/csa_spec.schema.json"
    );
    let example = schema["examples"][0].clone();
    assert_eq!(
        example,
        margin_schema()["examples"][0]["csa_spec"],
        "the standalone example is the envelope example's CSA payload"
    );
    assert_wire_matches_registered_schema(
        "CsaSpec",
        &serde_json::from_value::<CsaSpec>(example).expect("example deserializes"),
    );
    assert_wire_matches_registered_schema(
        "CsaSpec",
        &CsaSpec::usd_regulatory("USD-OIS").expect("embedded margin registry should load"),
    );
    let mut unknown_field = schema["examples"][0].clone();
    unknown_field["unexpected"] = json!(true);
    assert!(validate_fixture(&schema, &unknown_field).is_err());
}

#[test]
fn h10_all_seven_wire_types_reject_unknown_fields_in_serde_and_schema() {
    use finstack_quant_margin::metrics::{ExcessCollateral, Haircut01, MarginFundingCost};
    use finstack_quant_margin::regulatory::frtb::{
        FrtbSbaEngine, FrtbSbaResult, FrtbSensitivities, RraoPosition,
    };
    use finstack_quant_margin::regulatory::sa_ccr::{EadResult, SaCcrEngine};
    use finstack_quant_margin::types::ClearingStatus;

    // 1. ExcessCollateral
    let excess_schema = registered_schema("ExcessCollateral");
    let mut excess = serde_json::to_value(
        ExcessCollateral::new(
            Money::from((120_i64, Currency::USD)),
            Money::from((100_i64, Currency::USD)),
        )
        .expect("valid excess"),
    )
    .expect("serialize excess");
    excess["unknown_field"] = json!(1);
    assert!(validate_fixture(&excess_schema, &excess).is_err());
    assert!(
        serde_json::from_value::<ExcessCollateral>(excess)
            .expect_err("unknown field rejected")
            .to_string()
            .contains("unknown field")
    );

    // 2. MarginFundingCost
    let funding_schema = registered_schema("MarginFundingCost");
    let mut funding = serde_json::to_value(
        MarginFundingCost::calculate(Money::from((10_000_000_i64, Currency::USD)), 0.05, 0.03)
            .expect("valid funding cost"),
    )
    .expect("serialize funding cost");
    funding["unknown_field"] = json!(1);
    assert!(validate_fixture(&funding_schema, &funding).is_err());
    assert!(
        serde_json::from_value::<MarginFundingCost>(funding)
            .expect_err("unknown field rejected")
            .to_string()
            .contains("unknown field")
    );

    // 3. Haircut01
    let h01_schema = registered_schema("Haircut01");
    let mut h01 = serde_json::to_value(
        Haircut01::calculate(Money::from((5_000_000_i64, Currency::USD)), 0.02)
            .expect("valid haircut01"),
    )
    .expect("serialize haircut01");
    h01["unknown_field"] = json!(1);
    assert!(validate_fixture(&h01_schema, &h01).is_err());
    assert!(
        serde_json::from_value::<Haircut01>(h01)
            .expect_err("unknown field rejected")
            .to_string()
            .contains("unknown field")
    );

    // 4. RraoPosition (direct serde + embedded in FrtbSensitivities schema)
    let rrao_bad = json!({
        "instrument_id": "EXOTIC-1",
        "notional": 1_000_000.0,
        "is_exotic": true,
        "unknown_field": 1
    });
    assert!(
        serde_json::from_value::<RraoPosition>(rrao_bad.clone())
            .expect_err("unknown field on RraoPosition rejected")
            .to_string()
            .contains("unknown field")
    );
    let frtb_sens_schema = registered_schema("FrtbSensitivities");
    let frtb_with_bad_rrao = json!({
        "base_currency": "USD",
        "rrao_exotic_notionals": [rrao_bad]
    });
    assert!(validate_fixture(&frtb_sens_schema, &frtb_with_bad_rrao).is_err());
    assert!(serde_json::from_value::<FrtbSensitivities>(frtb_with_bad_rrao).is_err());

    // 5. FrtbSbaResult
    let frtb_res_schema = registered_schema("FrtbSbaResult");
    let mut frtb_res = serde_json::to_value(
        FrtbSbaEngine::default()
            .calculate(&FrtbSensitivities::new(Currency::USD))
            .expect("empty FRTB"),
    )
    .expect("serialize FRTB result");
    frtb_res["unknown_field"] = json!(1);
    assert!(validate_fixture(&frtb_res_schema, &frtb_res).is_err());
    assert!(
        serde_json::from_value::<FrtbSbaResult>(frtb_res)
            .expect_err("unknown field on FrtbSbaResult rejected")
            .to_string()
            .contains("unknown field")
    );

    // 6. EadResult
    let ead_schema = registered_schema("EadResult");
    let ns_cfg = finstack_quant_margin::regulatory::sa_ccr::SaCcrNettingSetConfig::unmargined(
        finstack_quant_margin::types::NettingSetId::bilateral("CPTY", "CSA"),
        0.0,
        date!(2025 - 01 - 15),
    );
    let mut ead_res = serde_json::to_value(
        SaCcrEngine::default()
            .calculate_ead(&[], &ns_cfg)
            .expect("empty SA-CCR"),
    )
    .expect("serialize EadResult");
    ead_res["unknown_field"] = json!(1);
    assert!(validate_fixture(&ead_schema, &ead_res).is_err());
    assert!(
        serde_json::from_value::<EadResult>(ead_res)
            .expect_err("unknown field on EadResult rejected")
            .to_string()
            .contains("unknown field")
    );

    // 7. ClearingStatus::Cleared { ccp } (direct serde + embedded in margin.schema.json)
    let bad_status = json!({ "cleared": { "ccp": "LCH", "unknown_field": 1 } });
    assert!(
        serde_json::from_value::<ClearingStatus>(bad_status.clone())
            .expect_err("unknown field on ClearingStatus rejected")
            .to_string()
            .contains("unknown field")
    );
    let mut otc = serde_json::to_value(OtcMarginSpec::bilateral_simm(
        CsaSpec::usd_regulatory("USD-OIS").expect("USD CSA"),
    ))
    .expect("serialize OTC spec");
    otc["clearing_status"] = bad_status;
    let otc_envelope = json!({
        "schema": "finstack_quant.margin/1",
        "otc_margin_spec": otc
    });
    assert!(validate_fixture(&margin_schema(), &otc_envelope).is_err());
    assert!(serde_json::from_value::<MarginEnvelope>(otc_envelope).is_err());
}

#[test]
fn f15_partial_frtb_sensitivities_and_date_wire_schema_contracts() {
    use finstack_quant_margin::regulatory::frtb::FrtbSensitivities;

    let frtb_schema = registered_schema("FrtbSensitivities");

    // Minimal payload with only base_currency succeeds in both schema and serde.
    let minimal = json!({ "base_currency": "USD" });
    validate_fixture(&frtb_schema, &minimal).expect("minimal FRTB payload valid against schema");
    let parsed_min: FrtbSensitivities =
        serde_json::from_value(minimal).expect("minimal FRTB payload deserializes");
    assert_eq!(parsed_min, FrtbSensitivities::new(Currency::USD));

    // Partial payload with one populated array matches builder output.
    let partial = json!({
        "base_currency": "USD",
        "girr_delta": [["USD", "USD-OIS", "5Y", 100.0]],
        "equity_delta": [["AAPL", 1, 250.0]]
    });
    validate_fixture(&frtb_schema, &partial).expect("partial FRTB payload valid against schema");
    let parsed_partial: FrtbSensitivities =
        serde_json::from_value(partial).expect("partial FRTB payload deserializes");
    let mut expected = FrtbSensitivities::new(Currency::USD);
    expected
        .add_girr_delta(Currency::USD, "USD-OIS", "5Y", 100.0)
        .expect("valid GIRR delta");
    expected
        .add_equity_delta("AAPL", 1, 250.0)
        .expect("valid equity delta");
    assert_eq!(parsed_partial, expected);

    // Missing base_currency, unknown field, duplicate key, and invalid tenor still fail.
    for bad in [
        json!({}),
        json!({ "base_currency": "USD", "unknown_field": [] }),
        json!({
            "base_currency": "USD",
            "equity_delta": [["AAPL", 1, 100.0], ["AAPL", 1, 200.0]]
        }),
        json!({
            "base_currency": "USD",
            "girr_delta": [["USD", "USD-OIS", "7Y", 100.0]]
        }),
    ] {
        assert!(
            serde_json::from_value::<FrtbSensitivities>(bad).is_err(),
            "invalid partial FRTB payload must fail"
        );
    }

    // VmResult and ImResult schemas reject non-ISO dates via common/1/date.schema.json.
    let vm_schema = registered_schema("VmResult");
    let mut vm_bad = vm_schema["examples"][0].clone();
    vm_bad["date"] = json!("not-a-date");
    assert!(validate_fixture(&vm_schema, &vm_bad).is_err());

    let mut vm_bad_settle = vm_schema["examples"][0].clone();
    vm_bad_settle["settlement_date"] = json!("07/31/2026");
    assert!(validate_fixture(&vm_schema, &vm_bad_settle).is_err());

    let im_schema = registered_schema("ImResult");
    let mut im_bad = im_schema["examples"][0].clone();
    im_bad["as_of"] = json!("not-a-date");
    assert!(validate_fixture(&im_schema, &im_bad).is_err());
}

#[test]
fn f18_trait_parity_derives_and_simm_credit_sector_display() {
    use finstack_quant_margin::SimmVersion;
    use finstack_quant_margin::regulatory::frtb::{
        CorrelationScenario, FrtbRiskClass, FrtbSbaEngine,
    };
    use finstack_quant_margin::regulatory::sa_ccr::SaCcrEngine;
    use finstack_quant_margin::types::{NettingSetId, SimmCreditSector};
    use finstack_quant_margin::xva::mva::{
        ImDecayProfile, ImProfile, ImProjectionBasis, ImProjectionSpec, MarginFundingSpread,
        MvaInterval, MvaPoint, MvaResult,
    };
    use finstack_quant_margin::xva::types::{
        ExposureBasis, ExposureDiagnostics, ExposureProfile, FundingConfig, XvaResult,
    };

    // FrtbSbaEngine: Clone
    let frtb_engine =
        FrtbSbaEngine::new(vec![CorrelationScenario::Medium], vec![FrtbRiskClass::Girr])
            .expect("valid FRTB engine");
    let frtb_cloned = frtb_engine.clone();
    assert_eq!(frtb_cloned.scenarios(), frtb_engine.scenarios());
    assert_eq!(frtb_cloned.risk_classes(), frtb_engine.risk_classes());

    // SaCcrEngine: Clone + Copy
    fn assert_copy_clone<T: Copy + Clone>(v: T) -> T {
        v
    }
    let saccr_engine = SaCcrEngine::with_alpha(1.5).expect("valid alpha");
    let saccr_copied = assert_copy_clone(saccr_engine);
    let saccr_second = saccr_engine;
    assert_eq!(saccr_copied.alpha(), 1.5);
    assert_eq!(saccr_second.alpha(), 1.5);

    // All 12 XVA/MVA types derive PartialEq.
    let basis = ImProjectionBasis::SimmDecay {
        source_id: "src-1".to_string(),
        netting_set: NettingSetId::bilateral("CPTY", "CSA"),
        version: SimmVersion::V2_6,
        decay: ImDecayProfile::Constant,
    };
    assert_eq!(basis, basis.clone());

    let im_profile = ImProfile {
        as_of: date!(2025 - 01 - 15),
        currency: Currency::USD,
        basis,
        dates: vec![date!(2025 - 01 - 15), date!(2026 - 01 - 15)],
        im_values: vec![1_000_000.0, 1_000_000.0],
    };
    assert_eq!(im_profile, im_profile.clone());

    let im_spec = ImProjectionSpec {
        as_of: date!(2025 - 01 - 15),
        currency: Currency::USD,
        netting_set: NettingSetId::bilateral("CPTY", "CSA"),
        scope_source: "run-1".to_string(),
        dates: vec![date!(2025 - 01 - 15), date!(2026 - 01 - 15)],
        decay: ImDecayProfile::Constant,
    };
    assert_eq!(im_spec, im_spec.clone());

    let spread = MarginFundingSpread::Flat { spread_bp: 50.0 };
    assert_eq!(spread, spread.clone());

    let mva_point = MvaPoint {
        date: date!(2025 - 01 - 15),
        expected_im: 1_000_000.0,
        spread_bp: 50.0,
        discount_factor: 1.0,
        own_survival: 1.0,
        counterparty_survival: 1.0,
    };
    assert_eq!(mva_point, mva_point.clone());

    let mva_interval = MvaInterval {
        start: mva_point.clone(),
        end: mva_point,
        years: 1.0,
        contribution: 5_000.0,
    };
    assert_eq!(mva_interval, mva_interval.clone());

    let mva_result = MvaResult {
        mva: 5_000.0,
        average_im: 1_000_000.0,
        im_profile: im_profile.clone(),
        intervals: vec![mva_interval],
    };
    assert_eq!(mva_result, mva_result.clone());

    let funding_cfg = FundingConfig {
        funding_spread_bp: 50.0,
        funding_benefit_bp: Some(25.0),
        im_profile: Some(im_profile),
        margin_funding_spread: Some(spread),
    };
    assert_eq!(funding_cfg, funding_cfg.clone());

    let xva_result = XvaResult {
        cva: 100.0,
        dva: Some(20.0),
        fva: Some(10.0),
        mva: Some(5_000.0),
        mva_detail: Some(mva_result),
        total_xva: 5_090.0,
        epe_profile: vec![(0.0, 1000.0)],
        ene_profile: vec![(0.0, 500.0)],
        max_epe: 1000.0,
        effective_epe_profile: vec![(0.0, 1000.0)],
        effective_epe: 1000.0,
        cva_rows: vec![],
        dva_rows: None,
        fva_rows: None,
        meta: finstack_quant_core::config::ResultsMeta::default(),
    };
    assert_eq!(xva_result, xva_result.clone());

    let diagnostics = ExposureDiagnostics::default();
    assert_eq!(diagnostics, diagnostics.clone());

    let exp_basis = ExposureBasis::External {
        source_id: "src".to_string(),
        policy_id: "pol".to_string(),
    };
    assert_eq!(exp_basis, exp_basis.clone());

    let exp_profile = ExposureProfile {
        as_of: date!(2025 - 01 - 15),
        currency: Currency::USD,
        basis: exp_basis,
        dates: vec![date!(2025 - 01 - 15), date!(2026 - 01 - 15)],
        times: vec![0.0, 1.0],
        mtm_values: vec![0.0, 0.0],
        epe: vec![100.0, 100.0],
        ene: vec![0.0, 0.0],
        diagnostics,
    };
    assert_eq!(exp_profile, exp_profile.clone());

    // Exhaustive 13-variant SimmCreditSector Display <-> FromStr <-> serde round-trip.
    let all_sectors = [
        (SimmCreditSector::Sovereign, "sovereign"),
        (SimmCreditSector::Financial, "financial"),
        (SimmCreditSector::BasicMaterials, "basic_materials"),
        (SimmCreditSector::ConsumerGoods, "consumer_goods"),
        (SimmCreditSector::TechnologyMedia, "technology_media"),
        (SimmCreditSector::HealthCare, "health_care"),
        (SimmCreditSector::HighYieldSovereign, "high_yield_sovereign"),
        (SimmCreditSector::HighYieldFinancial, "high_yield_financial"),
        (
            SimmCreditSector::HighYieldBasicMaterials,
            "high_yield_basic_materials",
        ),
        (
            SimmCreditSector::HighYieldConsumerGoods,
            "high_yield_consumer_goods",
        ),
        (
            SimmCreditSector::HighYieldTechnologyMedia,
            "high_yield_technology_media",
        ),
        (
            SimmCreditSector::HighYieldHealthCare,
            "high_yield_health_care",
        ),
        (SimmCreditSector::Residual, "residual"),
    ];
    for (sector, expected_label) in all_sectors {
        let rendered = sector.to_string();
        assert_eq!(rendered, expected_label);
        assert_eq!(
            rendered
                .parse::<SimmCreditSector>()
                .expect("Display label must parse back"),
            sector
        );
        assert_eq!(
            serde_json::to_value(sector).expect("sector serializes"),
            json!(expected_label)
        );
    }
}
