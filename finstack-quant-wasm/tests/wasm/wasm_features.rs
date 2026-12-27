//! wasm-bindgen-test suite for `api::features`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::features::{
    neutralize, risk_scaled_weights, transform_cross_sectional, transform_panel_json,
    transform_timeseries, transform_timeseries_pairwise,
};
use serde_json::json;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

#[wasm_bindgen_test]
fn transform_timeseries_and_cross_sectional_return_js_arrays() {
    let values = crate::js_object(&vec![Some(12.0), Some(10.0), Some(21.0), Some(20.0)]);
    let entity = crate::js_object(&vec!["A", "A", "B", "B"]);
    let order = crate::js_object(&vec![
        "2026-01-02",
        "2026-01-01",
        "2026-01-02",
        "2026-01-01",
    ]);
    let params = crate::js_object(&json!({"periods": 1}));

    let returns = transform_timeseries(values, entity, order, JsValue::from("returns"), params)
        .expect("returns");
    let returns: Vec<Option<f64>> = serde_wasm_bindgen::from_value(returns).expect("returns vec");
    assert_eq!(returns.len(), 4);
    assert_eq!(returns[3], None);
    assert!((returns[0].expect("A return") - 0.2).abs() < 1e-12);
    assert_eq!(returns[1], None);
    assert!((returns[2].expect("B return") - 0.05).abs() < 1e-12);

    let values = crate::js_object(&vec![Some(1.0), Some(2.0), Some(100.0), Some(5.0)]);
    let time_key = crate::js_object(&vec![
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
        "2026-01-02",
    ]);
    let ranks = transform_cross_sectional(
        values,
        time_key,
        JsValue::from("rank"),
        JsValue::UNDEFINED,
        None,
    )
    .expect("rank");
    let ranks: Vec<Option<f64>> = serde_wasm_bindgen::from_value(ranks).expect("rank vec");
    assert_eq!(ranks, vec![Some(0.0), Some(0.5), Some(1.0), Some(0.0)]);
}

#[wasm_bindgen_test]
fn transform_expanded_feature_ops_return_js_arrays() {
    let values = crate::js_object(&vec![Some(1.0), Some(2.0), Some(2.0), Some(4.0)]);
    let time_key = crate::js_object(&vec![
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
    ]);

    let ranks = transform_cross_sectional(
        values,
        time_key,
        JsValue::from("percentile_rank"),
        JsValue::UNDEFINED,
        None,
    )
    .expect("percentile");
    let ranks: Vec<Option<f64>> = serde_wasm_bindgen::from_value(ranks).expect("rank vec");
    assert_eq!(ranks, vec![Some(0.2), Some(0.5), Some(0.5), Some(0.8)]);

    let values = crate::js_object(&vec![Some(1.0), None, Some(f64::NAN)]);
    let time_key = crate::js_object(&vec!["2026-01-01", "2026-01-01", "2026-01-01"]);
    let params = crate::js_object(&json!({"value": 7.0}));
    let filled = transform_cross_sectional(
        values,
        time_key,
        JsValue::from("fill_missing"),
        params,
        None,
    )
    .expect("filled");
    let filled: Vec<Option<f64>> = serde_wasm_bindgen::from_value(filled).expect("filled vec");
    assert_eq!(filled, vec![Some(1.0), Some(7.0), Some(7.0)]);

    let values = crate::js_object(&vec![Some(1.0), Some(3.0), Some(6.0)]);
    let entity = crate::js_object(&vec!["A", "A", "A"]);
    let order = crate::js_object(&vec!["2026-01-01", "2026-01-02", "2026-01-03"]);
    let diff = transform_timeseries(
        values,
        entity,
        order,
        JsValue::from("diff"),
        JsValue::UNDEFINED,
    )
    .expect("diff");
    let diff: Vec<Option<f64>> = serde_wasm_bindgen::from_value(diff).expect("diff vec");
    assert_eq!(diff, vec![None, Some(2.0), Some(3.0)]);
}

