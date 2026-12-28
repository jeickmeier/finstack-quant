//! Schema contract validation and strict duplicate-key admission across all 10 published roots.

use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_covenants::schema::ARTIFACTS;
use finstack_quant_covenants::templates::CovenantTemplate;
use finstack_quant_covenants::{
    BatchCovenantForecast, ConsequenceExecutionReport, Covenant, CovenantEngine, CovenantForecast,
    CovenantForecastConfig, CovenantReport, CovenantScope, CovenantSpec, CovenantType,
    CovenantValue, DatedCovenantReports, DatedMetrics, FutureBreach, ThresholdSchedule,
};
use serde_json::{Value, json};
use time::Month;

fn schema(type_name: &str) -> Value {
    ARTIFACTS
        .iter()
        .find(|artifact| artifact.type_name() == type_name)
        .unwrap_or_else(|| panic!("{type_name} is not registered"))
        .generate()
        .expect("schema renders")
}

fn validator(type_name: &str) -> jsonschema::Validator {
    jsonschema::options()
        .should_validate_formats(true)
        .build(&schema(type_name))
        .expect("schema compiles")
}

fn date(month: Month, day: u8) -> Date {
    Date::from_calendar_date(2025, month, day).expect("valid date")
}

fn sample_engine() -> CovenantEngine {
    let schedule = ThresholdSchedule::new(vec![
        (date(Month::January, 1), CovenantValue::Scalar(5.0)),
        (date(Month::July, 1), CovenantValue::Scalar(4.5)),
    ])
    .expect("valid schedule");
    CovenantEngine::new(vec![
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxDebtToEbitda { threshold: 5.0 },
                "max_leverage",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "debt_to_ebitda",
        )
        .with_denominator_metric("ebitda")
        .with_threshold_schedule(schedule),
    ])
}

#[test]
fn engine_with_threshold_schedule_validates_and_round_trips() {
    let engine = sample_engine();
    let wire = serde_json::to_value(&engine).expect("serialize");
    let errors: Vec<String> = validator("CovenantEngine")
        .iter_errors(&wire)
        .map(|error| error.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}\n{wire}");
    let json = engine.to_json().expect("canonical json");
    let back = CovenantEngine::from_json(&json).expect("strict deserialize");
    assert_eq!(back, engine);
}

#[test]
fn threshold_schedule_schema_rejects_object_entries() {
    let engine = sample_engine();
    let mut wire = serde_json::to_value(&engine).expect("serialize");
    assert_eq!(
        wire["specs"][0]["threshold_schedule"],
        json!([["2025-01-01", 5.0], ["2025-07-01", 4.5]])
    );
    wire["specs"][0]["threshold_schedule"] = json!([{ "date": "2025-01-01", "threshold": 5.0 }]);
    assert!(!validator("CovenantEngine").is_valid(&wire));
    assert!(CovenantEngine::from_json(&wire.to_string()).is_err());
}

#[test]
fn all_ten_registered_schema_examples_validate_and_reject_unknown_and_duplicates() {
    assert_eq!(ARTIFACTS.len(), 10);
    for artifact in ARTIFACTS {
        let doc = artifact.generate().expect("schema renders");
        let compiled = jsonschema::options()
            .should_validate_formats(true)
            .build(&doc)
            .expect("schema compiles");
        let examples = doc
            .get("examples")
            .and_then(Value::as_array)
            .expect("artifact carries examples");
        assert!(
            !examples.is_empty(),
            "{} has empty examples",
            artifact.type_name()
        );
        for example in examples {
            let errors: Vec<String> = compiled
                .iter_errors(example)
                .map(|error| error.to_string())
                .collect();
            assert!(
                errors.is_empty(),
                "{} failed example validation: {errors:?}",
                artifact.type_name()
            );

            // Unknown-field negative check against schema and Rust from_json.
            let mut extra = example.clone();
            extra
                .as_object_mut()
                .expect("root example is object")
                .insert("__unexpected_field__".to_owned(), json!(1));
            assert!(
                !compiled.is_valid(&extra),
                "{} schema must reject unknown fields",
                artifact.type_name()
            );
            let dup_json = inject_duplicate_first_key(example);
            assert_rust_from_json_ok(&artifact.type_name(), &example.to_string());
            assert_rust_from_json_err(&artifact.type_name(), &extra.to_string());
            assert_rust_from_json_err(&artifact.type_name(), &dup_json);
        }
    }
}

fn inject_duplicate_first_key(example: &Value) -> String {
    let map = example.as_object().expect("object example");
    let (key, val) = map.iter().next().expect("non-empty object");
    let base = serde_json::to_string(example).expect("serialize");
    let key_json = serde_json::to_string(key).expect("key");
    let val_json = serde_json::to_string(val).expect("val");
    format!("{{{key_json}:{val_json},{}", &base[1..])
}

fn assert_rust_from_json_ok(type_name: &str, json: &str) {
    let ok = match type_name {
        "BatchCovenantForecast" => BatchCovenantForecast::from_json(json).is_ok(),
        "ConsequenceExecutionReport" => ConsequenceExecutionReport::from_json(json).is_ok(),
        "CovenantEngine" => CovenantEngine::from_json(json).is_ok(),
        "CovenantForecast" => CovenantForecast::from_json(json).is_ok(),
        "CovenantForecastConfig" => CovenantForecastConfig::from_json(json).is_ok(),
        "CovenantReport" => CovenantReport::from_json(json).is_ok(),
        "CovenantTemplate" => CovenantTemplate::from_json(json).is_ok(),
        "DatedCovenantReports" => DatedCovenantReports::from_json(json).is_ok(),
        "DatedMetrics" => DatedMetrics::from_json(json).is_ok(),
        "FutureBreach" => FutureBreach::from_json(json).is_ok(),
        other => panic!("unexpected artifact {other}"),
    };
    assert!(
        ok,
        "{type_name}::from_json rejected valid schema example: {json}"
    );
}

fn assert_rust_from_json_err(type_name: &str, json: &str) {
    let is_err = match type_name {
        "BatchCovenantForecast" => BatchCovenantForecast::from_json(json).is_err(),
        "ConsequenceExecutionReport" => ConsequenceExecutionReport::from_json(json).is_err(),
        "CovenantEngine" => CovenantEngine::from_json(json).is_err(),
        "CovenantForecast" => CovenantForecast::from_json(json).is_err(),
        "CovenantForecastConfig" => CovenantForecastConfig::from_json(json).is_err(),
        "CovenantReport" => CovenantReport::from_json(json).is_err(),
        "CovenantTemplate" => CovenantTemplate::from_json(json).is_err(),
        "DatedCovenantReports" => DatedCovenantReports::from_json(json).is_err(),
        "DatedMetrics" => DatedMetrics::from_json(json).is_err(),
        "FutureBreach" => FutureBreach::from_json(json).is_err(),
        other => panic!("unexpected artifact {other}"),
    };
    assert!(
        is_err,
        "{type_name}::from_json accepted invalid input: {json}"
    );
}
