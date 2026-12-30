//! Quantile fit and prediction against independent LP solutions and hand examples.

use finstack_quant_econ::{QuantileFit, QuantileSpec, predict_quantile, quantile};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: QuantileSpec,
    x: Vec<f64>,
    y: Vec<f64>,
    holdout: Vec<f64>,
    coefficients: Vec<Vec<f64>>,
    fitted: Vec<Vec<f64>>,
    objectives: Vec<f64>,
    predictions: Vec<Vec<f64>>,
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
        "{actual} vs {expected}"
    );
}

fn compare(actual: &[Vec<f64>], expected: &[Vec<f64>]) {
    assert_eq!(actual.len(), expected.len());
    for (row, reference) in actual.iter().zip(expected) {
        assert_eq!(row.len(), reference.len());
        for (&a, &b) in row.iter().zip(reference) {
            close(a, b);
        }
    }
}

#[test]
fn unique_fits_objectives_and_holdout_predictions_match_r_quantreg() {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/econ/quantile.json")).unwrap();
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let fit = quantile(&case.x, &case.y, &case.spec).unwrap();
        compare(&fit.coefficients, &case.coefficients);
        compare(&fit.fitted, &case.fitted);
        assert_eq!(fit.quantiles, case.spec.quantiles);
        assert_eq!(fit.n_obs, case.y.len());
        assert!(fit.uncertainty.is_none());
        for (j, &expected) in case.objectives.iter().enumerate() {
            close(fit.objectives[j], expected);
            assert!(fit.feasibility[j] <= 1e-8);
            assert!(fit.duality_gaps[j] < 1e-8 * (1.0 + expected));
            for (i, &y) in case.y.iter().enumerate() {
                close(fit.residuals[j][i] + fit.fitted[j][i], y);
            }
        }
        let saved: QuantileFit =
            serde_json::from_slice(&serde_json::to_vec(&fit).unwrap()).unwrap();
        let forecast = predict_quantile(&saved, &case.holdout, &case.spec.names).unwrap();
        compare(&forecast.predictions, &case.predictions);
        if case.spec.intercept {
            assert_eq!(fit.crossings, 1);
            assert_eq!(forecast.crossings, 2);
        }
        assert!(predict_quantile(&fit, &case.holdout, &["z".into(), "x".into()]).is_err());
    }
}
