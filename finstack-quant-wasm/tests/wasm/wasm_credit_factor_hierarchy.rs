//! wasm-bindgen-test suite for the credit factor hierarchy WASM surface.
//!
//! Covers `CreditFactorModel` JSON round-trip and the calibrate → serialize →
//! decompose pipeline.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::models::factor::credit::{
    JsCreditCalibrator, JsCreditFactorModel, JsFactorCovarianceForecast,
};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

// ---- helpers ----------------------------------------------------------------

fn host_cases() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../finstack-quant/factor/tests/data/credit_host_cases.json"
    ))
    .expect("shared credit reference inputs and targets")
}

// ---- tests ------------------------------------------------------------------

/// JSON round-trip: load the canonical artifact, re-serialize, verify
/// the namespaced `schema` marker is preserved.
#[wasm_bindgen_test]
fn credit_factor_model_round_trips_through_json() {
    let json = include_str!(
        "../../../finstack-quant/factor/tests/data/canonical/credit_factor_model.json"
    );
    let model = JsCreditFactorModel::from_json(JsValue::from(json))
        .expect("from_json must succeed on the canonical artifact");
    let out = model.to_json().expect("to_json must succeed");

    let parsed_in: serde_json::Value = serde_json::from_str(json).unwrap();
    let parsed_out: serde_json::Value = serde_json::from_str(&out).unwrap();

    assert_eq!(
        parsed_in["schema"], parsed_out["schema"],
        "schema must be preserved through round-trip"
    );
}

/// Level indices are strict whole numbers: `1.5` and `-1` throw instead of
/// truncating or wrapping to another hierarchy level.
#[wasm_bindgen_test]
fn level_values_reject_non_integer_indices() {
    let case = host_cases();
    let calibrator = JsCreditCalibrator::new(JsValue::from(case["config"].to_string()))
        .expect("JsCreditCalibrator::new must succeed");
    let model = calibrator
        .calibrate(JsValue::from(case["inputs"].to_string()))
        .expect("calibrate must succeed on minimal inputs");
    let model_json = model.to_json().expect("to_json must succeed");

    let parsed: serde_json::Value = serde_json::from_str(&model_json).unwrap();
    assert_eq!(
        parsed["schema"].as_str().unwrap(),
        "finstack_quant.credit_factor_model/1",
        "schema must match the canonical v1 marker"
    );
    assert_eq!(model.schema(), "finstack_quant.credit_factor_model/1");

    let spreads = r#"{"ISSUER-A": 0.0150, "ISSUER-B": 0.0175}"#;
    let levels = finstack_quant_wasm::api::models::factor::credit::decompose_levels(
        &model,
        JsValue::from(spreads),
        JsValue::from(0.0100),
        JsValue::from("2024-03-31"),
        None,
    )
    .expect("decompose_levels");
    assert!(levels.level_values(JsValue::from(0)).is_ok());
    for bad in [JsValue::from(1.5), JsValue::from(-1), JsValue::from("0")] {
        assert!(levels.level_values(bad).is_err());
    }
}

