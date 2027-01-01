//! JSON Schema contract tests for factor-model configuration envelopes.

use finstack_quant_factor::FactorModelConfigEnvelope;
use finstack_quant_factor::schema::ARTIFACTS;
use serde_json::{Value, json};

/// Render the registry metadata and examples along with the derived graph.
const FACTOR_MODEL_SCHEMA_FILENAME: &str = "factor_model_config.schema.json";
const CREDIT_FACTOR_MODEL_SCHEMA_FILENAME: &str = "credit_factor_model.schema.json";
const CREDIT_CALIBRATION_CONFIG_SCHEMA_FILENAME: &str = "credit_calibration_config.schema.json";
const CREDIT_CALIBRATION_INPUTS_SCHEMA_FILENAME: &str = "credit_calibration_inputs.schema.json";

fn registry_artifact(filename: &str) -> &'static finstack_quant_core::schema::SchemaArtifact {
    ARTIFACTS
        .iter()
        .find(|artifact| artifact.relative_path.ends_with(filename))
        .unwrap_or_else(|| panic!("no registry entry for {filename}"))
}

fn registry_schema(filename: &str) -> Value {
    registry_artifact(filename)
        .generate()
        .expect("registry artifact renders")
}

fn generated_schema() -> Value {
    registry_schema(FACTOR_MODEL_SCHEMA_FILENAME)
}

fn checked_in_schema() -> Value {
    serde_json::from_str(include_str!(
        "../../schemas/factor_model/1/factor_model_config.schema.json"
    ))
    .expect("checked-in factor-model schema parses")
}

fn assert_date_wire(schema: &Value) {
    let date = jsonschema::options()
        .should_validate_formats(true)
        .build(&schema["$defs"]["DateWire"])
        .expect("canonical date schema compiles");
    assert!(date.is_valid(&json!("-0001-01-01")));
    assert!(date.is_valid(&json!("0000-01-01")));
    assert!(!date.is_valid(&json!("-0000-01-01")));
    assert!(!date.is_valid(&json!("2025-13-31")));
}

fn validate(schema: &Value, fixture: &Value) -> Result<(), Vec<String>> {
    let validator = jsonschema::validator_for(schema).expect("factor-model schema compiles");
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

fn credit_calibration_config_fixture() -> Value {
    json!({
        "policy": "globally_off",
        "hierarchy": {"levels": ["rating"]},
        "min_bucket_size_per_level": {"per_level": [5]},
        "vol_model": "sample",
        "covariance_strategy": "diagonal",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "bucket_weighting": "equal",
        "correlation_repair": {"max_iter":200,"tol":1e-10,"max_distance":0.25},
        "min_residual_peers": 2
    })
}

#[test]
fn checked_in_envelope_schema_validates_canonical_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json"))
            .expect("canonical factor-model fixture parses");

    validate(&checked_in_schema(), &fixture)
        .unwrap_or_else(|errors| panic!("canonical factor-model failed validation: {errors:#?}"));
}

#[test]
fn checked_in_envelope_schema_rejects_malformed_nested_covariance() {
    let mut fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json"))
            .expect("canonical factor-model fixture parses");
    fixture["config"]["covariance"]["data"] = json!("not-a-matrix");

    assert!(
        validate(&checked_in_schema(), &fixture).is_err(),
        "typed factor-model schema must reject malformed nested covariance data"
    );
}

#[test]
fn checked_in_envelope_schema_accepts_serde_bump_units_value() {
    let mut fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json"))
            .expect("canonical factor-model fixture parses");
    fixture["config"]["factors"] = json!([{
        "id": "rates:usd",
        "factor_type": "rates",
        "market_mapping": {
            "curve_parallel": {
                "curve_ids": ["USD-OIS"],
                "units": "rate_bp"
            }
        }
    }]);

    let schema = checked_in_schema();
    validate(&schema, &fixture)
        .unwrap_or_else(|errors| panic!("serde bump units failed validation: {errors:#?}"));

    fixture["config"]["factors"][0]["market_mapping"]["curve_parallel"]["units"] =
        json!("not_a_bump_unit");
    assert!(
        validate(&schema, &fixture).is_err(),
        "typed factor-model schema must reject unknown bump units"
    );
}