#[wasm_bindgen_test]
fn transform_cross_sectional_rejects_removed_aliases() {
    for alias in ["clip_by_quantile", "dollar_neutral_weights"] {
        let values = crate::js_object(&vec![Some(1.0), Some(2.0)]);
        let time_key = crate::js_object(&vec!["2026-01-01", "2026-01-01"]);
        assert!(
            transform_cross_sectional(
                values.clone(),
                time_key.clone(),
                JsValue::from(alias),
                JsValue::UNDEFINED,
                None
            )
            .is_err()
        );
        assert!(
            transform_cross_sectional(
                values,
                time_key,
                JsValue::from("zscore"),
                JsValue::NULL,
                None
            )
            .is_err()
        );
    }
}

#[wasm_bindgen_test]
fn finance_specific_feature_ops_return_js_arrays() {
    let values = crate::js_object(&vec![Some(1.0), Some(3.0), Some(10.0), Some(14.0)]);
    let time_key = crate::js_object(&vec![
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
    ]);
    let groups = crate::js_object(&vec!["tech", "tech", "fin", "fin"]);
    let grouped = transform_cross_sectional(
        values,
        time_key,
        JsValue::from("zscore"),
        JsValue::UNDEFINED,
        Some(groups),
    )
    .expect("grouped");
    let grouped: Vec<Option<f64>> = serde_wasm_bindgen::from_value(grouped).expect("grouped vec");
    assert_approx_options(&grouped, &[-1.0, 1.0, -1.0, 1.0]);

    let values = crate::js_object(&vec![Some(1.0), Some(2.0), Some(2.0), Some(4.0)]);
    let time_key = crate::js_object(&vec![
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
    ]);
    let exposures = crate::js_object(&vec![vec![Some(0.0), Some(1.0), Some(0.0), Some(1.0)]]);
    let residual = neutralize(
        values,
        time_key,
        exposures,
        JsValue::UNDEFINED,
        JsValue::UNDEFINED,
        JsValue::UNDEFINED,
    )
    .expect("neutralize");
    let residual: Vec<Option<f64>> = serde_wasm_bindgen::from_value(residual).expect("residual");
    assert_approx_options(&residual, &[-0.5, -1.0, 0.5, 1.0]);

    let values = crate::js_object(&vec![Some(1.0), Some(2.0), Some(3.0)]);
    let other = crate::js_object(&vec![Some(1.0), Some(2.0), Some(4.0)]);
    let entity = crate::js_object(&vec!["A", "A", "A"]);
    let order = crate::js_object(&vec!["2026-01-01", "2026-01-02", "2026-01-03"]);
    let params = crate::js_object(&json!({"window": 3, "min_periods": 3}));
    let beta = transform_timeseries_pairwise(
        values,
        other,
        entity,
        order,
        JsValue::from("rolling_beta"),
        params,
    )
    .expect("beta");
    let beta: Vec<Option<f64>> = serde_wasm_bindgen::from_value(beta).expect("beta vec");
    assert_eq!(beta[0], None);
    assert_eq!(beta[1], None);
    assert!((beta[2].expect("beta") - 0.6428571428571429).abs() < 1e-12);

    let values = crate::js_object(&vec![Some(1.0), Some(2.0)]);
    let time_key = crate::js_object(&vec!["2026-01-01", "2026-01-01"]);
    let volatility = crate::js_object(&vec![Some(1.0), Some(2.0)]);
    let weights = risk_scaled_weights(values, time_key, volatility).expect("weights");
    let weights: Vec<Option<f64>> = serde_wasm_bindgen::from_value(weights).expect("weights vec");
    assert_eq!(weights, vec![Some(0.0), Some(0.0)]);
}

