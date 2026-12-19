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

fn minimal_config_json() -> String {
    serde_json::json!({
        "policy": "globally_off",
        "hierarchy": { "levels": ["rating", "region"] },
        "min_bucket_size_per_level": { "per_level": [1, 1] },
        "vol_model": "sample",
        "covariance_strategy": "diagonal",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "bucket_weighting": "equal"
    })
    .to_string()
}

/// Build a minimal but valid `CreditCalibrationInputs` JSON.
///
/// 3 issuers × 24 monthly obs (2022-04-01 … 2024-03-01), same layout as the
/// native fixture in `credit_factor_model.rs`.
fn minimal_inputs_json() -> String {
    // 24 regular month-end dates ending 2024-03-31.
    let dates: Vec<String> = {
        let end =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::March, 31)
                .unwrap();
        let mut d = end;
        let mut v = Vec::with_capacity(24);
        v.push(d.to_string());
        for _ in 1..24 {
            d = d
                .replace_day(1)
                .unwrap()
                .checked_sub(time::Duration::days(1))
                .unwrap();
            v.push(d.to_string());
        }
        v.reverse();
        v
    };

    let n = dates.len();

    let make_series = |base: f64| -> Vec<serde_json::Value> {
        (0..n)
            .map(|i| serde_json::Value::from(base + 0.0005 * (i as f64).sin()))
            .collect()
    };

    let as_of = dates.last().unwrap().clone();

    serde_json::json!({
        "history_panel": {
            "dates": dates,
            "spreads": {
                "ISSUER-A": make_series(0.0150),
                "ISSUER-B": make_series(0.0175),
                "ISSUER-C": make_series(0.0200)
            }
        },
        "issuer_tags": {
            "tags": {
                "ISSUER-A": { "rating": "IG", "region": "EU" },
                "ISSUER-B": { "rating": "IG", "region": "NA" },
                "ISSUER-C": { "rating": "HY", "region": "EU" }
            }
        },
        "generic_factor": {
            "spec": { "name": "CDX IG 5Y", "series_id": "cdx.ig.5y" },
            "values": (0..n).map(|i| 0.0100 + 0.00005 * (i as f64).sin()).collect::<Vec<f64>>()
        },
        "as_of": as_of,
        "as_of_spreads": {
            "ISSUER-A": 0.0150,
            "ISSUER-B": 0.0175,
            "ISSUER-C": 0.0200
        },
        "idiosyncratic_overrides": { "ISSUER-A": 0.001 }
    })
    .to_string()
}

// ---- tests ------------------------------------------------------------------

