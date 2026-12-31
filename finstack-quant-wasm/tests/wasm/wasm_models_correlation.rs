//! wasm-bindgen-test suite for `api::models::correlation`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_wasm::api::models::correlation::*;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;

#[wasm_bindgen_test]
fn validate_correlation_matrix_accepts_valid_and_rejects_invalid() {
    #[rustfmt::skip]
    let good = vec![
        1.0, 0.5, 0.3,
        0.5, 1.0, 0.4,
        0.3, 0.4, 1.0,
    ];
    assert!(
        validate_correlation_matrix(
            JsValue::from(good.to_vec()),
            JsValue::from(3),
            JsValue::from(1e-10)
        )
        .is_ok()
    );

    // Off-diagonal outside [-1, 1] must be rejected.
    #[rustfmt::skip]
    let bad = vec![
        1.0, 1.5,
        1.5, 1.0,
    ];
    assert!(
        validate_correlation_matrix(
            JsValue::from(bad.to_vec()),
            JsValue::from(2),
            JsValue::from(1e-10)
        )
        .is_err()
    );

    // Length / dimension mismatch must be rejected, not panic.
    assert!(
        validate_correlation_matrix(
            JsValue::from(good.to_vec()),
            JsValue::from(2),
            JsValue::from(1e-10)
        )
        .is_err()
    );
}

