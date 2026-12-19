//! wasm-bindgen-test suite for `api::models` closed-form and Fourier kernels.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::models::closed_form::*;
use finstack_quant_wasm::api::models::fourier::*;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

#[wasm_bindgen_test]
fn asian_signed_history_and_zero_payment_time() {
    let request = r#"{"strike":5,"option_type":"put","averaging":"arithmetic","volatility":0.3,"payment_time":0,"payment_df":0.5,"observed_fixings":[-10,2],"projected_fixings":[]}"#;
    let price = asian_option_price(JsValue::from_str(request)).expect("observed claim");
    assert_eq!(price, 4.5);
    let geometric = request.replace("arithmetic", "geometric");
    assert!(asian_option_price(JsValue::from_str(&geometric)).is_err());
}

#[wasm_bindgen_test]
fn barrier_put_dispatches() {
    let p = barrier_option_price(JsValue::from_str(
            r#"{"spot": 100.0, "strike": 100.0, "rate": 0.05, "volatility": 0.2, "time_to_expiry": 1.0, "dividend_yield": 0.0, "option_type": "put"}"#,
        ),
        JsValue::from(80.0),
        JsValue::from("down"),
        JsValue::from("out"),
    )
    .expect("finite price");
    // QuantLib 1.43 AnalyticBarrierEngine, continuous down-and-out with no rebate.
    assert!((p - 1.621_015_509_081_770_8).abs() < 1e-12);
    assert!(
        barrier_option_price(JsValue::from_str(
            r#"{"spot": 100.0, "strike": 100.0, "rate": 0.05, "volatility": 0.2, "time_to_expiry": 1.0, "dividend_yield": 0.0, "option_type": "put"}"#,
        ),
        JsValue::from(80.0),
        JsValue::from("sideways"),
        JsValue::from("out"),
    )
        .is_err()
    );
}

#[wasm_bindgen_test]
fn black76_and_bachelier_prices_match_independent_forwards() {
    // QuantLib 1.43 blackFormula and bachelierBlackFormula with unit discount,
    // including a 3% displacement for the negative-rate quote.
    assert!(
        (black76_price(
            JsValue::from(100.0),
            JsValue::from(100.0),
            JsValue::from(0.2),
            JsValue::from(1.0),
            JsValue::from(true)
        )
        .expect("price")
            - 7.965_567_455_405_8)
            .abs()
            < 1e-12
    );
    assert!(
        (bachelier_price(
            JsValue::from(0.03),
            JsValue::from(0.03),
            JsValue::from(0.0075),
            JsValue::from(1.0),
            JsValue::from(true)
        )
        .expect("price")
            - 0.002_992_067_103_010_745)
            .abs()
            < 1e-12
    );
    assert!(
        (black_shifted_price(
            JsValue::from(-0.005),
            JsValue::from(-0.005),
            JsValue::from(0.25),
            JsValue::from(1.0),
            JsValue::from(0.03),
            JsValue::from(true)
        )
        .expect("price")
            - 0.002_486_911_241_505_646_3)
            .abs()
            < 1e-12
    );
    let greeks = black_shifted_greeks(
        JsValue::from(-0.005),
        JsValue::from(-0.005),
        JsValue::from(0.25),
        JsValue::from(1.0),
        JsValue::from(0.03),
        JsValue::from(true),
    )
    .expect("greeks");
    assert!(greeks.is_object());
}