#[test]
fn checked_in_envelope_schema_rejects_wrong_contract_marker() {
    let mut fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json"))
            .expect("canonical factor-model fixture parses");
    fixture["schema"] = json!("finstack_quant.factor_model_config/999");

    assert!(
        validate(&checked_in_schema(), &fixture).is_err(),
        "factor-model schema must require the current contract marker"
    );
}

#[test]
fn checked_in_envelope_schema_rejects_unknown_covariance_field() {
    let mut fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json"))
            .expect("canonical factor-model fixture parses");
    fixture["config"]["covariance"]["unexpected"] = json!(true);

    assert!(
        validate(&checked_in_schema(), &fixture).is_err(),
        "covariance schema must reject fields denied by custom deserialization"
    );
}

#[test]
fn checked_in_schema_matches_generated_type_and_metadata() {
    let schema = checked_in_schema();

    assert_eq!(schema, generated_schema());
    assert_eq!(
        schema["$id"],
        registry_artifact(FACTOR_MODEL_SCHEMA_FILENAME).id
    );
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
}

#[test]
fn checked_in_schema_keeps_meaningful_nested_validation() {
    let schema = checked_in_schema();

    assert!(schema.pointer("/$defs/FactorModelConfig").is_some());
    assert!(schema.pointer("/$defs/FactorCovarianceMatrix").is_some());
    assert_eq!(
        schema.pointer("/$defs/FactorCovarianceMatrix/additionalProperties"),
        Some(&json!(false))
    );
    assert_eq!(
        schema.pointer("/$defs/FactorCovarianceMatrix/required"),
        Some(&json!(["factor_ids", "n", "data"]))
    );
    let bump_units: Vec<_> = schema
        .pointer("/$defs/BumpUnits/oneOf")
        .and_then(Value::as_array)
        .expect("bump units must be a finite union")
        .iter()
        .filter_map(|variant| variant.get("const").and_then(Value::as_str))
        .collect();
    assert_eq!(bump_units, ["rate_bp", "percent", "fraction", "factor"]);
    assert!(
        schema
            .pointer("/$defs/MatchingConfig/oneOf")
            .and_then(Value::as_array)
            .is_some_and(|variants| variants.len() >= 4)
    );
    assert_eq!(
        schema.pointer("/properties/config/$ref"),
        Some(&json!("#/$defs/FactorModelConfig"))
    );
}

#[test]
fn credit_factor_model_schema_rejects_malformed_nested_config() {
    let schema = registry_schema(CREDIT_FACTOR_MODEL_SCHEMA_FILENAME);
    let mut fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/credit_factor_model.json"))
            .expect("canonical credit factor model fixture parses");
    fixture["config"]["covariance"]["data"] = json!("not-a-matrix");

    assert!(
        validate(&schema, &fixture).is_err(),
        "credit factor model schema must reject malformed nested factor-model config"
    );
}

#[test]
fn credit_factor_model_schema_matches_generated_type_and_metadata() {
    let schema = registry_schema(CREDIT_FACTOR_MODEL_SCHEMA_FILENAME);

    assert_eq!(
        schema["$id"],
        registry_artifact(CREDIT_FACTOR_MODEL_SCHEMA_FILENAME).id
    );
    assert_eq!(
        schema["$defs"]["CreditFactorModelSchema"]["oneOf"][0]["const"],
        "finstack_quant.credit_factor_model/1"
    );
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["$defs"]["DateRange"]["additionalProperties"], false);
    assert!(
        schema["$defs"]["CreditCalibrationDiagnostics"]
            .get("additionalProperties")
            .is_none(),
        "open diagnostics type must match serde and accept extension fields"
    );

    assert_date_wire(&schema);
    assert_eq!(
        schema.pointer("/properties/as_of/$ref"),
        Some(&json!("#/$defs/DateWire"))
    );
}

