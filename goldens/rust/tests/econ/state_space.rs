//! Kalman filtering and smoothing checks against joint Gaussian conditioning. Missing dates
//! retain their position and exact measurements can remove uncertainty in a state
//! direction.

use finstack_quant_econ::{KalmanFit, KalmanSpec, kalman};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    y: Vec<Option<f64>>,
    spec: KalmanSpec,
    expected: KalmanFit,
}

#[test]
fn ragged_multivariate_system_matches_r_joint_distribution() {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/econ/kalman.json")).unwrap();
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let actual = kalman(&case.y, &case.spec).unwrap();
        let expected = case.expected;
        assert_eq!(actual.periods, expected.periods);
        assert_eq!(actual.states, expected.states);
        assert_eq!(actual.series, expected.series);
        assert_eq!(actual.observed, expected.observed);
        close(&[actual.log_likelihood], &[expected.log_likelihood]);
        close(&actual.predicted_mean, &expected.predicted_mean);
        close(&actual.predicted_covariance, &expected.predicted_covariance);
        close(&actual.filtered_mean, &expected.filtered_mean);
        close(&actual.filtered_covariance, &expected.filtered_covariance);
        close(&actual.smoothed_mean, &expected.smoothed_mean);
        close(&actual.smoothed_covariance, &expected.smoothed_covariance);
        close(&actual.forecast_mean, &expected.forecast_mean);
        close(&actual.forecast_covariance, &expected.forecast_covariance);
    }
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&got, &want) in actual.iter().zip(expected) {
        assert!(
            (got - want).abs() <= 1e-12 * (1.0 + want.abs()),
            "{got} vs {want}"
        );
    }
}