/// JSON round-trip: load the golden artifact, re-serialize, verify
/// the namespaced `schema` marker is preserved.
#[wasm_bindgen_test]
fn credit_factor_model_round_trips_through_json() {
    let json = include_str!(
        "../../../finstack-quant/factor/tests/data/canonical/credit_factor_model.json"
    );
    let model = JsCreditFactorModel::from_json(JsValue::from(json))
        .expect("from_json must succeed on golden artifact");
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
    let calibrator = JsCreditCalibrator::new(Some(JsValue::from(&minimal_config_json())))
        .expect("JsCreditCalibrator::new must succeed");
    let model = calibrator
        .calibrate(JsValue::from(&minimal_inputs_json()))
        .expect("calibrate must succeed on minimal inputs");
    let model_json = model.to_json().expect("to_json must succeed");

    let parsed: serde_json::Value = serde_json::from_str(&model_json).unwrap();
    assert_eq!(
        parsed["schema"].as_str().unwrap(),
        "finstack_quant.credit_factor_model/1",
        "schema must match the canonical v1 marker"
    );
    assert_eq!(model.schema(), "finstack_quant.credit_factor_model/1");

    let spreads = r#"{"ISSUER-A": 0.0150, "ISSUER-B": 0.0175, "ISSUER-C": 0.0200}"#;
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
    let calibrator =
        JsCreditCalibrator::new(Some(JsValue::from(&minimal_config_json()))).expect("calibrator");
    let model = calibrator
        .calibrate(JsValue::from(&minimal_inputs_json()))
        .expect("model");
    let forecast = JsFactorCovarianceForecast::new(&model);

    let covariance = forecast
        .covariance_at(JsValue::from(0.25))
        .expect("covariance");
    let covariance: serde_json::Value = serde_wasm_bindgen::from_value(covariance).unwrap();
    assert!(covariance["factor_ids"].is_array());
    assert!(covariance["data"].is_array());

    let config = forecast
        .factor_model_at(JsValue::from(0.25), Some(JsValue::from("\"variance\"")))
        .expect("factor model");
    let config: serde_json::Value = serde_wasm_bindgen::from_value(config).unwrap();
    assert!(config["factors"].is_array());
    assert!(config["covariance"].is_object());
    assert_eq!(config["risk_measure"], "variance");
    assert_eq!(
        config["matching"]["credit_hierarchical"]["horizon_years"],
        0.25
    );
    assert_eq!(config["covariance"], covariance);
    let residual = forecast
        .idiosyncratic_vol(JsValue::from("ISSUER-A"), JsValue::from(0.25))
        .unwrap();
    assert_eq!(residual, 5.0);
    assert!(forecast.covariance_at(JsValue::from("one_step")).is_err());

    // Omitted risk measure resolves to the Rust `RiskMeasure::default()`.
    let defaulted = forecast
        .factor_model_at(JsValue::from(0.25), None)
        .expect("default risk measure");
    let defaulted: serde_json::Value = serde_wasm_bindgen::from_value(defaulted).unwrap();
    assert_eq!(defaulted["risk_measure"], "variance");
    assert!(JsCreditCalibrator::new(None).is_ok());
}

#[wasm_bindgen_test]
fn ridge_correlation_diagnostics_repair_validation_and_restore_forecast() {
    let ridge_cfg = serde_json::json!({
        "policy": "globally_off",
        "hierarchy": { "levels": ["rating", "region"] },
        "min_bucket_size_per_level": { "per_level": [1, 1] },
        "vol_model": "sample",
        "covariance_strategy": { "ridge": { "alpha": 0.5 } },
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "bucket_weighting": "equal"
    })
    .to_string();
    let calibrator =
        JsCreditCalibrator::new(Some(JsValue::from(&ridge_cfg))).expect("ridge calibrator");
    let model = calibrator
        .calibrate(JsValue::from(&minimal_inputs_json()))
        .expect("ridge calibrate");
    let json = model.to_json().expect("to_json");
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["diagnostics"]["covariance"]["strategy"], "ridge");
    assert!(parsed["diagnostics"]["covariance"]["pre_ridge_correlation"].is_object());

    let restored = JsCreditFactorModel::from_json(JsValue::from(&json)).expect("restore ridge");
    let cov = JsFactorCovarianceForecast::new(&restored)
        .covariance_at(JsValue::from(0.25))
        .expect("restored forecast");
    let cov_val: serde_json::Value = serde_wasm_bindgen::from_value(cov).unwrap();
    assert_eq!(
        cov_val["factor_ids"],
        parsed["config"]["covariance"]["factor_ids"]
    );

    // Tampered static_correlation must fail on from_json.
    let mut tampered = parsed;
    tampered["static_correlation"]["data"][0][1] = serde_json::Value::from(0.999);
    tampered["static_correlation"]["data"][1][0] = serde_json::Value::from(0.999);
    let tampered_str = serde_json::to_string(&tampered).unwrap();
    assert!(JsCreditFactorModel::from_json(JsValue::from(&tampered_str)).is_err());

    // Negative correlation_repair.max_distance must fail calibration validation.
    let bad_cfg = serde_json::json!({
        "correlation_repair": { "max_iter": 200, "tol": 1e-10, "max_distance": -0.1 }
    })
    .to_string();
    let bad_cal = JsCreditCalibrator::new(Some(JsValue::from(&bad_cfg))).expect("constructs");
    assert!(
        bad_cal
            .calibrate(JsValue::from(&minimal_inputs_json()))
            .is_err()
    );
}