#[test]
fn credit_factor_model_schema_validates_canonical_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/credit_factor_model.json"))
            .expect("canonical credit factor model fixture parses");

    validate(
        &registry_schema(CREDIT_FACTOR_MODEL_SCHEMA_FILENAME),
        &fixture,
    )
    .unwrap_or_else(|errors| panic!("canonical credit factor model failed: {errors:#?}"));
}

#[test]
fn credit_factor_model_schema_matches_nested_serde_strictness() {
    let schema = registry_schema(CREDIT_FACTOR_MODEL_SCHEMA_FILENAME);
    let fixture: Value =
        serde_json::from_str(include_str!("../data/canonical/credit_factor_model.json"))
            .expect("canonical credit factor model fixture parses");

    let mut wrong_version = fixture.clone();
    wrong_version["schema"] = json!("finstack_quant.credit_factor_model/999");
    assert!(validate(&schema, &wrong_version).is_err());

    let mut unqualified = fixture.clone();
    unqualified["issuer_betas"][0]["adder_vol_source"] = json!("default");
    assert!(validate(&schema, &unqualified).is_err());

    let mut no_decisions = fixture.clone();
    no_decisions["issuer_betas"][0]
        .as_object_mut()
        .unwrap()
        .remove("loadings");
    assert!(validate(&schema, &no_decisions).is_err());

    let mut closed_nested = fixture.clone();
    closed_nested["calibration_window"]["unexpected"] = json!(true);
    assert!(validate(&schema, &closed_nested).is_err());

    let mut open_diagnostics = fixture;
    open_diagnostics["diagnostics"]["future_metric"] = json!({"value": 1});
    validate(&schema, &open_diagnostics)
        .unwrap_or_else(|errors| panic!("open diagnostics extension failed: {errors:#?}"));
}

#[test]
fn credit_calibration_schemas_match_generated_types_and_embedded_apis() {
    let config = registry_schema(CREDIT_CALIBRATION_CONFIG_SCHEMA_FILENAME);
    let inputs = registry_schema(CREDIT_CALIBRATION_INPUTS_SCHEMA_FILENAME);

    assert_eq!(
        config["$id"],
        registry_artifact(CREDIT_CALIBRATION_CONFIG_SCHEMA_FILENAME).id
    );
    assert_eq!(
        inputs["$id"],
        registry_artifact(CREDIT_CALIBRATION_INPUTS_SCHEMA_FILENAME).id
    );
    assert_eq!(config["additionalProperties"], false);
    assert_eq!(inputs["additionalProperties"], false);
}

#[test]
fn credit_calibration_schemas_reject_malformed_nested_fixtures() {
    let schema_config = registry_schema(CREDIT_CALIBRATION_CONFIG_SCHEMA_FILENAME);
    let schema_inputs = registry_schema(CREDIT_CALIBRATION_INPUTS_SCHEMA_FILENAME);
    let mut config = credit_calibration_config_fixture();
    validate(&schema_config, &config)
        .unwrap_or_else(|errors| panic!("valid calibration config failed: {errors:#?}"));
    config["hierarchy"]["unexpected"] = json!(true);
    assert!(
        validate(&schema_config, &config).is_err(),
        "closed nested calibration config must reject unknown fields"
    );

    let mut inputs = json!({
        "history_panel": {
            "observation_cut": "close",
            "dates": ["2024-01-31", "2024-02-29"],
            "spreads": {"ISSUER-A": [100.0, null]}
        },
        "issuer_tags": {"tags": {"ISSUER-A": {"rating": "IG"}}},
        "generic_factor": {
            "observation_cut": "close",
            "spec": {"name": "CDX IG", "series_id": "cdx.ig.5y"},
            "values": [99.0, 100.0]
        },
        "as_of": "2024-02-29",
        "as_of_spreads": {"ISSUER-A": 100.0},
        "idiosyncratic_overrides": {}
    });
    validate(&schema_inputs, &inputs)
        .unwrap_or_else(|errors| panic!("valid calibration inputs failed: {errors:#?}"));
    inputs["history_panel"]["spreads"]["ISSUER-A"] = json!("not-a-series");
    assert!(
        validate(&schema_inputs, &inputs).is_err(),
        "malformed nested spread series must be rejected"
    );
}