#[wasm_bindgen_test]
fn covariance_forecast_returns_structured_objects() {
    let case = host_cases();
    let calibrator =
        JsCreditCalibrator::new(JsValue::from(case["config"].to_string())).expect("calibrator");
    let model = calibrator
        .calibrate(JsValue::from(case["inputs"].to_string()))
        .expect("model");
    let forecast = JsFactorCovarianceForecast::new(&model);

    let covariance = forecast
        .covariance_at(JsValue::from(0.25))
        .expect("covariance");
    let covariance: serde_json::Value = serde_wasm_bindgen::from_value(covariance).unwrap();
    assert!(covariance["factor_ids"].is_array());
    let values = covariance["data"].as_array().expect("quarterly covariance");
    let target = case["quarter"].as_array().expect("fixed reference");
    assert_eq!(values.len(), target.len());
    for (value, expected) in values.iter().zip(target) {
        assert!((value.as_f64().unwrap() - expected.as_f64().unwrap()).abs() < 1e-12);
    }

    let config = forecast
        .factor_model_at(JsValue::from(0.25), JsValue::from("\"variance\""))
        .expect("factor model");
    let config: serde_json::Value = serde_wasm_bindgen::from_value(config).unwrap();
    assert!(config["factors"].is_array());
    assert!(config["covariance"].is_object());
    assert_eq!(config["risk_measure"], "variance");
    assert_eq!(config["horizon_years"], 0.25);
    assert_eq!(
        config["matching"]["credit_hierarchical"]["horizon_years"],
        0.25
    );
    let projected = config["covariance"]["data"]
        .as_array()
        .expect("quarterly factor model");
    assert_eq!(projected.len(), target.len());
    for (value, expected) in projected.iter().zip(target) {
        assert!((value.as_f64().unwrap() - expected.as_f64().unwrap()).abs() < 1e-12);
    }
    let residual = forecast
        .idiosyncratic_vol(JsValue::from("ISSUER-A"), JsValue::from(0.25))
        .unwrap();
    assert_eq!(residual, 5.0);
    assert!(forecast.covariance_at(JsValue::from("one_step")).is_err());

    // FACTOR-001 and FACTOR-011 require the same choices on every host.
    assert!(
        forecast
            .factor_model_at(JsValue::from(0.25), JsValue::UNDEFINED)
            .is_err()
    );
    assert!(JsCreditCalibrator::new(JsValue::UNDEFINED).is_err());
}

#[wasm_bindgen_test]
fn ridge_correlation_diagnostics_repair_validation_and_restore_forecast() {
    let case = host_cases();
    let calibrator = JsCreditCalibrator::new(JsValue::from(case["config"].to_string()))
        .expect("ridge calibrator");
    let model = calibrator
        .calibrate(JsValue::from(case["inputs"].to_string()))
        .expect("ridge calibrate");
    let json = model.to_json().expect("to_json");
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["diagnostics"]["covariance"]["strategy"], "ridge");
    let pre = &parsed["diagnostics"]["covariance"]["pre_ridge_correlation"];
    assert!((pre["data"][0][1].as_f64().unwrap() - 1.0).abs() < 1e-13);
    assert!(
        (parsed["static_correlation"]["data"][0][1].as_f64().unwrap()
            - case["post_ridge_correlation"].as_f64().unwrap())
        .abs()
            < 1e-13
    );

    let restored = JsCreditFactorModel::from_json(JsValue::from(&json)).expect("restore ridge");
    let cov = JsFactorCovarianceForecast::new(&restored)
        .covariance_at(JsValue::from(0.25))
        .expect("restored forecast");
    let cov_val: serde_json::Value = serde_wasm_bindgen::from_value(cov).unwrap();
    assert_eq!(
        cov_val["factor_ids"],
        serde_json::json!(["credit::generic", "credit::level0::Rating::IG"])
    );
    assert!((cov_val["data"][0].as_f64().unwrap() - 3.125).abs() < 1e-12);

    // Tampered static_correlation must fail on from_json.
    let mut tampered = parsed;
    tampered["static_correlation"]["data"][0][1] = serde_json::Value::from(0.999);
    tampered["static_correlation"]["data"][1][0] = serde_json::Value::from(0.999);
    let tampered_str = serde_json::to_string(&tampered).unwrap();
    assert!(JsCreditFactorModel::from_json(JsValue::from(&tampered_str)).is_err());

    // Negative correlation_repair.max_distance must fail calibration validation.
    let bad_cfg = serde_json::json!({
        "policy": "globally_off",
        "hierarchy": { "levels": [] },
        "min_bucket_size_per_level": { "per_level": [] },
        "vol_model": "sample",
        "covariance_strategy": "full_sample_repaired",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "bucket_weighting": "dts",
        "correlation_repair": { "max_iter": 200, "tol": 1e-10, "max_distance": -0.1 }
    });
    let bad_cal = JsCreditCalibrator::new(JsValue::from(bad_cfg.to_string())).expect("constructs");
    assert!(
        bad_cal
            .calibrate(JsValue::from(case["inputs"].to_string()))
            .is_err()
    );
}
