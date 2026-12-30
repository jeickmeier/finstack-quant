//! Huber reference, numerical stability and uncertainty checks.

use finstack_quant_econ::{RobustFit, RobustSpec, predict_robust, robust};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: RobustSpec,
    x: Vec<f64>,
    y: Vec<f64>,
    holdout: Vec<f64>,
    coefficients: Vec<f64>,
    residuals: Vec<f64>,
    fitted: Vec<f64>,
    scale: f64,
    weights: Vec<f64>,
    prediction: Vec<f64>,
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
        "{actual} vs {expected}"
    );
}

fn compare(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

#[test]
fn matches_independent_mass_rlm_fits_and_predictions() {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/econ/robust.json")).unwrap();
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let fit = robust(&case.x, &case.y, &case.spec).unwrap();
        assert_eq!(fit.n_obs, case.y.len());
        assert_eq!(fit.intercept, case.spec.intercept);
        assert!(fit.uncertainty.is_none());
        assert!((1..=case.spec.max_iterations).contains(&fit.iterations));
        compare(&fit.coefficients, &case.coefficients);
        compare(&fit.fitted, &case.fitted);
        compare(&fit.residuals, &case.residuals);
        compare(&fit.weights, &case.weights);
        close(fit.scale, case.scale);

        let encoded = serde_json::to_vec(&fit).unwrap();
        let saved: RobustFit = serde_json::from_slice(&encoded).unwrap();
        let predictions = predict_robust(&saved, &case.holdout, &case.spec.names).unwrap();
        compare(&predictions, &case.prediction);
        assert!(predict_robust(&saved, &case.holdout, &["z".into(), "x".into()]).is_err());
    }
}
