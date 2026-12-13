//! wasm-bindgen-test suite for `api::curve_fit`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_curve_fit::ModelSpec;
use finstack_quant_wasm::api::curve_fit::model_spec_new;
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
