//! wasm-bindgen-test suite for `api::models` implied-volatility adapters.
#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::models::closed_form::{bs_price, implied_vol};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

#[wasm_bindgen_test]
fn implied_vol_adapters_reprice_calls_and_puts_with_carry() {
    let controls = JsValue::from_str(
        r#"{"max_vol":5,"vol_tol":1e-14,"max_iterations":150,"price_abs_tol":0,"price_rel_tol":1e-9}"#,
    );
    for is_call in [true, false] {
        let market = serde_json::json!({
            "spot": 100.0,
            "strike": 105.0,
            "rate": -0.02,
            "dividend_yield": 0.01,
            "volatility": 0.35,
            "time_to_expiry": 0.5,
            "option_type": if is_call { "call" } else { "put" },
        });
        let price = bs_price(JsValue::from_str(&market.to_string())).expect("price");
        let bs = implied_vol(
            JsValue::from_str(&serde_json::json!({"kind":"black_scholes","spot":100,"strike":105,"rate":-0.02,"div_yield":0.01,"expiry":0.5,"is_call":is_call}).to_string()),
            JsValue::from(price),
            controls.clone(),
        )
        .expect("BS IV");
        let forward = 100.0 * (-0.03_f64 * 0.5).exp();
        let df = (0.02_f64 * 0.5).exp();
        let black = implied_vol(
            JsValue::from_str(&serde_json::json!({"kind":"black76","forward":forward,"strike":105,"expiry":0.5,"is_call":is_call}).to_string()),
            JsValue::from(price / df),
            controls.clone(),
        )
        .expect("Black IV");
        assert!((bs - 0.35).abs() < 1e-12);
        assert!((black - 0.35).abs() < 1e-12);
    }
    for model in [
        r#"{"kind":"black76","forward":100,"strike":100,"expiry":1,"is_call":true}"#,
        r#"{"kind":"black_scholes","spot":100,"strike":100,"rate":0,"div_yield":0,"expiry":0,"is_call":true}"#,
    ] {
        assert!(
            implied_vol(
                JsValue::from_str(model),
                JsValue::from(100.0),
                controls.clone()
            )
            .is_err()
        );
    }
}
