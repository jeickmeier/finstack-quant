//! JSON Schema contract tests for the published scenario specification.

use finstack_quant_valuations::pricer::InstrumentType;
use serde_json::{Value, json};

/// Render through the registry: only that path applies the packager, the
/// single-branch-union collapse and examples, which is what is checked in.
fn generated_schema() -> Value {
    finstack_quant_scenarios::schema::ARTIFACTS[0]
        .generate()
        .expect("scenario schema generates")
}

fn checked_in_schema() -> Value {
    serde_json::from_str(include_str!(
        "../../schemas/scenarios/1/scenario.schema.json"
    ))
    .expect("checked-in scenario schema parses")
}

fn validate(schema: &Value, fixture: &Value) -> Result<(), Vec<String>> {
    let validator = jsonschema::validator_for(schema).expect("scenario schema compiles");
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

#[test]
fn checked_in_scenario_schema_validates_canonical_fixture() {
    let fixture: Value = serde_json::from_str(include_str!("../data/canonical/scenario.json"))
        .expect("canonical scenario fixture parses");

    validate(&checked_in_schema(), &fixture)
        .unwrap_or_else(|errors| panic!("canonical scenario failed validation: {errors:#?}"));
}

#[test]
fn checked_in_scenario_schema_rejects_malformed_nested_operation() {
    let mut fixture: Value = serde_json::from_str(include_str!("../data/canonical/scenario.json"))
        .expect("canonical scenario fixture parses");
    fixture["operations"][0] = json!({
        "kind": "curve_parallel_bp",
        "curve_kind": "discount",
        "curve_id": "USD-OIS",
        "bp": "fifty"
    });

    assert!(
        validate(&checked_in_schema(), &fixture).is_err(),
        "typed scenario schema must reject an invalid nested operation"
    );
}

#[test]
fn checked_in_scenario_schema_rejects_invalid_instrument_type() {
    let mut fixture: Value = serde_json::from_str(include_str!("../data/canonical/scenario.json"))
        .expect("canonical scenario fixture parses");
    fixture["operations"][0] = json!({
        "kind": "instrument_price_pct_by_type",
        "instrument_types": ["NotAnInstrumentType"],
        "pct": -5.0
    });

    assert!(
        validate(&checked_in_schema(), &fixture).is_err(),
        "typed scenario schema must reject an unknown instrument type"
    );
}

#[test]
fn checked_in_scenario_schema_accepts_serde_instrument_type_value() {
    let mut fixture: Value = serde_json::from_str(include_str!("../data/canonical/scenario.json"))
        .expect("canonical scenario fixture parses");
    let instrument_type =
        serde_json::to_value(InstrumentType::Bond).expect("instrument type serializes");
    assert_eq!(instrument_type, json!("bond"));
    fixture["operations"][0] = json!({
        "kind": "instrument_price_pct_by_type",
        "instrument_types": [instrument_type],
        "pct": -5.0
    });

    validate(&checked_in_schema(), &fixture)
        .unwrap_or_else(|errors| panic!("serde instrument type failed validation: {errors:#?}"));
}

#[test]
fn checked_in_schema_matches_generated_type_and_metadata() {
    let schema = checked_in_schema();

    assert_eq!(schema, generated_schema());
    assert_eq!(
        schema["$id"],
        "https://finstack_quant.dev/schemas/scenarios/1/scenario.schema.json"
    );
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
}

#[test]
fn checked_in_schema_keeps_meaningful_nested_validation() {
    let schema = checked_in_schema();

    assert!(
        schema
            .pointer("/$defs/InstrumentType/oneOf")
            .and_then(Value::as_array)
            .is_some_and(|variants| variants.len() > 50)
    );
    assert!(
        schema
            .pointer("/$defs/OperationSpec/oneOf")
            .and_then(Value::as_array)
            .is_some_and(|variants| variants.len() > 10)
    );
    assert!(
        schema.pointer("/properties/operations").is_some(),
        "the root is the bare ScenarioSpec, not an envelope"
    );
    assert!(schema.pointer("/properties/schema").is_none());
}

/// The published example round-trips through the Rust type, and an unknown
/// field is rejected.
#[test]
fn scenario_schema_example_round_trips_and_rejects_unknown_fields() {
    let schema = checked_in_schema();
    let example = schema["examples"][0].clone();
    let spec: finstack_quant_scenarios::ScenarioSpec =
        serde_json::from_value(example.clone()).expect("example deserializes");
    assert_eq!(
        serde_json::to_value(&spec).expect("spec serializes"),
        example,
        "example round-trips through the Rust type"
    );
    let mut unknown_field = example;
    unknown_field["unexpected"] = json!(true);
    assert!(validate(&schema, &unknown_field).is_err());
}
