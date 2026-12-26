use super::*;
use crate::correlation::error::Error;

#[test]
fn invalid_recovery_inputs_fail_every_construction_path() {
    for (mean, vol, corr) in [
        (-0.1, 0.2, 0.4),
        (1.1, 0.2, 0.4),
        (0.4, -0.1, 0.4),
        (0.4, 0.6, 0.4),
        (0.4, 0.2, -1.1),
        (0.4, 0.2, 1.1),
    ] {
        assert!(CorrelatedRecovery::new(mean, vol, corr).is_err());
        assert!(RecoverySpec::market_correlated(mean, vol, corr).is_err());
        let spec = RecoverySpec::MarketCorrelated {
            mean_recovery: mean,
            recovery_volatility: vol,
            factor_correlation: corr,
        };
        assert!(spec.build().is_err());
        let wire = serde_json::to_value(spec).expect("wire");
        assert!(serde_json::from_value::<RecoverySpec>(wire).is_err());
    }
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(CorrelatedRecovery::new(bad, 0.2, 0.4).is_err());
        assert!(CorrelatedRecovery::new(0.4, bad, 0.4).is_err());
        assert!(CorrelatedRecovery::new(0.4, 0.2, bad).is_err());
    }
    for corr in [-1.0, 1.0] {
        let model = CorrelatedRecovery::new(0.4, 0.5, corr).expect("boundary inputs");
        // Independent composite Gauss-Legendre logistic-normal integration.
        assert!((model.expected_recovery() - 0.44034219193628366).abs() < 1e-10);
        assert_eq!(model.conditional_recovery(0.0).unwrap(), 0.4);
    }
}

#[test]
fn building_preserves_every_accepted_recovery_location() {
    for mean in [0.0, 0.01, 0.03, 0.40, 0.98, 1.0] {
        let spec = RecoverySpec::market_correlated(mean, 0.0, 0.4).expect("valid recovery");
        let model = spec.build().expect("valid recovery model");
        assert!((model.conditional_recovery(0.0).expect("conditional mean") - mean).abs() < 1e-12);
        assert!((model.expected_recovery() - mean).abs() < 1e-12);
    }
}

#[test]
fn test_recovery_spec_default() {
    let spec = RecoverySpec::default();
    assert!(matches!(spec, RecoverySpec::Constant { rate } if (rate - 0.40).abs() < 1e-10));
}

#[test]
fn test_recovery_spec_builders() {
    let constant = RecoverySpec::constant(0.35).expect("valid recovery rate");
    assert!((constant.build().expect("model").expected_recovery() - 0.35).abs() < 1e-10);

    let correlated =
        RecoverySpec::market_correlated(0.40, 0.25, 0.40).expect("valid recovery inputs");
    assert!((correlated.build().expect("model").expected_recovery() - 0.40).abs() < 0.05);

    let market_std = RecoverySpec::market_standard_stochastic().expect("valid model inputs");
    assert!((market_std.build().expect("model").expected_recovery() - 0.40).abs() < 0.05);
}

#[test]
fn test_recovery_spec_clamping() {
    // Recovery rates are caller input, so out-of-range values are rejected
    // rather than silently clamped.
    let high = RecoverySpec::constant(1.5);
    assert!(matches!(high, Err(Error::InvalidRecoveryInput { .. })));

    let low = RecoverySpec::constant(-0.1);
    assert!(matches!(low, Err(Error::InvalidRecoveryInput { .. })));
}

#[test]
fn test_recovery_spec_build() {
    // Offline logistic-normal integrals, 192 panels of order 24.
    let specs = [
        (RecoverySpec::constant(0.40).unwrap(), 0.4, 0.4),
        (
            RecoverySpec::market_correlated(0.40, 0.25, 0.40).unwrap(),
            0.4179341099624816,
            0.41579596812139974,
        ),
    ];
    for (spec, expected, conditional) in specs {
        let model = spec.build().expect("valid recovery model");
        assert!((model.expected_recovery() - expected).abs() < 1e-10);
        assert!((model.conditional_recovery(0.0).unwrap() - conditional).abs() < 1e-10);
        assert!(!model.model_name().is_empty());
    }
}

#[test]
fn test_recovery_spec_rejects_beta_variant() {
    // schema-rejection-test
    let err = serde_json::from_str::<RecoverySpec>(r#"{"type":"Beta","mean":0.4,"std_dev":0.15}"#)
        .expect_err("Beta recovery should not deserialize");

    assert!(err.to_string().contains("unknown variant"));
}

#[test]
fn test_recovery_spec_rejects_frye_variant() {
    // schema-rejection-test
    let err = serde_json::from_str::<RecoverySpec>(
        r#"{"type":"Frye","base_lgd":0.6,"lgd_sensitivity":1.5}"#,
    )
    .expect_err("Frye recovery should not deserialize");

    assert!(err.to_string().contains("unknown variant"));
}

#[test]
fn conditional_recovery_curve_evaluates_each_factor_in_order() {
    let constant = RecoverySpec::constant(0.4).unwrap().build().unwrap();
    assert_eq!(
        constant
            .conditional_recovery_curve(&[-2.0, 0.0, 2.0])
            .unwrap(),
        vec![0.4, 0.4, 0.4]
    );
    assert!(constant.conditional_recovery_curve(&[f64::NAN]).is_err());
}

#[test]
fn constant_recovery_ignores_the_market_factor() {
    let model = RecoverySpec::constant(0.40).unwrap().build().unwrap();
    assert_eq!(model.model_name(), "Constant Recovery");
    assert_eq!(model.expected_recovery(), 0.40);
    assert!((model.lgd() - 0.60).abs() < 1e-10);
    assert!(!model.is_stochastic());
    assert_eq!(model.recovery_volatility(), 0.0);
    for z in [-3.0, -1.0, 0.0, 1.0, 3.0] {
        assert_eq!(model.conditional_recovery(z).expect("finite factor"), 0.40);
    }
}

#[test]
fn invalid_constant_recovery_is_rejected() {
    for rate in [-0.1, 1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(RecoverySpec::constant(rate).is_err());
        assert!(RecoverySpec::Constant { rate }.build().is_err());
    }
}
