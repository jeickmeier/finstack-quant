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
    assert_eq!(
        amihud_illiquidity(series(&[0.01]), series(&[0.0])).unwrap(),
        None
    );
    assert_eq!(
        kyle_lambda(series(&[0.01]), series(&[0.0]), JsValue::from(100.0)).unwrap(),
        None
    );
}

#[wasm_bindgen_test]
fn kyle_lambda_calibrates_in_price_space() {
    let lambda = kyle_lambda(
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
        JsValue::from(0.002),
        JsValue::from(0.0005),
        JsValue::from(0.99),
        JsValue::from(1_000_000.0),
    )
    .unwrap();
    let var = get_f64(&result, "var");
    let spread_cost = get_f64(&result, "spread_cost");
    let lvar = get_f64(&result, "lvar");
    let ratio = get_f64(&result, "lvar_ratio");
    assert!((var - -100_000.0).abs() < 1e-9);
    assert!(spread_cost >= 0.0);
    assert!(lvar <= var);
    assert!((ratio - lvar / var).abs() < 1e-12);
    assert!(as_json(&result).is_object());
}

#[wasm_bindgen_test]
fn almgren_chriss_model_preserves_fields_and_price_scaling() {
    let estimate = |mid: f64| {
        let profile = serde_json::json!({
            "instrument_id": "AC",
            "mid": mid,
            "bid": mid * 0.999,
            "ask": mid * 1.001,
            "avg_daily_volume": 1_000_000,
            "avg_trade_size": 1,
            "spread_volatility": 0,
            "spread_volatility_kind": "relative",
            "observation_days": 20,
        });
        let calibrated = JsAlmgrenChrissModel::from_profile(
            JsValue::from_str(&profile.to_string()),
            JsValue::from(0.02),
        )
        .expect("calibrated model");
        let model = JsAlmgrenChrissModel::new(
            JsValue::from(0.0),
            JsValue::from(0.01 * calibrated.eta()),
            JsValue::from(0.5),
        )
        .expect("scaled model");
        let trade = serde_json::json!({
            "quantity": 10_000,
            "horizon_days": 1,
            "daily_volatility": 0.02,
            "profile": profile,
        });
        model
            .estimate_cost(JsValue::from_str(&trade.to_string()))
            .expect("estimate")
    };
    let unit = estimate(1.0);
    let priced = estimate(100.0);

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

    let unit_bp = get_f64(&unit, "cost_bp");
    let priced_bp = get_f64(&priced, "cost_bp");
    assert!((priced_bp - unit_bp).abs() < 1e-12 * unit_bp.abs().max(1.0));
    let unit_cost = get_f64(&unit, "total_cost");
    let priced_cost = get_f64(&priced, "total_cost");
    assert!((priced_cost - 100.0 * unit_cost).abs() < 1e-9 * priced_cost.abs().max(1.0));
}

#[wasm_bindgen_test]
fn estimators_return_none_for_missing_estimates_binding() {
    assert_eq!(
        roll_effective_spread(series(&[0.01])).expect("numeric series"),
        None
    );
    assert_eq!(
        amihud_illiquidity(series(&[0.01]), series(&[0.0])).expect("numeric series"),
        None
    );
    assert_eq!(
        kyle_lambda(series(&[0.01]), series(&[0.0]), JsValue::from(100.0)).expect("numeric series"),
        None
    );
}

#[wasm_bindgen_test]
fn kyle_lambda_calibrates_in_price_space_binding() {
    let lambda = kyle_lambda(
        series(&[0.01, -0.02]),
        series(&[100.0, 200.0]),
        JsValue::from(50.0),
    )
    .expect("numeric series")
    .expect("valid price-space inputs");
    assert!((lambda - 0.005).abs() < 1e-15);
}

#[wasm_bindgen_test]
fn liquidity_tier_validates_custom_thresholds_in_rust() {
    assert_eq!(liquidity_tier(JsValue::from(3.0), None).unwrap(), "tier2");
    assert_eq!(
        liquidity_tier(JsValue::from(3.0), Some(series(&[0.5, 2.0, 10.0, 30.0]))).unwrap(),
        "tier3"
    );
    assert!(liquidity_tier(JsValue::from(3.0), Some(series(&[4.0, 3.0, 2.0, 1.0]))).is_err());
    assert!(liquidity_tier(JsValue::from(3.0), Some(series(&[-1.0, 0.0, 1.0, 2.0]))).is_err());
    assert!(liquidity_tier(JsValue::from(3.0), Some(series(&[1.0, 2.0, 3.0]))).is_err());
    assert!(roll_effective_spread(JsValue::from("[0.01, -0.01]")).is_err());
}

#[wasm_bindgen_test]
fn tier_without_thresholds_uses_the_rust_default() {
    assert_eq!(
        liquidity_tier(JsValue::from(3.0), None).expect("default tiers"),
        "tier2"
    );
}