#[wasm_bindgen_test]
fn nearest_correlation_repairs_near_psd_input() {
    // Valid correlation matrix passes through unchanged.
    #[rustfmt::skip]
    let good = vec![
        1.0, 0.5, 0.3,
        0.5, 1.0, 0.4,
        0.3, 0.4, 1.0,
    ];
    let out = nearest_correlation(JsValue::from(good), JsValue::from(3), js_sys::JSON::parse(r#"{"tolerance":1e-12,"maxIterations":200,"eigenEpsilon":1e-15,"eigenMaxIterations":1000,"pivotTolerance":1e-10,"maxDistance":0.25}"#).unwrap())
        .expect("good matrix should project");
    let rows: Vec<Vec<f64>> = serde_wasm_bindgen::from_value(out).expect("rows");
    assert_eq!(rows.len(), 3);
    for (value, expected) in rows
        .iter()
        .flatten()
        .zip([1.0, 0.5, 0.3, 0.5, 1.0, 0.4, 0.3, 0.4, 1.0])
    {
        assert!((value - expected).abs() < 1e-9);
    }
}

#[wasm_bindgen_test]
fn portfolio_loss_result_handle_matches_rust() {
    let losses: JsValue = js_sys::Float64Array::from(&[0.0, 1.0, 2.0, 5.0, 10.0][..]).into();
    let result =
        JsPortfolioLossResult::from_losses(losses, JsValue::from(0.75)).expect("valid losses");
    assert_eq!(result.var(), 5.0);
    assert!((result.expected_shortfall() - 9.0).abs() < 1e-12);
    assert!(
        result
            .tranche_loss_statistics(JsValue::from(2.0), JsValue::from(6.0), JsValue::from(100.0))
            .is_ok()
    );
    let json = result.to_json().expect("json");
    let loaded = JsPortfolioLossResult::from_json(JsValue::from(&json)).expect("round trip");
    assert_eq!(loaded.to_json().unwrap(), json);
    assert_eq!(loaded.var(), 5.0);
    assert!((loaded.expected_shortfall() - 9.0).abs() < 1e-12);
    // The snapshot stores observations only. A caller cannot supply a derived VaR.
    let mut snapshot: serde_json::Value = serde_json::from_str(&json).expect("loss snapshot");
    assert_eq!(
        snapshot,
        serde_json::json!({"losses": [0.0, 1.0, 2.0, 5.0, 10.0], "confidence": 0.75})
    );
    snapshot["var"] = serde_json::json!(6.0);
    assert!(JsPortfolioLossResult::from_json(JsValue::from(snapshot.to_string())).is_err());
}

#[wasm_bindgen_test]
fn wasm_copula_spec_gaussian_and_student_t() {
    let g = JsCopulaSpec::gaussian();
    assert!(g.is_gaussian());
    assert!(!g.is_student_t());

    let Ok(t) = JsCopulaSpec::student_t(JsValue::from(5.0)) else {
        panic!("student_t(5.0) should succeed");
    };
    assert!(t.is_student_t());
    assert!(!t.is_gaussian());
}

#[wasm_bindgen_test]
fn wasm_copula_spec_random_factor_loading_and_two_factor_gaussian_build() {
    let rfl = JsCopulaSpec::random_factor_loading(JsValue::from(0.5)).unwrap();
    assert!(!rfl.is_gaussian());
    assert!(!rfl.is_student_t());
    assert!(rfl.is_rfl());
    assert!(!rfl.is_two_factor_gaussian());
    let rfl_copula = rfl.build().expect("RFL copula should build");
    assert_eq!(rfl_copula.num_factors(), 2);

    let mf = JsCopulaSpec::two_factor_gaussian(JsValue::from(0.4)).unwrap();
    assert!(mf.is_two_factor_gaussian());
    assert!(!mf.is_rfl());
    let mf_copula = mf.build().expect("multi-factor copula should build");
    assert_eq!(mf_copula.num_factors(), 2);
}

#[wasm_bindgen_test]
fn wasm_copula_rfl_tail_dependence() {
    let rfl = JsCopulaSpec::random_factor_loading(JsValue::from(0.2))
        .unwrap()
        .build()
        .expect("RFL copula should build");
    // RFL λ_L is the mass at unit loading under the calibrated clipped-normal
    // loading distribution: finite, in [0, 1], and equal to the Rust model.
    let lambda = rfl.tail_dependence(JsValue::from(0.3)).unwrap();
    let expected = CopulaSpec::random_factor_loading(0.2)
        .unwrap()
        .build()
        .unwrap()
        .tail_dependence(0.3)
        .unwrap();
    assert!((0.0..=1.0).contains(&lambda), "λ_L out of range: {lambda}");
    // Independent 128-point Gauss-Legendre integration of clipped normal
    // loadings, with the second moment constrained to 0.30.
    assert!((lambda - 0.007_235_215_584_842_179).abs() < 1e-12);
    assert_eq!(lambda, expected);
    assert!(rfl.tail_dependence(JsValue::from(-0.1)).is_err());
}

#[wasm_bindgen_test]
fn wasm_copula_from_gaussian_spec() {
    let copula = JsCopulaSpec::gaussian()
        .build()
        .expect("Gaussian copula should build");
    assert_eq!(copula.num_factors(), 1);
    assert_eq!(copula.model_name(), "One-Factor Gaussian Copula");
    assert_eq!(copula.tail_dependence(JsValue::from(0.3)).unwrap(), 0.0);

    let pd = 0.05_f64;
    let correlation = 0.3_f64;
    let cond = copula
        .conditional_default_prob(
            JsValue::from(pd),
            JsValue::from([0.0].to_vec()),
            JsValue::from(correlation),
        )
        .expect("valid Gaussian copula inputs");
    // NormalDist conditional Gaussian probability at a zero common factor.
    assert!((cond - 0.024_650_684_965_667_22).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn wasm_recovery_spec_and_model() {
    let c = JsRecoverySpec::constant(JsValue::from(0.4)).expect("0.4 is a valid recovery rate");
    assert!((c.build().unwrap().expected_recovery() - 0.4).abs() < 1e-12);
    let m = c.build().expect("valid constant recovery");
    assert!((m.expected_recovery() - 0.4).abs() < 1e-12);
    assert!((m.conditional_recovery(JsValue::from(0.0)).unwrap() - 0.4).abs() < 1e-12);
    assert!((m.lgd() - 0.6).abs() < 1e-12);
    assert!(!m.is_stochastic());
    assert!(!m.model_name().is_empty());

    let mc = JsRecoverySpec::logistic_normal(
        JsValue::from(0.4),
        JsValue::from(0.4166666666666667),
        JsValue::from(0.3),
    )
    .expect("valid market-correlated spec")
    .build()
    .expect("valid market-correlated recovery");
    assert!(mc.is_stochastic());
    assert_eq!(mc.logit_scale(), 0.4166666666666667);
    // Independent 96-node Gauss-Hermite integration at zero market shock.
    assert!(
        (mc.conditional_recovery(JsValue::from(0.0)).unwrap() - 0.403_535_808_992_145_86).abs()
            < 1e-12
    );
    assert!(
        (mc.conditional_lgd(JsValue::from(0.0)).unwrap() - 0.596_464_191_007_854_1).abs() < 1e-12
    );
}

#[wasm_bindgen_test]
fn wasm_recovery_spec_constant_rejects_out_of_range_and_nan() {
    // RecoverySpec::constant rejects rates outside [0, 1] and non-finite
    // values at the Rust API boundary.
    assert!(
        JsRecoverySpec::constant(JsValue::from(1.5)).is_err(),
        "recovery rate above 1 must be rejected, not clamped"
    );
    assert!(
        JsRecoverySpec::constant(JsValue::from(-0.2)).is_err(),
        "negative recovery rate must be rejected, not clamped"
    );
    assert!(
        JsRecoverySpec::constant(JsValue::from(f64::NAN)).is_err(),
        "NaN recovery rate must be rejected"
    );
    // The valid endpoints must still be accepted.
    assert!(JsRecoverySpec::constant(JsValue::from(0.0)).is_ok());
    assert!(JsRecoverySpec::constant(JsValue::from(1.0)).is_ok());
}

#[wasm_bindgen_test]
fn wasm_recovery_spec_logistic_normal_validates_inputs() {
    // Mean recovery outside [0, 1] or non-finite must be rejected.
    assert!(
        JsRecoverySpec::logistic_normal(JsValue::from(1.5), JsValue::from(0.1), JsValue::from(0.3))
            .is_err()
    );
    assert!(
        JsRecoverySpec::logistic_normal(
            JsValue::from(f64::NAN),
            JsValue::from(0.1),
            JsValue::from(0.3)
        )
        .is_err()
    );
    // Non-finite vol / correlation must also be rejected.
    assert!(
        JsRecoverySpec::logistic_normal(
            JsValue::from(0.4),
            JsValue::from(f64::NAN),
            JsValue::from(0.3)
        )
        .is_err()
    );
    assert!(
        JsRecoverySpec::logistic_normal(
            JsValue::from(0.4),
            JsValue::from(0.1),
            JsValue::from(f64::INFINITY)
        )
        .is_err()
    );
    // A fully valid spec is still accepted.
    assert!(
        JsRecoverySpec::logistic_normal(
            JsValue::from(0.4),
            JsValue::from(0.25),
            JsValue::from(-0.4)
        )
        .is_ok()
    );
}

#[wasm_bindgen_test]
fn correlation_bounds_ordered() {
    let b = correlation_bounds(JsValue::from(0.05), JsValue::from(0.10)).expect("valid marginals");
    assert!(b.is_instance_of::<js_sys::Float64Array>());
    let bounds = js_sys::Float64Array::new(&b);
    assert_eq!(bounds.length(), 2);
    assert!(bounds.get_index(0) <= bounds.get_index(1));
}

#[wasm_bindgen_test]
fn joint_probabilities_match_each_outcome() {
    let j =
        JsCorrelatedBernoulli::new(JsValue::from(0.05), JsValue::from(0.10), JsValue::from(0.3))
            .expect("valid inputs")
            .get_joint();
    assert_eq!(j.len(), 4);
    // Independent Bernoulli contingency table for marginals 5%, 10% and
    // correlation 0.30, in outcome order 11, 10, 01, 00.
    for (probability, expected) in j.iter().zip([
        0.024_615_045_245_933_033,
        0.025_384_954_754_066_97,
        0.075_384_954_754_066_98,
        0.874_615_045_245_933,
    ]) {
        assert!((probability - expected).abs() < 1e-14);
    }
}
