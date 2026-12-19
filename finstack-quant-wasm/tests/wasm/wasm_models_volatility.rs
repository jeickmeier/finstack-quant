//! wasm-bindgen-test suite for `api::models::volatility`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::models::volatility::*;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

// Independent QuantLib 1.43 sabrVolatility lognormal quotes. Allow
// 1e-12 for Hagan evaluation and 1e-8 for nonlinear parameter recovery.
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
        JsValue::from("black_lognormal"),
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
            JsValue::from("black_lognormal"),
        )
        .expect("implied_vol");
    assert!((vol - 1.168_878_684_652_315).abs() < 1e-12);
    assert!(!p.supports_negative_rates());
}

#[wasm_bindgen_test]
fn sabr_calibrator_reports_configured_tolerance() {
    let calibrated = JsSabrCalibrator::new()
        .with_tolerance(JsValue::from(1e-6))
        .unwrap();
    assert_eq!(calibrated.tolerance(), 1e-6);
}

#[wasm_bindgen_test]
fn sabr_calibrates_independent_lognormal_quotes() {
    let p = sabr(0.05, 0.5, 0.4, -0.1);
    let strikes = vec![0.01_f64, 0.02, 0.03, 0.04, 0.05];
    let smile = JsSabrSmile::new(
        &p,
        JsValue::from(0.03),
        JsValue::from(1.0),
        JsValue::from("black_lognormal"),
    )
    .expect("smile");
    let vols = smile
        .generate_smile(JsValue::from(strikes.clone()))
        .expect("smile");

    let quotes = vec![
        0.460_030_575_281_605_8,
        0.343_225_834_105_146_07,
        0.292_300_320_750_160_6,
        0.274_161_156_073_632_84,
        0.271_712_496_183_353_8,
    ];
    assert_eq!(vols.len(), quotes.len());
    for (vol, quote) in vols.iter().zip(&quotes) {
        assert!((vol - quote).abs() < 1e-12);
    }
    let calibrator = JsSabrCalibrator::new();
    let fitted = calibrator
        .calibrate(
            JsValue::from(0.03),
            JsValue::from(strikes),
            JsValue::from(quotes),
            JsValue::from(1.0),
            JsValue::from(0.5),
            JsValue::from("black_lognormal"),
        )
        .expect("calibrate");
    let fitted: finstack_quant_models::volatility::sabr::SabrCalibrationOutcome =
        serde_wasm_bindgen::from_value(fitted).expect("typed calibration outcome");
    assert!((fitted.parameters.beta - 0.5).abs() < 1e-12);
    assert!((fitted.parameters.alpha - 0.05).abs() < 1e-8);
    assert!((fitted.parameters.nu - 0.4).abs() < 1e-8);
    assert!((fitted.parameters.rho - -0.1).abs() < 1e-8);
    assert_eq!(fitted.quote_errors.len(), 5);
    assert!(fitted.total_iterations >= fitted.winning_iterations);
    assert!(fitted.max_relative_quote_error <= 1e-6);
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