#[wasm_bindgen_test]
fn vanilla_expiry_payoff_call_itm() {
    let payoff = vanilla_expiry_payoff(
        JsValue::from(110.0),
        JsValue::from(100.0),
        JsValue::from(true),
    )
    .expect("finite payoff");
    assert!((payoff - 10.0).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn vanilla_expiry_payoff_rejects_negative_spot() {
    assert!(
        vanilla_expiry_payoff(
            JsValue::from(-1.0),
            JsValue::from(100.0),
            JsValue::from(true)
        )
        .is_err()
    );
    let put = vanilla_expiry_payoff(
        JsValue::from(0.0),
        JsValue::from(100.0),
        JsValue::from(false),
    )
    .expect("zero spot put");
    assert!((put - 100.0).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn spot_volatility_recovers_sigma() {
    // QuantLib 1.43 blackFormula with the 9M forward and discount factor.
    let premium = 5.367_470_983_554_34;
    let sigma = 0.25;
    let price = bs_price(JsValue::from_str(&serde_json::json!({"spot": 100.0, "strike": 110.0, "rate": 0.03, "dividend_yield": 0.01, "volatility": sigma, "time_to_expiry": 0.75, "option_type": "call"}).to_string()))
    .expect("finite price");
    assert!((price - premium).abs() < 1e-12);
    let iv = implied_vol(
        JsValue::from_str(r#"{"kind":"black_scholes","spot":100,"strike":110,"rate":0.03,"div_yield":0.01,"expiry":0.75,"is_call":true}"#),
        JsValue::from(premium),
        JsValue::from_str(r#"{"max_vol":5,"vol_tol":1e-14,"max_iterations":150,"price_abs_tol":0,"price_rel_tol":1e-9}"#),
    )
    .expect("solver should converge");
    assert!((iv - sigma).abs() < 1e-6, "iv={iv} sigma={sigma}");
}

#[wasm_bindgen_test]
fn bs_price_rejects_non_finite_result() {
    // A degenerate input (huge maturity with a negative rate) drives
    // `exp(-r*t)` to `+inf`, which escapes the core's `.max(0.0)` clamp.
    // The binding guard must surface that as a thrown error rather than a
    // silent non-finite value crossing the wasm boundary.
    let result = bs_price(JsValue::from_str(&serde_json::json!({"spot": 100.0, "strike": 100.0, "rate": -1.0, "dividend_yield": 0.0, "volatility": 0.2, "time_to_expiry": 1.0e6, "option_type": "put"}).to_string()));
    assert!(
        result.is_err(),
        "a non-finite Black-Scholes price must produce an error"
    );
    let call = bs_price(JsValue::from_str(
        r#"{"spot":100,"strike":100,"rate":0.05,"dividend_yield":0.02,"volatility":0.2,"time_to_expiry":1,"option_type":"call"}"#,
    ))
    .expect("valid ATM call");
    // QuantLib 1.43 Black call on the one-year 3% carry forward.
    assert!((call - 9.227_005_508_154_061).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn quanto_option_price_rejects_non_finite_result() {
    // Same degenerate-maturity path: a non-finite quanto price must throw.
    let result = quanto_option_price(
        JsValue::from_str(
            r#"{"spot": 100.0, "strike": 100.0, "rate": -1.0, "volatility": 0.20, "time_to_expiry": 1.0e6, "dividend_yield": 0.0, "option_type": "put"}"#,
        ),
        JsValue::from(0.01),
        JsValue::from(0.10),
        JsValue::from(0.3),
    );
    assert!(
        result.is_err(),
        "a non-finite quanto option price must produce an error"
    );
    // QuantLib 1.43 blackFormula, 40 bp quanto-adjusted carry and 3% domestic discounting.
    let call = quanto_option_price(
        JsValue::from_str(
            r#"{"spot": 100.0, "strike": 100.0, "rate": 0.03, "volatility": 0.20, "time_to_expiry": 1.0, "dividend_yield": 0.0, "option_type": "call"}"#,
        ),
        JsValue::from(0.01),
        JsValue::from(0.10),
        JsValue::from(0.3),
    )
    .expect("valid quanto call");
    assert!((call - 7.941_662_340_083_143).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn bs_cos_call_matches_black_forward_price() {
    let p = bs_cos_price(
        JsValue::from_str(
            r#"{"spot": 100.0, "strike": 100.0, "rate": 0.05, "dividend_yield": 0.02, "time_to_expiry": 1.0, "volatility": 0.2, "option_type": "call"}"#,
        ),
        JsValue::from_str(r#"{"initial_terms":64,"initial_l":10,"price_abs_tol":1e-8}"#),
    )
    .expect("price");
    // QuantLib 1.43 blackFormula, 3% carry and 5% domestic discounting.
    assert!((p - 9.227_005_508_154_061).abs() < 1e-12, "COS call {p}");
}

#[wasm_bindgen_test]
fn heston_price_call_matches_analytic_reference() {
    let p = heston_price(
        JsValue::from_str(
            r#"{"spot": 100.0, "strike": 100.0, "rate": 0.05, "dividend_yield": 0.02, "time_to_expiry": 1.0, "option_type": "call"}"#,
        ),
        JsValue::from_str(
            r#"{"kappa": 2.0, "theta": 0.04, "vol_of_vol": 0.3, "rho": -0.7, "v0": 0.04}"#,
        ),
    )
    .expect("finite price");
    // QuantLib 1.43 AnalyticHestonEngine, one year on flat continuous curves.
    assert!((p - 9.059_506_894_704_409).abs() < 1e-12, "Heston call {p}");
}
