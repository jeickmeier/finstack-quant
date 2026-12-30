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
    let suite = load_suite_from_str::<Case>(include_str!("../golden/kalman.json")).unwrap();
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

fn level() -> KalmanSpec {
    KalmanSpec {
        initial_mean: vec![0.0],
        initial_covariance: vec![1.0],
        transition: vec![1.0],
        state_offset: vec![0.0],
        process_covariance: vec![0.25],
        observation: vec![1.0],
        observation_offset: vec![0.0],
        measurement_covariance: vec![3.0],
        horizon: 2,
    }
}

#[test]
fn releases_reconcile_without_using_future_measurements() {
    // The old observation has gain 1/4. Revising it by -1.2 moves
    // the next mean by -0.3. Its variance is 3/4 + 1/4 = 1.
    let mut spec = level();
    let original = kalman(&[Some(0.), None], &spec).unwrap();
    let revised = kalman(&[Some(-1.2), None], &spec).unwrap();
    close(&original.filtered_mean, &[0., 0.]);
    close(&revised.filtered_mean, &[-0.3, -0.3]);
    close(&revised.filtered_covariance, &[0.75, 1.]);

    // A separate survey with noise variance 1.5 has gain 0.4.
    // Its surprise +2 contributes +0.8. Keep output unreleased.
    spec.observation = vec![1., 1.];
    spec.observation_offset = vec![0., 0.];
    spec.measurement_covariance = vec![3., 0., 0., 1.5];
    let updated = kalman(&[Some(-1.2), None, None, Some(1.7)], &spec).unwrap();
    close(&updated.filtered_mean, &[-0.3, 0.5]);
    close(&updated.filtered_covariance, &[0.75, 0.6]);

    // Changing the drift by 1/16 adds (1 - gain)/16 to the second
    // filtered mean and another 1/16 to the next forecast.
    let mut shifted = spec.clone();
    shifted.state_offset[0] = 1. / 16.;
    let refit = kalman(&[Some(-1.2), None, None, Some(1.7)], &shifted).unwrap();
    close(&[refit.forecast_mean[0] - updated.forecast_mean[0]], &[0.1]);
    close(
        &[refit.forecast_mean[0] - original.forecast_mean[0]],
        &[0.6],
    );
    let late = kalman(&[Some(-1.2), None, None, Some(1.7), Some(9.), None], &spec).unwrap();
    close(&late.filtered_mean[..2], &updated.filtered_mean);
    close(&late.filtered_covariance[..2], &updated.filtered_covariance);
    assert!(late.smoothed_mean[1] > updated.smoothed_mean[1]);
}

