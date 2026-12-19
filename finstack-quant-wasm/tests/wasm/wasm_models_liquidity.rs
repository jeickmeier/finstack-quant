//! wasm-bindgen tests for `api::models::liquidity`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::models::liquidity::*;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn as_json(value: &JsValue) -> serde_json::Value {
    let text = js_sys::JSON::stringify(value)
        .expect("result must be JSON.stringify-able")
        .as_string()
        .expect("JSON.stringify yields a string");
    assert!(
        text.len() > 2,
        "structured result must not be empty: {text}"
    );
    serde_json::from_str(&text).expect("stringified result must be valid JSON")
}

fn series(values: &[f64]) -> JsValue {
    js_sys::Float64Array::from(values).into()
}

fn get_f64(value: &JsValue, key: &str) -> f64 {
    js_sys::Reflect::get(value, &JsValue::from_str(key))
        .unwrap_or_else(|_| panic!("property read for {key}"))
        .as_f64()
        .unwrap_or_else(|| panic!("property {key} must be directly readable as a number"))
}

#[wasm_bindgen_test]
fn estimators_return_none_for_missing_estimates() {
    assert_eq!(roll_effective_spread(series(&[0.01])).unwrap(), None);
    assert!(amihud_illiquidity(series(&[0.01]), series(&[0.0])).is_err());
    assert!(kyle_volume_proxy(series(&[0.01]), series(&[0.0]), JsValue::from(100.0)).is_err());
}

#[wasm_bindgen_test]
fn kyle_volume_proxy_calibrates_in_price_space() {
    let lambda = kyle_volume_proxy(
        series(&[0.01, -0.02]),
        series(&[100.0, 200.0]),
        JsValue::from(50.0),
    )
    .unwrap()
    .expect("valid price-space inputs");
    assert!((lambda - 0.005).abs() < 1e-15);
}

#[wasm_bindgen_test]
fn lvar_bangia_returns_the_python_dict_shape() {
    let result = lvar_bangia(
        JsValue::from(-100_000.0),
        JsValue::from(1_000_000.0),
        JsValue::from(0.002),
    )
    .unwrap();
    let var = get_f64(&result, "var");
    let spread_cost = get_f64(&result, "spread_cost");
    let lvar = get_f64(&result, "lvar");
    let ratio = get_f64(&result, "lvar_ratio");
    assert!((var - -100_000.0).abs() < 1e-9);
    // The USD 1m position incurs a 10 bp half-spread cost.
    assert!((spread_cost - 1_000.0).abs() < 1e-9);
    assert!((lvar - -101_000.0).abs() < 1e-9);
    assert!((ratio - 1.01).abs() < 1e-12);
    assert!(as_json(&result).is_object());
}

#[wasm_bindgen_test]
fn almgren_chriss_model_preserves_fields_and_price_scaling() {
    let estimate = |mid: f64, eta: f64| {
        let model =
            JsAlmgrenChrissModel::new(JsValue::from(0.0), JsValue::from(eta), JsValue::from(0.5))
                .expect("scaled model");
        let trade = serde_json::json!({
            "quantity": 10_000,
            "horizon_days": 1,
            "daily_volatility": 0.02,
            "reference_price": mid,
        });
        model
            .estimate_cost(JsValue::from_str(&trade.to_string()))
            .expect("estimate")
    };
    // One-day square-root impact on 10,000 shares. Both independently
    // specified price and temporary-impact pairs imply 10 bp.
    let unit = estimate(1.0, 1e-5);
    let priced = estimate(100.0, 0.001);

    let object = as_json(&priced);
    assert_eq!(object.as_object().expect("impact object").len(), 5);
    for key in [
        "permanent_impact",
        "temporary_impact",
        "total_cost",
        "cost_bp",
        "execution_risk",
    ] {
        assert!(object.get(key).is_some(), "missing key {key}");
    }

    assert!((get_f64(&unit, "cost_bp") - 10.0).abs() < 1e-12);
    assert!((get_f64(&priced, "cost_bp") - 10.0).abs() < 1e-12);
    assert!((get_f64(&unit, "total_cost") - 10.0).abs() < 1e-9);
    assert!((get_f64(&priced, "total_cost") - 1_000.0).abs() < 1e-9);
}

#[wasm_bindgen_test]
fn liquidity_tier_validates_custom_thresholds_in_rust() {
    assert!(liquidity_tier(JsValue::from(3.0), JsValue::UNDEFINED).is_err());
    assert_eq!(
        liquidity_tier(JsValue::from(3.0), series(&[0.5, 2.0, 10.0, 30.0])).unwrap(),
        "tier3"
    );
    assert!(liquidity_tier(JsValue::from(3.0), series(&[4.0, 3.0, 2.0, 1.0])).is_err());
    assert!(liquidity_tier(JsValue::from(3.0), series(&[-1.0, 0.0, 1.0, 2.0])).is_err());
    assert!(liquidity_tier(JsValue::from(3.0), series(&[1.0, 2.0, 3.0])).is_err());
    assert!(roll_effective_spread(JsValue::from("[0.01, -0.01]")).is_err());
}

#[wasm_bindgen_test]
fn roll_distinguishes_invalid_and_tiny_samples() {
    assert!(roll_effective_spread(series(&[-1.0])).is_err());
    assert_eq!(
        roll_effective_spread(series(&[0.0, 1e-200])).unwrap(),
        Some(1e-200)
    );
}
