//! Independent logistic regression references and held-out event scoring.

use finstack_quant_econ::{LogitFit, LogitSpec, logit, predict_logit};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: LogitSpec,
    x: Vec<f64>,
    y: Vec<f64>,
    holdout: Vec<f64>,
    coefficients: Vec<f64>,
    std_errors: Option<Vec<f64>>,
    probabilities: Vec<f64>,
    prediction: Vec<f64>,
    log_likelihood: f64,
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
fn likelihood_inference_and_reloaded_predictions_match_r_glm_and_nlm() {
    let suite = load_suite_from_str::<Case>(include_str!("../../../data/econ/logit.json")).unwrap();
    assert_eq!(suite.cases.len(), 4);
    for case in suite.cases {
        let fit = logit(&case.x, &case.y, &case.spec).unwrap();
        assert_eq!(fit.n_obs, case.y.len());
        assert_eq!(fit.intercept, case.spec.intercept);
        assert_eq!(fit.ridge, case.spec.ridge);
        if fit.intercept {
            assert_eq!(fit.names, ["intercept", "x", "z"]);
        } else {
            assert_eq!(fit.names, ["x", "z"]);
        }
        compare(&fit.coefficients, &case.coefficients);
        compare(&fit.probabilities, &case.probabilities);
        close(fit.log_likelihood, case.log_likelihood);
        if let Some(expected) = case.std_errors {
            compare(fit.std_errors.as_ref().unwrap(), &expected);
        } else {
            assert!(fit.std_errors.is_none());
        }

        let encoded = serde_json::to_vec(&fit).unwrap();
        let saved: LogitFit = serde_json::from_slice(&encoded).unwrap();
        let forecast = predict_logit(&saved, &case.holdout, &case.spec.names).unwrap();
        compare(&forecast, &case.prediction);
        assert!(predict_logit(&saved, &case.holdout, &["z".into(), "x".into()]).is_err());
    }
}
