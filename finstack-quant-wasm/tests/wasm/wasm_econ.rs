//! Browser-compatible checks for the numeric boundary of the Econ namespace.

#![cfg(target_arch = "wasm32")]

use crate::js_object;
use finstack_quant_wasm::api::econ::regression::linear;
use serde_json::json;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn linear_preserves_row_boundaries_and_numeric_types() {
    let spec = js_object(&json!({
        "names": ["x"], "intercept": true, "covariance": "hc0", "level": 0.95
    }));
    let y = js_object(&[0, 0, 2, 3, 5]);
    let flat = JsValue::from(vec![-2.0_f64, -1.0, 0.0, 1.0, 2.0]);
    let fit = linear(flat, y.clone(), spec.clone()).expect("typed row-major design");
    let fit: finstack_quant_econ::LinearFit =
        serde_wasm_bindgen::from_value(fit).expect("typed regression output");
    assert_eq!(fit.names, ["intercept", "x"]);
    assert!((fit.coefficients[1] - 1.3).abs() < 1e-12);
    assert!((fit.covariance[0][1] + 0.016).abs() < 1e-12);
    for (x, kind) in [
        (json!([[-2, -1], [], [0], [1], [2]]), "validation"),
        (json!([[-2], [-1], [null], [1], [2]]), "invalid_type"),
    ] {
        let err = linear(js_object(&x), y.clone(), spec.clone()).expect_err("invalid row");
        assert_eq!(
            js_sys::Reflect::get(&err, &"kind".into()).expect("structured failure"),
            JsValue::from(kind)
        );
    }
}
