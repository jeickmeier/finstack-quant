//! wasm-bindgen-test suite for `api::models::credit`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_models::credit::DynamicRecoverySpec;
use finstack_quant_models::credit::EndogenousHazardSpec;
use finstack_quant_models::credit::MertonModel;
use finstack_quant_models::credit::ToggleExerciseModel;
use finstack_quant_wasm::api::models::credit::*;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

// One- and five-year d2, Gaussian CDF and recovery-adjusted spreads
// evaluated offline using Decimal and NormalDist. Numerical references
// allow 1e-12 for floating-point evaluation across Rust and WASM.
fn wasm_merton() -> JsMertonModel {
    JsMertonModel::new(
        JsValue::from(100.0),
        JsValue::from(0.20),
        JsValue::from(80.0),
        JsValue::from(0.05),
        JsValue::from(0.0),
        JsValue::from("terminal"),
        JsValue::from("geometric_brownian"),
    )
    .expect("merton")
}

fn native_merton() -> MertonModel {
    MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("merton")
}

#[wasm_bindgen_test]
fn merton_distance_to_default_matches_native() {
    let dd_wasm = wasm_merton()
        .distance_to_default(JsValue::from(1.0))
        .expect("dd");
    assert!((dd_wasm - 1.265_717_756_571_048_7).abs() < 1e-12);
    let dd_native = native_merton().distance_to_default(1.0).expect("distance");
    assert!(
        (dd_wasm - dd_native).abs() < 1e-12,
        "WASM dd ({dd_wasm}) must match native ({dd_native})"
    );
}

#[wasm_bindgen_test]
fn merton_implied_spread_matches_native() {
    let spread_wasm = wasm_merton()
        .implied_spread(JsValue::from(5.0), JsValue::from(0.40))
        .expect("spread");
    assert!((spread_wasm - 0.025_844_371_695_078_23).abs() < 1e-12);
    let spread_native = native_merton().implied_spread(5.0, 0.40).expect("spread");
    assert!(
        (spread_wasm - spread_native).abs() < 1e-12,
        "WASM spread ({spread_wasm}) must match native ({spread_native})"
    );
}

#[wasm_bindgen_test]
fn merton_default_probabilities_match_the_scalar_method() {
    let model = wasm_merton();
    let grid = model
        .default_probabilities(JsValue::from(js_sys::Float64Array::from(
            [1.0, 5.0].as_slice(),
        )))
        .expect("valid model horizons");
    let native = native_merton();
    assert_eq!(grid.len(), 2);
    assert!((grid[0] - 0.102_807_074_402_666_75).abs() < 1e-12);
    assert!((grid[1] - 0.202_035_034_413_086_23).abs() < 1e-12);
    assert!(
        (grid[0]
            - native
                .default_probability(1.0)
                .expect("valid model horizon"))
        .abs()
            < 1e-12
    );
    assert!(
        (grid[1]
            - native
                .default_probability(5.0)
                .expect("valid model horizon"))
        .abs()
            < 1e-12
    );
}

#[wasm_bindgen_test]
fn dynamic_recovery_at_notional_matches_native() {
    let r_wasm = JsDynamicRecoverySpec::constant(JsValue::from(0.40))
        .expect("spec")
        .recovery_at_notional(JsValue::from(100.0))
        .expect("r");
    assert_eq!(r_wasm, 0.40);
    let r_native = DynamicRecoverySpec::constant(0.40)
        .expect("spec")
        .recovery_at_notional(100.0)
        .expect("valid recovery");
    assert!((r_wasm - r_native).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn endogenous_hazard_matches_native() {
    let wasm = JsEndogenousHazardSpec::power_law(
        JsValue::from(0.10),
        JsValue::from(1.5),
        JsValue::from(2.5),
    )
    .expect("spec");
    let native = EndogenousHazardSpec::power_law(0.10, 1.5, 2.5).expect("spec");
    let at_leverage = wasm.hazard_at_leverage(JsValue::from(2.0)).expect("h");
    // Independent 60-digit power-law worksheet for leverage 2 and debt 120 with EBITDA 66.67.
    assert!((at_leverage - 0.205_280_095_711_866_92).abs() < 1e-12);
    assert!((at_leverage - native.hazard_at_leverage(2.0).expect("native hazard")).abs() < 1e-12);
    let after_pik = wasm
        .hazard_after_pik_accrual(JsValue::from(120.0), JsValue::from(66.67))
        .expect("h");
    assert!((after_pik - 0.157_724_380_274_614_3).abs() < 1e-12);
    assert!(
        (after_pik
            - native
                .hazard_after_pik_accrual(120.0, 66.67)
                .expect("native PIK hazard"))
        .abs()
            < 1e-12
    );
}

#[wasm_bindgen_test]
fn toggle_equity_comparison_keeps_exact_replay_identity() {
    let controls = r#"{"paths":10000,"steps":2,"asset_vol":0.25,"horizon":5,"risk_free_rate":0.04,"seed":"18446744073709551615","stream":"9007199254740993","work_budget":20000}"#;
    let model =
        JsToggleExerciseModel::equity_comparison(JsValue::from_str(controls)).expect("model");
    let json = model.to_json().expect("json");
    let parsed: ToggleExerciseModel =
        serde_json::from_str(&json).expect("payload must deserialize");
    assert!(matches!(parsed, ToggleExerciseModel::EquityComparison(_)));
    assert!(json.contains("18446744073709551615") && json.contains("9007199254740993"));
    let oversized = controls.replace("10000", "9007199254740993");
    assert!(JsToggleExerciseModel::equity_comparison(JsValue::from_str(&oversized)).is_err());
}

#[wasm_bindgen_test]
fn merton_from_independent_equity_quotes() {
    // QuantLib 1.43 BlackCalculator equity and delta-implied equity volatility.
    let calibrated = JsMertonModel::from_equity(
        JsValue::from(24.588_835_443_927_75),
        JsValue::from(0.755_332_561_220_793_3),
        JsValue::from(80.0),
        JsValue::from(0.05),
        JsValue::from(0.0),
        JsValue::from(1.0),
        JsValue::from_str(
            r#"{"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11}"#,
        ),
    )
    .expect("calibration");
    let model = js_sys::Array::from(&calibrated).get(0);
    let read = |name: &str| {
        js_sys::Reflect::get(&model, &JsValue::from_str(name))
            .expect("model getter")
            .as_f64()
            .expect("numeric property")
    };
    assert!(
        (read("assetValue") - 100.0).abs() < 1e-6,
        "asset value calibration"
    );
    assert!(
        (read("assetVol") - 0.20).abs() < 1e-6,
        "asset vol calibration"
    );
}

#[wasm_bindgen_test]
fn merton_implied_equity_matches_native() {
    let pair = wasm_merton()
        .implied_equity(JsValue::from(1.0))
        .expect("equity");
    // The same independent BlackCalculator quotes used for the inverse.
    assert!((pair[0] - 24.588_835_443_927_75).abs() < 1e-12);
    assert!((pair[1] - 0.755_332_561_220_793_3).abs() < 1e-12);
    let (equity_native, vol_native) = native_merton().implied_equity(1.0).expect("native");
    assert!((pair[0] - equity_native).abs() < 1e-12);
    assert!((pair[1] - vol_native).abs() < 1e-12);
}
