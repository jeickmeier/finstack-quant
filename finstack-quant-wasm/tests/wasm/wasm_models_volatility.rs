//! wasm-bindgen-test suite for `api::models::volatility`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::models::volatility::*;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn sabr(alpha: f64, beta: f64, nu: f64, rho: f64) -> JsSabrParameters {
    JsSabrParameters::new(
        JsValue::from(alpha),
        JsValue::from(beta),
        JsValue::from(nu),
        JsValue::from(rho),
        None,
    )
    .expect("params")
}

#[wasm_bindgen_test]
fn sabr_model_computes_atm_vol() {
    let p = sabr(0.2, 1.0, 0.3, -0.2);
    let smile = JsSabrSmile::new(
        &p,
        JsValue::from(100.0),
        JsValue::from(1.0),
        JsValue::from("lognormal"),
    )
    .expect("smile");
    let atm = smile.atm_vol().expect("atm_vol");
    assert!((atm - 0.200_81).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn sabr_parameters_computes_implied_vol() {
    let p = sabr(0.2, 0.5, 0.3, -0.2);
    let vol = p
        .implied_vol(
            JsValue::from(0.03),
            JsValue::from(0.03),
            JsValue::from(1.0),
            JsValue::from("lognormal"),
        )
        .expect("implied_vol");
    assert!((vol - 1.168_878_684_652_315).abs() < 1e-12);
    assert!(p.shift().is_none());
}

#[wasm_bindgen_test]
fn sabr_calibrator_requires_explicit_controls() {
    assert!(JsSabrCalibrator::new(JsValue::NULL).is_err());
}

#[wasm_bindgen_test]
fn sabr_calibrates_independent_lognormal_quotes() {
    let p = sabr(0.05, 0.5, 0.4, -0.1);
    let strikes = vec![0.01_f64, 0.02, 0.03, 0.04, 0.05];
    let smile = JsSabrSmile::new(
        &p,
        JsValue::from(0.03),
        JsValue::from(1.0),
        JsValue::from("lognormal"),
    )
    .expect("smile");
    let vols = smile
        .generate_smile(JsValue::from(strikes.clone()))
        .expect("smile");

    // Independent Decimal exact-CEV and Hagan midpoint quotes.
    let quotes = vec![
        0.461_453_005_388_325_4,
        0.343_277_846_421_030_26,
        0.292_300_320_750_160_55,
        0.274_169_959_984_454_9,
        0.271_809_563_009_931_8,
    ];
    assert_eq!(vols.len(), quotes.len());
    for (vol, quote) in vols.iter().zip(&quotes) {
        assert!((vol - quote).abs() < 1e-12);
    }
    let calibrator=JsSabrCalibrator::new(js_sys::JSON::parse(r#"{"residual_tolerance":1e-12,"step_tolerance":1e-12,"max_iterations":2000,"nu_bounds":[0.001,2.0],"rho_bounds":[-0.99,0.99]}"#).expect("controls")).expect("checked calibrator");
    let request = serde_json::json!({"forward":0.03,"strikes":strikes,"market_vols":quotes,"time_to_expiry":1.0,"beta":0.5,"convention":"lognormal","shift":null,"mode":"free","max_abs_quote_error":1e-6});
    let fitted = calibrator
        .calibrate(js_sys::JSON::parse(&request.to_string()).expect("request"))
        .expect("calibrate");
    let fitted: finstack_quant_models::volatility::sabr::SabrCalibrationOutcome =
        serde_wasm_bindgen::from_value(fitted).expect("typed calibration outcome");
    assert!((fitted.parameters.beta() - 0.5).abs() < 1e-12);
    assert!((fitted.parameters.alpha() - 0.05).abs() < 1e-8);
    assert!((fitted.parameters.nu() - 0.4).abs() < 1e-8);
    assert!((fitted.parameters.rho() - -0.1).abs() < 1e-8);
    assert_eq!(fitted.quote_errors.len(), 5);
    assert!(
        fitted
            .total_iterations
            .is_none_or(|n| n >= fitted.winning_iterations)
    );
    assert!(fitted.max_abs_quote_error <= 1e-6);
}

#[wasm_bindgen_test]
fn sabr_parameters_reject_non_number_arguments() {
    assert!(
        JsSabrParameters::new(
            JsValue::from("0.2"),
            JsValue::from(0.5),
            JsValue::from(0.3),
            JsValue::from(-0.2),
            None,
        )
        .is_err()
    );
    assert!(
        JsSabrParameters::new(
            JsValue::NULL,
            JsValue::from(0.5),
            JsValue::from(0.3),
            JsValue::from(-0.2),
            None,
        )
        .is_err()
    );
}