#[test]
fn credit_calibration_schema_rejects_runtime_invalid_numeric_bounds() {
    let schema = registry_schema(CREDIT_CALIBRATION_CONFIG_SCHEMA_FILENAME);
    let cases = [
        (
            "zero threshold",
            "/min_bucket_size_per_level/per_level/0",
            json!(0),
        ),
        (
            "zero repair iterations",
            "/correlation_repair/max_iter",
            json!(0),
        ),
        (
            "zero repair tolerance",
            "/correlation_repair/tol",
            json!(0.0),
        ),
        ("single residual peer", "/min_residual_peers", json!(1)),
        (
            "ewma lambda zero",
            "/vol_model",
            json!({"ewma": {"lambda": 0.0}}),
        ),
        (
            "ewma lambda one",
            "/vol_model",
            json!({"ewma": {"lambda": 1.0}}),
        ),
        (
            "ridge alpha negative",
            "/covariance_strategy",
            json!({"ridge": {"alpha": -0.01}}),
        ),
        (
            "shrinkage below zero",
            "/beta_shrinkage",
            json!({"toward_one": {"alpha": -0.01}}),
        ),
        (
            "shrinkage above one",
            "/beta_shrinkage",
            json!({"toward_one": {"alpha": 1.01}}),
        ),
        (
            "unknown panel frequency",
            "/panel_frequency",
            json!("weekly"),
        ),
        (
            "unknown bucket weighting",
            "/bucket_weighting",
            json!("market_cap"),
        ),
    ];

    for (name, pointer, invalid) in cases {
        let mut fixture = credit_calibration_config_fixture();
        *fixture
            .pointer_mut(pointer)
            .expect("fixture pointer exists") = invalid;
        assert!(
            validate(&schema, &fixture).is_err(),
            "{name} must be rejected by the published schema"
        );
    }
}

#[test]
fn factor_model_schema_rejects_runtime_invalid_risk_confidence() {
    let schema = generated_schema();
    let base: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json"))
            .expect("canonical factor-model fixture parses");

    for risk_measure in [
        json!({"var": {"confidence": 0.5}}),
        json!({"var": {"confidence": 1.0}}),
        json!({"expected_shortfall": {"confidence": 0.5}}),
        json!({"expected_shortfall": {"confidence": 1.0}}),
    ] {
        let mut fixture = base.clone();
        fixture["config"]["risk_measure"] = risk_measure;
        assert!(
            validate(&schema, &fixture).is_err(),
            "runtime-invalid confidence must be rejected"
        );
    }

    let mut valid = base;
    valid["config"]["risk_measure"] = json!({"var": {"confidence": 0.500_001}});
    validate(&schema, &valid)
        .unwrap_or_else(|errors| panic!("valid open-bound confidence failed: {errors:#?}"));
}

#[test]
fn factor_model_schema_rejects_noncanonical_unmatched_policy_values() {
    let schema = generated_schema();
    let base: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json"))
            .expect("canonical factor-model fixture parses");

    for alias in ["Strict", "Residual", "Warn", "WARN"] {
        let mut fixture = base.clone();
        fixture["config"]["unmatched_policy"] = json!(alias);
        assert!(
            validate(&schema, &fixture).is_err(),
            "noncanonical value {alias} must be rejected"
        );
        assert!(
            serde_json::from_value::<FactorModelConfigEnvelope>(fixture).is_err(),
            "serde must reject noncanonical value {alias}"
        );
    }
}

