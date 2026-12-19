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
    // QuantLib 1.43 blackFormula for half a year, with carry -3%,
    // using the USD discount factor for BS and unit discount for Black-76.
    for (is_call, premium, undiscounted) in [
        (true, 7.177_306_509_450_059, 7.105_891_116_447_853),
        (false, 13.731_326_134_019_481, 13.594_697_156_141_596),
    ] {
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
        assert!((price - premium).abs() < 1e-12);
        let bs = implied_vol(
            JsValue::from_str(&serde_json::json!({"kind":"black_scholes","spot":100,"strike":105,"rate":-0.02,"div_yield":0.01,"expiry":0.5,"is_call":is_call}).to_string()),
            JsValue::from(premium),
            controls.clone(),
        )
        .expect("BS IV");
        let black = implied_vol(
            JsValue::from_str(&serde_json::json!({"kind":"black76","forward":98.511_193_960_306_26,"strike":105,"expiry":0.5,"is_call":is_call}).to_string()),
            JsValue::from(undiscounted),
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
