//! wasm-bindgen-test suite for `api::curve_fit`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{Diagnostics, ModelSpec, Outcome};
use finstack_quant_wasm::api::curve_fit::{fit, model_spec_new};
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;

fn example() -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": "pooled", "label": "ALL" },
        "response": { "column": "spread", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "weight" },
        "terms": [{
            "kind": "spline", "name": "base", "x": "duration", "basis": "natural_cubic",
            "knots": { "kind": "fixed", "values": [1.0, 5.0, 10.0] },
            "penalties": [{ "kind": "curvature", "weight": "lambda" }]
        }],
        "loss": { "kind": "squared" },
        "search": { "kind": "fixed", "values": { "lambda": { "scalar": 1.0 } } },
        "control": { "tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10 }
    })
}

/// The returned object as the typed spec: a JavaScript number does not say
/// whether it was written `1` or `1.0`, so untyped JSON would not compare.
fn as_spec(value: &JsValue) -> ModelSpec {
    serde_wasm_bindgen::from_value(value.clone()).expect("a model spec")
}

fn error_name_and_kind(error: &JsValue) -> (String, String) {
    let name = error
        .dyn_ref::<js_sys::Error>()
        .expect("a structured error")
        .name()
        .as_string()
        .expect("an error name");
    let kind = js_sys::Reflect::get(error, &JsValue::from("kind"))
        .expect("a kind")
        .as_string()
        .expect("a string kind");
    (name, kind)
}

#[wasm_bindgen_test]
fn model_spec_new_returns_the_same_spec_for_an_object_and_for_text() {
    let from_object = model_spec_new(crate::js_object(&example())).expect("object");
    let from_text = model_spec_new(JsValue::from(example().to_string())).expect("text");
    let expected: ModelSpec = serde_json::from_value(example()).expect("the example spec");
    assert_eq!(as_spec(&from_object), expected);
    assert_eq!(as_spec(&from_text), expected);
}

#[wasm_bindgen_test]
fn model_spec_new_rejects_an_invalid_object_as_validation() {
    let mut invalid = example();
    invalid["terms"][0]["knots"]["values"] = json!([1.0, 1.0, 2.0]);
    let error = model_spec_new(crate::js_object(&invalid)).expect_err("repeated knots");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );

    let mut unknown = example();
    unknown["control"]["extra"] = json!(1);
    let error = model_spec_new(crate::js_object(&unknown)).expect_err("unknown field");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );
}

#[wasm_bindgen_test]
fn model_spec_new_reports_text_through_the_strict_loader() {
    let mut newer = example();
    newer["schema"] = json!("finstack_quant.curve_fit_spec/2");
    let error = model_spec_new(JsValue::from(newer.to_string())).expect_err("unsupported");
    assert_eq!(
        error_name_and_kind(&error),
        (
            "ContractValidationError".to_string(),
            "validation".to_string()
        )
    );
    let report = js_sys::Reflect::get(&error, &JsValue::from("report")).expect("a report");
    assert_eq!(
        serde_wasm_bindgen::from_value::<Value>(report).expect("a JSON report")["diagnostics"][0]["code"],
        json!("contract/version-unsupported")
    );
}

const DURATION: [f64; 6] = [1.0, 2.0, 3.0, 5.0, 8.0, 10.0];

fn floats(name: &str, values: &[f64]) -> Value {
    json!({ "name": name, "data": { "type": "float64", "values": values } })
}

/// Rows on the line `50 + 2 x`, which the curvature penalty leaves alone.
fn training() -> Value {
    json!({
        "row_count": DURATION.len(),
        "columns": [
            floats("duration", &DURATION),
            floats("spread", &DURATION.map(|x| 50.0 + 2.0 * x)),
            floats("weight", &[1.0; 6]),
        ]
    })
}

fn probe(duration: &[f64]) -> Value {
    json!({ "row_count": duration.len(), "columns": [floats("duration", duration)] })
}

fn typed<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("a typed test input")
}

#[wasm_bindgen_test]
fn fit_predicts_what_the_rust_crate_predicts() {
    let grid = [0.0, 1.0, 4.0, 7.5, 10.0, 12.0];
    let spec: ModelSpec = typed(&example());
    let table: TableEnvelope = typed(&training());
    let expected = finstack_quant_curve_fit::fit(&spec, &table)
        .expect("the Rust fit")
        .predict(&typed::<TableEnvelope>(&probe(&grid)))
        .expect("the Rust prediction");

    let from_objects = fit(crate::js_object(&example()), crate::js_object(&training()))
        .expect("a fit from objects");
    let from_text = fit(
        JsValue::from(example().to_string()),
        JsValue::from(training().to_string()),
    )
    .expect("a fit from text");
    for model in [&from_objects, &from_text] {
        assert_eq!(
            model
                .predict(crate::js_object(&probe(&grid)))
                .expect("object rows"),
            expected
        );
        assert_eq!(
            model
                .predict(JsValue::from(probe(&grid).to_string()))
                .expect("text rows"),
            expected
        );
    }
    // The rows lie on a line, and outside the fitted range the curve is flat.
    for (value, x) in expected.iter().zip(grid) {
        assert!((value - (50.0 + 2.0 * x.clamp(1.0, 10.0))).abs() < 1e-9);
    }
}