#[test]
fn decomposition_schemas_use_date_wire_and_close_additional_properties() {
    let levels = registry_schema("levels_at_date.schema.json");
    assert_eq!(levels["additionalProperties"], false);
    assert_eq!(
        levels.pointer("/$defs/LevelValuesAtDate/additionalProperties"),
        Some(&json!(false))
    );
    assert_date_wire(&levels);
    assert_eq!(
        levels.pointer("/properties/date/$ref"),
        Some(&json!("#/$defs/DateWire"))
    );

    let period = registry_schema("period_decomposition.schema.json");
    assert_eq!(period["additionalProperties"], false);
    assert_eq!(
        period.pointer("/$defs/LevelValuesDelta/additionalProperties"),
        Some(&json!(false))
    );
    assert_date_wire(&period);
    assert_eq!(
        period.pointer("/properties/from/$ref"),
        Some(&json!("#/$defs/DateWire"))
    );
    assert_eq!(
        period.pointer("/properties/to/$ref"),
        Some(&json!("#/$defs/DateWire"))
    );
}

#[test]
fn credit_factor_model_schema_shares_vol_model_and_market_dependency_drops_credit_index() {
    let credit_model = registry_schema(CREDIT_FACTOR_MODEL_SCHEMA_FILENAME);
    assert!(credit_model.pointer("/$defs/VolModel").is_some());
    assert!(credit_model.pointer("/$defs/FactorVolModel").is_none());
    assert!(
        credit_model
            .pointer("/$defs/IdiosyncraticVolModel")
            .is_none()
    );
    assert_eq!(
        credit_model.pointer("/$defs/VolState/properties/factors/additionalProperties/$ref"),
        Some(&json!("#/$defs/VolModel"))
    );
    assert_eq!(
        credit_model.pointer("/$defs/VolState/properties/idiosyncratic/additionalProperties/$ref"),
        Some(&json!("#/$defs/VolModel"))
    );

    let dependency = registry_schema("market_dependency.schema.json");
    let variants = dependency["oneOf"]
        .as_array()
        .expect("MarketDependency schema has oneOf variants");
    assert!(
        !variants.iter().any(|variant| {
            variant
                .get("required")
                .and_then(Value::as_array)
                .is_some_and(|req| req.iter().any(|k| k == "credit_index"))
                || variant.pointer("/properties/credit_index").is_some()
        }),
        "MarketDependency schema must not retain unused credit_index variant"
    );
}

#[test]
fn envelope_schema_requires_measure_horizon_and_positive_steps() {
    let schema = generated_schema();
    let base: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json")).unwrap();
    for key in ["risk_measure", "horizon_years"] {
        let mut bad = base.clone();
        bad["config"].as_object_mut().unwrap().remove(key);
        assert!(validate(&schema, &bad).is_err());
        assert!(serde_json::from_value::<FactorModelConfigEnvelope>(bad).is_err());
    }
    for key in [
        "rates_bp",
        "credit_bp",
        "equity_pct",
        "fx_pct",
        "vol_points",
    ] {
        let mut bad = base.clone();
        bad["config"]["bump_config"][key] = json!(0.0);
        assert!(
            validate(&schema, &bad).is_err(),
            "zero step accepted for {key}"
        );
        assert!(serde_json::from_value::<FactorModelConfigEnvelope>(bad).is_err());
    }
    let mut bad = base;
    bad["config"]["horizon_years"] = json!(-0.1);
    assert!(validate(&schema, &bad).is_err());
    assert!(serde_json::from_value::<FactorModelConfigEnvelope>(bad).is_err());
}