fn trend() -> KalmanSpec {
    KalmanSpec {
        initial_mean: vec![1.0, 2.0],
        initial_covariance: vec![2.0, 0.0, 0.0, 1.0],
        transition: vec![1.0, 1.0, 0.0, 1.0],
        state_offset: vec![-1.0, 0.5],
        process_covariance: vec![0.5, 0.0, 0.0, 0.0],
        observation: vec![1.0, 0.0, 1.0, 1.0],
        observation_offset: vec![1.0, -1.0],
        measurement_covariance: vec![2.0, 1.0, 1.0, 3.0],
        horizon: 1,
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

#[test]
fn missing_middle_date_matches_joint_gaussian_conditioning() {
    let fit = kalman(&[Some(4.0), None, Some(-2.0)], &level()).unwrap();
    assert_eq!(
        (fit.periods, fit.states, fit.series, fit.observed),
        (3, 1, 1, 2)
    );
    close(&fit.predicted_mean, &[0.0, 1.0, 1.0]);
    close(&fit.predicted_covariance, &[1.0, 1.0, 1.25]);
    close(&fit.filtered_mean, &[1.0, 1.0, 0.11764705882352941]);
    close(&fit.filtered_covariance, &[0.75, 1.0, 0.8823529411764706]);

    // The two observed levels jointly have covariance [[4,1],[1,4.5]].
    // Its determinant is 17 and its inverse times y is [20,-12] / 17.
    // Cross covariances of the three states with y are [1, 1 + t/4].
    close(
        &fit.smoothed_mean,
        &[
            0.47058823529411764,
            0.29411764705882354,
            0.11764705882352941,
        ],
    );
    close(
        &fit.smoothed_covariance,
        &[0.6176470588235294, 0.7647058823529411, 0.8823529411764706],
    );
    let log_density = -6.3133072678492175;
    close(&[fit.log_likelihood], &[log_density]);
    close(&fit.forecast_mean, &[0.11764705882352941; 2]);
    close(
        &fit.forecast_covariance,
        &[4.132352941176471, 4.382352941176471],
    );
}

#[test]
fn correlated_measurements_and_affine_trend_obey_row_major_order() {
    let fit = kalman(&[Some(5.0), Some(6.0)], &trend()).unwrap();
    // The joint observation covariance is [[4,3],[3,6]] and the two
    // innovations are 3 and 4. Solve the two simultaneous equations by hand.
    close(&fit.filtered_mean, &[2.7333333333333334, 2.466666666666667]);
    close(
        &fit.filtered_covariance,
        &[
            0.9333333333333333,
            -0.13333333333333333,
            -0.13333333333333333,
            0.7333333333333333,
        ],
    );
    close(&fit.forecast_mean, &[5.2, 6.166666666666667]);
    close(
        &fit.forecast_covariance,
        &[3.9, 3.5, 3.5, 6.833333333333333],
    );
    assert_eq!(fit.smoothed_mean, fit.filtered_mean);
    assert_eq!(fit.smoothed_covariance, fit.filtered_covariance);
}

#[test]
fn partial_observation_is_equivalent_to_selecting_the_marginal_model() {
    let mut spec = trend();
    let fit = kalman(&[None, Some(4.0), None, Some(6.0)], &spec).unwrap();
    spec.observation = vec![1.0, 1.0];
    spec.observation_offset = vec![-1.0];
    spec.measurement_covariance = vec![3.0];
    let marginal = kalman(&[Some(4.0), Some(6.0)], &spec).unwrap();
    assert_eq!(fit.observed, 2);
    // Jointly condition the initial state on the two observed cells.
    // Their covariance is [[6,4],[4,9.5]], residuals [2,2.5] and cross
    // covariances with the initial state [[2,2],[1,2]].
    close(
        &fit.smoothed_mean[..2],
        &[1.7804878048780488, 2.5609756097560976],
    );
    close(
        &fit.smoothed_covariance[..4],
        &[
            1.2682926829268293,
            -0.4634146341463415,
            -0.4634146341463415,
            0.573170731707317,
        ],
    );
    close(&fit.filtered_mean, &marginal.filtered_mean);
    close(&fit.smoothed_mean, &marginal.smoothed_mean);
    close(&fit.smoothed_covariance, &marginal.smoothed_covariance);
    close(&[fit.log_likelihood], &[marginal.log_likelihood]);
}

#[test]
fn different_measurement_units_preserve_state_and_density_with_pivoting() {
    // Three sensors share the same state. Their errors are independent
    // with variances 1, 1 and 10 before changing units. The third sensor
    // gives more independent information after standardization than the second.
    let spec = KalmanSpec {
        observation: vec![1e60, 1.0, 1e-60],
        observation_offset: vec![0.0; 3],
        measurement_covariance: vec![1e120, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1e-119],
        horizon: 0,
        ..level()
    };
    let fit = kalman(&[Some(3e60), Some(5.0), Some(1e-59)], &spec).unwrap();
    // Summing the four precisions gives 3.1. Unit multipliers have product 1.
    close(&fit.filtered_mean, &[2.903225806451613]);
    close(&fit.filtered_covariance, &[0.3225806451612903]);
    let log_density = -13.409293072824333;
    close(&[fit.log_likelihood], &[log_density]);
}

fn assert_singular(y: &[Option<f64>], spec: &KalmanSpec) {
    let error = kalman(y, spec).unwrap_err();
    assert!(error.to_string().contains("singular"), "{error}");
}

#[test]
fn duplicated_exact_readings_have_no_nonsingular_joint_density() {
    let spec = KalmanSpec {
        initial_covariance: vec![2.0],
        observation: vec![1.0, 1.0],
        observation_offset: vec![0.0; 2],
        measurement_covariance: vec![0.0; 4],
        ..level()
    };
    assert_singular(&[Some(3.0), Some(3.0)], &spec);
}

#[test]
fn exact_observations_leave_no_density_for_a_repeat_even_after_gaps() {
    for prior in [1., 2., 1e-40, 1e40] {
        let spec = KalmanSpec {
            initial_covariance: vec![prior],
            measurement_covariance: vec![0.],
            process_covariance: vec![0.],
            ..level()
        };
        let fit = kalman(&[Some(1.), None], &spec).unwrap();
        assert_eq!(fit.filtered_covariance, [0., 0.]);
        assert_eq!(fit.forecast_covariance, [0., 0.]);
        for repeated in [1., 2.] {
            assert_singular(&[Some(1.), None, Some(repeated)], &spec);
        }
    }
}

#[test]
fn exact_linear_combination_survives_partial_measurement_and_transition() {
    let mut spec = KalmanSpec {
        initial_mean: vec![0., 0.],
        initial_covariance: vec![2., 0., 0., 3.],
        observation: vec![1., 2., 0., 1.],
        measurement_covariance: vec![0., 0., 0., 0.5],
        observation_offset: vec![0., 0.],
        transition: vec![1., 0., 0., 1.],
        process_covariance: vec![0.; 4],
        state_offset: vec![0., 0.],
        horizon: 1,
    };
    // x1 + 2 x2 is known, while x2 retains positive variance. Conditioning
    // on a noisy reading of x2 does not release the known combination.
    let fit = kalman(&[Some(1.), None, None, Some(0.)], &spec).unwrap();
    close(
        &fit.filtered_covariance[..4],
        &[
            1.7142857142857142,
            -0.8571428571428571,
            -0.8571428571428571,
            0.42857142857142855,
        ],
    );
    // With x1 + 2 x2 fixed, the additional noisy x2 observation leaves
    // Var(x2) = 3/13, Cov(x1,x2) = −6/13 and Var(x1) = 12/13.
    close(
        &fit.filtered_covariance[4..],
        &[
            0.9230769230769231,
            -0.46153846153846156,
            -0.46153846153846156,
            0.23076923076923078,
        ],
    );
    assert_eq!(fit.forecast_covariance[0], 0.);
    assert!(fit.forecast_covariance[3] > 0.5);
    assert_singular(&[Some(1.), None, None, Some(0.), Some(1.), None], &spec);
    // Observing an exact level alongside a noisy sum still fixes that
    // level, even though the innovation covariance mixes both sensors.
    spec.observation = vec![1., 0., 1., 1.];
    let fit = kalman(&[Some(1.), Some(0.)], &spec).unwrap();
    assert_eq!(&fit.filtered_covariance[..3], &[0.; 3]);
    assert_singular(&[Some(1.), Some(0.), Some(1.), None], &spec);
    spec.observation = vec![1., 0., 0., 1.];
    // The two errors coincide, so their difference is an exact reading.
    spec.measurement_covariance = vec![0.5; 4];
    let fit = kalman(&[Some(1.), Some(0.)], &spec).unwrap();
    close(&fit.filtered_covariance, &[0.35294117647058826; 4]);
    assert_singular(&[Some(1.), Some(0.), Some(1.), Some(0.)], &spec);
}

#[test]
fn tiny_independent_noise_still_gives_a_density() {
    let mut spec = KalmanSpec {
        initial_covariance: vec![2.],
        process_covariance: vec![0.],
        measurement_covariance: vec![1e-40],
        ..level()
    };
    let fit = kalman(&[Some(1.), Some(1.)], &spec).unwrap();
    assert!((fit.filtered_covariance[0] - 1e-40).abs() <= 2e-52);
    assert!((fit.filtered_covariance[1] - 5e-41).abs() <= 1.5e-52);
    let expected = 43.27067761291162;
    close(&[fit.log_likelihood], &[expected]);
    spec.measurement_covariance[0] = 0.;
    spec.process_covariance[0] = 1e-40;
    let fit = kalman(&[Some(0.), Some(0.)], &spec).unwrap();
    assert!((fit.predicted_covariance[1] - 1e-40).abs() <= 2e-52);
}

#[test]
fn all_missing_and_trailing_gaps_keep_the_time_axis() {
    let fit = kalman(&[None, None, None], &level()).unwrap();
    assert_eq!(fit.observed, 0);
    assert_eq!(fit.log_likelihood, 0.0);
    close(&fit.smoothed_covariance, &[1.0, 1.25, 1.5]);
    close(&fit.forecast_covariance, &[4.75, 5.0]);
    let fit = kalman(&[Some(4.0), None], &level()).unwrap();
    close(&fit.smoothed_mean, &[1.0, 1.0]);
    close(&fit.smoothed_covariance, &[0.75, 1.0]);
    close(&fit.forecast_covariance, &[4.25, 4.5]);
}

#[test]
fn smoothing_supports_a_deterministic_state_and_preserves_zero_variance() {
    // The second coordinate is a known constant. Only the first carries
    // posterior uncertainty and the future observation updates it exactly.
    let spec = KalmanSpec {
        initial_mean: vec![0.0, 2.0],
        initial_covariance: vec![1.0, 0.0, 0.0, 0.0],
        transition: vec![1.0, 0.0, 0.0, 1.0],
        state_offset: vec![0.0, 0.0],
        process_covariance: vec![0.0; 4],
        observation: vec![1.0, 1.0],
        measurement_covariance: vec![0.0],
        horizon: 0,
        ..level()
    };
    let fit = kalman(&[None, Some(5.0)], &spec).unwrap();
    close(&fit.smoothed_mean, &[3.0, 2.0, 3.0, 2.0]);
    close(&fit.smoothed_covariance, &[0.0; 8]);
    assert!(fit.forecast_mean.is_empty() && fit.forecast_covariance.is_empty());
    assert!(kalman(&[Some(5.0), Some(5.0)], &spec).is_err());
}

#[test]
fn invalid_inputs_and_unrepresentable_results_fail_before_returning_a_fit() {
    assert!(kalman(&[], &level()).is_err());
    assert!(kalman(&[None], &trend()).is_err());
    assert!(kalman(&[Some(f64::NAN)], &level()).is_err());
    let mut spec = level();
    spec.horizon = usize::MAX;
    assert!(kalman(&[None], &spec).is_err());
    spec.horizon = 0;
    spec.transition[0] = f64::MAX;
    assert!(kalman(&[None, None], &spec).is_err());
    spec.state_offset.clear();
    assert!(kalman(&[None], &spec).is_err());
    let mut spec = trend();
    spec.measurement_covariance = vec![2.0, 3.0, 3.0, 2.0];
    assert!(kalman(&[None, None], &spec).is_err());
    spec.measurement_covariance = vec![2.0, 1.0, 0.0, 2.0];
    assert!(kalman(&[None, None], &spec).is_err());
    // The upper binary64 neighbor of √2 violates the exact covariance
    // bound for variances 1 and 2, even if its rounded correlation is 1.
    // Only calculated moments may reconcile roundoff.
    let upper = f64::from_bits(0x3ff6_a09e_667f_3bcd);
    spec.measurement_covariance = vec![1.0, upper, upper, 2.0];
    assert!(kalman(&[None, None], &spec).is_err());
}

#[test]
fn kalman_wire_format_preserves_date_blocks_and_refuses_unknown_keys() {
    let mut value = serde_json::to_value(trend()).unwrap();
    value["unknown"] = true.into();
    assert!(serde_json::from_value::<KalmanSpec>(value).is_err());
    let fit = kalman(&[None, None], &level()).unwrap();
    let restored: KalmanFit = serde_json::from_value(serde_json::to_value(&fit).unwrap()).unwrap();
    assert_eq!(fit, restored);
}