#[wasm_bindgen_test]
fn pipeline_helper_feature_ops_return_js_arrays() {
    let values = crate::js_object(&vec![Some(1.0), Some(2.0), Some(100.0)]);
    let time_key = crate::js_object(&vec!["2026-01-01", "2026-01-01", "2026-01-01"]);
    let params = crate::js_object(&json!({"lower": 0.0, "upper": 0.5}));
    let cleaned = transform_cross_sectional(
        values.clone(),
        time_key.clone(),
        JsValue::from("winsorize"),
        params,
        None,
    )
    .expect("cleaned");
    let cleaned: Vec<Option<f64>> = serde_wasm_bindgen::from_value(cleaned).expect("cleaned vec");
    assert_eq!(cleaned, vec![Some(1.0), Some(2.0), Some(2.0)]);

    let normalized = transform_cross_sectional(
        values,
        time_key,
        JsValue::from("rank"),
        JsValue::UNDEFINED,
        None,
    )
    .expect("normalized");
    let normalized: Vec<Option<f64>> =
        serde_wasm_bindgen::from_value(normalized).expect("normalized vec");
    assert_eq!(normalized, vec![Some(0.0), Some(0.5), Some(1.0)]);

    let rank_weights_spec = json!({
        "values": [1.0, 2.0, 100.0],
        "time_key": ["2026-01-01", "2026-01-01", "2026-01-01"],
        "operations": [
            {"name": "rank", "family": "cross_sectional", "op": "rank"},
            {"name": "weights", "family": "cross_sectional", "op": "long_short_weights", "input": "rank"}
        ]
    });
    let weights_out = transform_panel_json(JsValue::from(&rank_weights_spec.to_string()))
        .expect("rank weights panel");
    let weights_json: serde_json::Value = serde_json::from_str(&weights_out).expect("weights json");
    let weights: Vec<Option<f64>> =
        serde_json::from_value(weights_json["columns"][1]["values"].clone()).expect("weights vec");
    assert_approx_options(&weights, &[-0.5, 0.0, 0.5]);

    let values = crate::js_object(&vec![Some(1.0), Some(2.0), Some(2.0), Some(4.0)]);
    let time_key = crate::js_object(&vec![
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
        "2026-01-01",
    ]);
    let exposures = crate::js_object(&vec![vec![Some(0.0), Some(1.0), Some(0.0), Some(1.0)]]);
    let z_params = crate::js_object(&json!({"output": "zscore"}));
    let scored = neutralize(
        values,
        time_key,
        exposures,
        z_params,
        JsValue::UNDEFINED,
        JsValue::UNDEFINED,
    )
    .expect("scored");
    let scored: Vec<Option<f64>> = serde_wasm_bindgen::from_value(scored).expect("scored vec");
    assert!((scored[0].expect("score") + 0.632_455_532_033_675_9).abs() < 1e-12);
    assert!((scored[3].expect("score") - 1.264_911_064_067_351_8).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn transform_panel_json_returns_json_result() {
    let spec = json!({
        "values": [10.0, 12.0, 20.0, 21.0],
        "entity": ["A", "A", "B", "B"],
        "order": ["2026-01-01", "2026-01-02", "2026-01-01", "2026-01-02"],
        "time_key": ["2026-01-01", "2026-01-02", "2026-01-01", "2026-01-02"],
        "operations": [
            {"name": "ret1", "family": "timeseries", "op": "returns", "params": {"periods": 1}},
            {"name": "rank", "family": "cross_sectional", "op": "rank", "input": "values"}
        ]
    });

    let out = transform_panel_json(JsValue::from(&spec.to_string())).expect("panel");
    let result: serde_json::Value = serde_json::from_str(&out).expect("panel JSON");
    assert_eq!(result["columns"][0]["name"], "ret1");
    assert!((result["columns"][0]["values"][1].as_f64().expect("ret1") - 0.2).abs() < 1e-12);
    assert_eq!(result["columns"][1]["name"], "rank");
    assert_eq!(result["columns"][1]["values"][2], 1.0);
}

fn assert_approx_options(got: &[Option<f64>], expected: &[f64]) {
    assert_eq!(got.len(), expected.len());
    for (index, (value, expected)) in got.iter().zip(expected).enumerate() {
        let value = value.expect("expected Some");
        assert!(
            (value - expected).abs() < 1e-12,
            "index {index}: {value} vs {expected}"
        );
    }
}