#[test]
fn schema_rejects_blank_and_duplicate_matrix_axes() {
    let sensitivities = registry_schema("sensitivity_matrix_json.schema.json");
    let matrix = json!({
        "base_currency":"USD", "position_ids":["A","B"],
        "factor_ids":["C","D"], "data":[[1.0,2.0],[0.0,-1.0]]
    });
    validate(&sensitivities, &matrix).unwrap();
    for axis in ["position_ids", "factor_ids"] {
        for ids in [json!([" ", "D"]), json!(["D", "D"])] {
            let mut invalid = matrix.clone();
            invalid[axis] = ids;
            assert!(validate(&sensitivities, &invalid).is_err(), "{axis}");
        }
    }

    let credit = registry_schema(CREDIT_FACTOR_MODEL_SCHEMA_FILENAME);
    let model: Value =
        serde_json::from_str(include_str!("../data/canonical/credit_factor_model.json")).unwrap();
    validate(&credit, &model).unwrap();
    for matrix in ["/config/covariance", "/static_correlation"] {
        for id in [" ", "credit::generic"] {
            let mut invalid = model.clone();
            invalid.pointer_mut(matrix).unwrap()["factor_ids"][1] = json!(id);
            assert!(validate(&credit, &invalid).is_err(), "{matrix}: {id:?}");
        }
    }
}

#[test]
fn schema_rejects_invalid_bump_overrides_and_blank_factor_targets() {
    let schema = generated_schema();
    let base: Value =
        serde_json::from_str(include_str!("../data/canonical/factor_model_config.json")).unwrap();
    validate(&schema, &base).unwrap();
    for (key, step) in [("credit:acme", 0.0), ("rates:usd", -1.0), (" ", 1.0)] {
        let mut invalid = base.clone();
        invalid["config"]["bump_config"]["overrides"][key] = json!(step);
        assert!(validate(&schema, &invalid).is_err(), "{key:?} = {step}");
        assert!(serde_json::from_value::<FactorModelConfigEnvelope>(invalid).is_err());
    }
    for pointer in [
        "/config/factors/0/id",
        "/config/factors/0/market_mapping/curve_parallel/curve_ids/0",
    ] {
        let mut invalid = base.clone();
        *invalid.pointer_mut(pointer).unwrap() = json!(" ");
        assert!(validate(&schema, &invalid).is_err(), "{pointer}");
    }
}

#[test]
fn schema_rejects_invalid_budget_members_and_scenario_labels() {
    use finstack_quant_factor::risk::PositionRiskRequest;
    let schema = registry_schema("position_risk_request.schema.json");
    let base = json!({
        "position_ids": ["A","B"],
        "confidence": 0.75,
        "horizon_years": 1.0,
        "units": "USD",
        "source": {
            "kind": "historical",
            "pnls": [[-6,-3,-2,-1,0,2,3,4],[-2,-1,1,3,2,3,-1,2]],
            "scenario_ids": ["a","b","c","d","e","f","g","h"]
        },
        "budget": {"targets": {"A":0.0, "B":1.0}, "utilization_threshold":1.2}
    });
    validate(&schema, &base).unwrap();
    serde_json::from_value::<PositionRiskRequest>(base.clone()).unwrap();
    for targets in [
        json!({"A":-1.0,"B":2.0}),
        json!({"A":-1.0,"B":1.0}),
        json!({"A":0.0,"B":2.0}),
        json!({" ":0.0,"B":1.0}),
    ] {
        let mut invalid = base.clone();
        invalid["budget"]["targets"] = targets;
        assert!(validate(&schema, &invalid).is_err());
        assert!(serde_json::from_value::<PositionRiskRequest>(invalid).is_err());
    }
    for labels in [
        json!(["d", "d", "d", "d", "d", "d", "d", "d"]),
        json!(["a", "b", "c", " ", "e", "f", "g", "h"]),
    ] {
        let mut invalid = base.clone();
        invalid["source"]["scenario_ids"] = labels;
        assert!(validate(&schema, &invalid).is_err());
        assert!(serde_json::from_value::<PositionRiskRequest>(invalid).is_err());
    }
}