#[wasm_bindgen_test]
fn get_diagnostics_returns_the_typed_value() {
    let mut by_rating = example();
    by_rating["cohort"] =
        json!({ "mode": "independent", "column": "rating", "levels": ["A", "BBB"] });
    let mut rows = training();
    rows["columns"]
        .as_array_mut()
        .expect("columns")
        .push(json!({ "name": "rating", "data": { "type": "string", "values": vec!["A"; 6] } }));
    let model = fit(crate::js_object(&by_rating), crate::js_object(&rows)).expect("a fit");
    let diagnostics: Diagnostics =
        serde_wasm_bindgen::from_value(model.get_diagnostics().expect("diagnostics"))
            .expect("the Diagnostics wire shape");
    let expected = finstack_quant_curve_fit::fit(&typed(&by_rating), &typed(&rows))
        .expect("the Rust fit")
        .get_diagnostics()
        .clone();
    assert_eq!(diagnostics, expected);
    assert_eq!(diagnostics.cohorts[0].outcome, Outcome::Converged {});
    assert_eq!(diagnostics.cohorts[1].outcome, Outcome::NoData {});

    // A cohort with no converged fit is named when a row asks for it.
    let mut unfitted = probe(&[4.0]);
    unfitted["columns"]
        .as_array_mut()
        .expect("columns")
        .push(json!({ "name": "rating", "data": { "type": "string", "values": ["BBB"] } }));
    let error = model
        .predict(crate::js_object(&unfitted))
        .expect_err("no fit for BBB");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );
}

fn message(error: &JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .expect("a structured error")
        .message()
        .as_string()
        .expect("an error message")
}

#[wasm_bindgen_test]
fn fit_reports_a_bad_table_as_validation_and_a_non_table_as_a_type_error() {
    let validation = ("FinstackError".to_string(), "validation".to_string());

    let mut absent = training();
    absent["columns"].as_array_mut().expect("columns").pop();
    let error =
        fit(crate::js_object(&example()), crate::js_object(&absent)).expect_err("no weight");
    assert_eq!(error_name_and_kind(&error), validation);
    assert!(message(&error).contains("'weight' is not in the table"));

    // A native object carries a non-finite number as a number, so the Rust
    // check that names the column and the row is the one that reports it.
    let table = crate::js_object(&training());
    let columns = js_sys::Reflect::get(&table, &JsValue::from("columns")).expect("columns");
    let spread = js_sys::Reflect::get(&columns, &JsValue::from(1)).expect("the spread column");
    let data = js_sys::Reflect::get(&spread, &JsValue::from("data")).expect("data");
    let values = js_sys::Reflect::get(&data, &JsValue::from("values")).expect("values");
    js_sys::Reflect::set(&values, &JsValue::from(3), &JsValue::from(f64::NAN)).expect("set");
    let error = fit(crate::js_object(&example()), table).expect_err("a NaN response");
    assert_eq!(error_name_and_kind(&error), validation);
    assert!(message(&error).contains("'spread'") && message(&error).contains("row 3"));

    let mut misshapen = training();
    misshapen["columns"][0]["data"]["type"] = json!("float32");
    for data in [
        crate::js_object(&misshapen),
        JsValue::from(misshapen.to_string()),
        JsValue::from("{"),
    ] {
        let error = fit(crate::js_object(&example()), data).expect_err("not a table");
        assert_eq!(error_name_and_kind(&error), validation);
        assert!(message(&error).starts_with("Validation error: data: "));
    }

    let error = fit(crate::js_object(&example()), JsValue::from(42)).expect_err("a number");
    assert_eq!(
        error_name_and_kind(&error),
        ("TypeError".to_string(), "invalid_type".to_string())
    );

    let mut invalid = example();
    invalid["terms"][0]["knots"]["values"] = json!([1.0, 1.0, 2.0]);
    let error = fit(crate::js_object(&invalid), crate::js_object(&training())).expect_err("spec");
    assert_eq!(error_name_and_kind(&error), validation);
}
