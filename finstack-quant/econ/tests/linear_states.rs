//! State estimation checks keep masked placeholders out of the update and track correlated
//! noise through the transition.
//! Independent controls in reference/linear_states.md and its base R worksheet.
use finstack_quant_core::Error;
use finstack_quant_econ::{
    KalmanSpec, LinearStateSpec, RiccatiSpec, StateInitialization, linear_states, riccati,
};

fn level() -> LinearStateSpec {
    LinearStateSpec {
        system: KalmanSpec {
            initial_mean: vec![0.],
            initial_covariance: vec![1.],
            transition: vec![1.],
            state_offset: vec![0.],
            process_covariance: vec![0.25],
            observation: vec![1.],
            observation_offset: vec![0.],
            measurement_covariance: vec![3.],
            horizon: 1,
        },
        y: vec![4., 0.],
        observed: vec![true, false],
        initialization: StateInitialization::Explicit,
        cross: None,
        observation_path: None,
        regularization: 0.,
    }
}

fn near(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&got, &want) in actual.iter().zip(expected) {
        assert!((got - want).abs() <= 2e-11, "{got} vs {want}");
    }
}

#[test]
fn local_level_mask_does_not_condition_on_placeholders() {
    for cross in [None, Some(vec![0.])] {
        let fit = linear_states(&LinearStateSpec {
            cross,
            y: vec![4., -1e30],
            ..level()
        })
        .unwrap();
        assert_eq!(fit.likelihood_terms, 1);
        assert_eq!(fit.observed_per_date, [1, 0]);
        assert_eq!(fit.innovation_condition, [Some(1.), None]);
        near(&fit.gain[0], &[0.25]);
        assert!(fit.gain[1].is_empty());
        near(&fit.states.filtered_mean, &[1., 1.]);
        near(&fit.states.filtered_covariance, &[0.75, 1.]);
        near(&fit.states.predicted_covariance, &[1., 1.]);
        near(&fit.log_likelihood_by_date, &[-3.612085713764618, 0.]);
        near(&fit.states.forecast_covariance, &[4.25]);
    }
}

#[test]
fn correlated_measurement_updates_transition_and_smoother() {
    let mut request = level();
    request.cross = Some(vec![0.5]);
    request.y = vec![4., 0., -1., 2.];
    request.observed = vec![true, false, true, true];
    request.system.horizon = 2;
    let fit = linear_states(&request).unwrap();
    assert_eq!(fit.likelihood_terms, 3);
    let states = &fit.states;
    assert_eq!(states.states, 1);
    near(&states.predicted_mean, &[0., 1.5, 1.5, 0.5873015873015874]);
    near(
        &states.predicted_covariance,
        &[1., 0.6875, 0.9375, 0.6626984126984128],
    );
    near(
        &states.filtered_mean,
        &[1., 1.5, 0.9047619047619047, 0.8429035752979415],
    );
    near(
        &states.filtered_covariance,
        &[0.75, 0.6875, 0.7142857142857144, 0.5427952329360779],
    );
    near(
        &states.smoothed_mean,
        &[
            0.7562296858071507,
            1.2318526543878656,
            1.134344528710726,
            0.8429035752979415,
        ],
    );
    near(
        &states.smoothed_covariance,
        &[
            0.6078006500541712,
            0.5154387865655471,
            0.6175514626218851,
            0.5427952329360779,
        ],
    );
    near(&[states.log_likelihood], &[-7.850424696482281]);
    near(
        &states.forecast_mean,
        &[1.035752979414951, 1.035752979414951],
    );
    near(
        &states.forecast_covariance,
        &[3.543607800650054, 3.793607800650054],
    );
}

#[test]
fn time_varying_measurements_select_observed_submatrices_and_forecast_rows() {
    let mut spec = level();
    spec.system.observation = vec![1., 2.];
    spec.system.observation_offset = vec![0., 0.];
    spec.system.measurement_covariance = vec![3., 1., 1., 2.];
    spec.observation_path = Some(vec![1., 2., 3., 1., 0.5, -1., 2., 1.]);
    spec.y = vec![4., 2., 0., -1., 2., 0.];
    spec.observed = vec![true, true, false, true, true, false];
    let fit = linear_states(&spec).unwrap();
    assert_eq!(fit.observed_per_date, [2, 1, 1]);
    assert_eq!(fit.likelihood_terms, 4);
    near(
        &fit.states.filtered_mean,
        &[0.6666666666666667, 0.2903225806451613, 0.4952380952380954],
    );
    near(
        &fit.states.smoothed_mean,
        &[0.5269841269841269, 0.4222222222222222, 0.4952380952380954],
    );
    near(
        &fit.states.smoothed_covariance,
        &[0.285079365079365, 0.4355555555555556, 0.6628571428571428],
    );
    near(&[fit.states.log_likelihood], &[-9.294735235684184]);
    near(
        &fit.states.forecast_mean,
        &[0.9904761904761907, 0.4952380952380954],
    );
    near(
        &fit.states.forecast_covariance,
        &[
            6.651428571428571,
            2.825714285714286,
            2.825714285714286,
            2.912857142857143,
        ],
    );
    near(
        &fit.smoothed_signal,
        &[
            0.5269841269841269,
            1.053968253968254,
            1.266666666666667,
            0.4222222222222222,
            0.2476190476190477,
            -0.4952380952380954,
        ],
    );
    spec.observation_path = Some(vec![1.; 6]);
    assert!(matches!(linear_states(&spec), Err(Error::Validation(_))));
}

#[test]
fn stationary_and_large_variance_starts_count_the_first_density() {
    let mut spec = level();
    spec.initialization = StateInitialization::Stationary;
    assert!(matches!(linear_states(&spec), Err(Error::Validation(_))));
    spec.system.transition = vec![0.5];
    spec.system.state_offset = vec![1.];
    spec.system.process_covariance = vec![3.];
    let fit = linear_states(&spec).unwrap();
    near(&fit.initial_mean, &[2.]);
    near(&fit.initial_covariance, &[4.]);
    assert_eq!(fit.likelihood_terms, 1);
    spec.initialization = StateInitialization::LargeVariance { variance: 1e6 };
    let finite = linear_states(&spec).unwrap();
    near(&finite.initial_mean, &[0.]);
    near(&finite.initial_covariance, &[1e6]);
    assert_eq!(finite.likelihood_terms, 1);
}

#[test]
fn diffuse_level_integrates_the_initial_effect_and_preserves_missing_history() {
    let mut spec = LinearStateSpec {
        y: vec![0., 4., -1.],
        observed: vec![false, true, true],
        initialization: StateInitialization::Diffuse { states: vec![0] },
        ..level()
    };
    let fit = linear_states(&spec).unwrap();
    assert_eq!(fit.likelihood_terms, 1);
    assert_eq!(fit.diffuse_rank, [1, 0, 0]);
    near(&fit.predicted_diffuse, &[1., 1., 0.]);
    near(&fit.filtered_diffuse, &[1., 0., 0.]);
    near(&fit.states.predicted_covariance, &[0., 0.25, 3.25]);
    near(&fit.states.filtered_mean, &[0., 4., 1.4]);
    near(&fit.states.filtered_covariance, &[0., 3., 1.56]);
    near(&fit.states.smoothed_mean, &[1.6, 1.6, 1.4]);
    near(&fit.states.smoothed_covariance, &[1.81, 1.56, 1.56]);
    near(&fit.states.forecast_covariance, &[4.81]);
    near(&fit.log_likelihood_by_date, &[0., 0., -3.835229265078828]);
    near(&[fit.states.log_likelihood], &[-3.835229265078828]);
    spec.observed = vec![false; 3];
    assert!(matches!(linear_states(&spec), Err(Error::Validation(_))));
}

#[test]
fn exact_measurements_and_explicit_regularization_have_distinct_contracts() {
    let mut spec = level();
    spec.system.measurement_covariance = vec![0.];
    spec.system.process_covariance = vec![0.];
    spec.observed = vec![true, true];
    assert!(matches!(linear_states(&spec), Err(Error::Validation(_))));
    spec.regularization = 1.;
    let fit = linear_states(&spec).unwrap();
    near(&[fit.regularization], &[1.]);
    near(&fit.states.filtered_covariance, &[0.5, 0.3333333333333333]);
    spec.system.process_covariance = vec![0.25];
    spec.cross = Some(vec![0.1]);
    assert!(matches!(linear_states(&spec), Err(Error::Validation(_))));
    spec.cross = None;
    spec.observed.pop();
    assert!(matches!(linear_states(&spec), Err(Error::Validation(_))));
}

fn steady() -> RiccatiSpec {
    RiccatiSpec {
        system: level().system,
        cross: None,
        regularization: 0.,
        max_iterations: 100,
        tolerance: 1e-13,
    }
}
#[test]
fn riccati_matches_stabilizing_roots_with_and_without_correlation() {
    let mut spec = steady();
    let fit = riccati(&spec).unwrap();
    near(&fit.predicted_covariance, &[1.]);
    near(&fit.filtered_covariance, &[0.75]);
    near(&fit.gain, &[0.25]);
    near(&[fit.spectral_radius], &[0.75]);
    assert!(fit.residual <= 1e-13);
    spec.cross = Some(vec![0.5]);
    let correlated = riccati(&spec).unwrap();
    near(&correlated.predicted_covariance, &[0.4253905296791061]);
    near(&correlated.filtered_covariance, &[0.3725623627379128]);
    near(&correlated.gain, &[0.1241874542459709]);
    near(&correlated.prediction_gain, &[0.2701562118716424]);
    near(&[correlated.spectral_radius], &[0.7298437881283576]);
    assert!(correlated.residual <= 1e-13);
    spec.max_iterations = 1;
    assert!(matches!(riccati(&spec), Err(Error::Computation(_))));
}

#[test]
fn zero_residual_does_not_certify_an_unstable_riccati_solution() {
    let mut spec = steady();
    spec.system.transition = vec![1.1];
    spec.system.process_covariance = vec![0.];
    spec.system.initial_covariance = vec![0.];
    assert!(matches!(riccati(&spec), Err(Error::Computation(_))));
}

#[test]
fn two_diffuse_static_effects_match_gaussian_regression_and_rank_sequence() {
    let spec = LinearStateSpec {
        system: KalmanSpec {
            initial_mean: vec![0., 0.],
            initial_covariance: vec![0.; 4],
            transition: vec![1., 0., 0., 1.],
            state_offset: vec![0., 0.],
            process_covariance: vec![0.; 4],
            observation: vec![1., 0.],
            observation_offset: vec![0.],
            measurement_covariance: vec![1.],
            horizon: 1,
        },
        observation_path: Some(vec![1., 0., 1., 1., 1., 2., 1., 3.]),
        y: vec![4., 6., 7.],
        observed: vec![true; 3],
        initialization: StateInitialization::Diffuse { states: vec![0, 1] },
        cross: None,
        regularization: 0.,
    };
    let fit = linear_states(&spec).unwrap();
    assert_eq!(fit.diffuse_rank, [1, 0, 0]);
    assert_eq!(fit.likelihood_terms, 1);
    near(
        &fit.states.filtered_mean,
        &[4., 0., 4., 2., 4.166666666666669, 1.5],
    );
    near(
        &fit.states.smoothed_mean,
        &[
            4.166666666666669,
            1.5,
            4.166666666666669,
            1.5,
            4.166666666666669,
            1.5,
        ],
    );
    near(
        &fit.states.smoothed_covariance[..4],
        &[0.8333333333333334, -0.5, -0.5, 0.5],
    );
    near(&[fit.states.log_likelihood], &[-1.898151601152033]);
    near(&fit.states.forecast_mean, &[8.666666666666666]);
    near(&fit.states.forecast_covariance, &[3.333333333333333]);
}

#[test]
fn innovation_condition_uses_measurement_scales_and_excludes_missing_axes() {
    // Two sensors measure the same unit-variance state with independent
    // unit-variance noise. Their correlation is 1/2, so the eigenvalues
    // are 3/2 and 1/2 even when the second sensor reports in millionths.
    for (loading, noise) in [(1., 1.), (1e6, 1e12)] {
        let mut spec = level();
        spec.system.observation = vec![1., loading];
        spec.system.observation_offset = vec![0., 0.];
        spec.system.measurement_covariance = vec![1., 0., 0., noise];
        spec.y = vec![0.; 4];
        spec.observed = vec![true, true, false, true];
        let fit = linear_states(&spec).unwrap();
        near(&[fit.innovation_condition[0].unwrap()], &[3.]);
        assert_eq!(fit.innovation_condition[1], Some(1.));
    }
}

#[test]
fn redundant_exact_sensors_fail_before_explicit_diagonal_adjustment() {
    let mut spec = level();
    spec.observed = vec![true, true];
    spec.y = vec![2., 4.];
    spec.system.observation = vec![1., 1.];
    spec.system.observation_offset = vec![0., 0.];
    spec.system.measurement_covariance = vec![0.; 4];
    assert!(matches!(linear_states(&spec), Err(Error::Validation(_))));
    spec.regularization = 0.5;
    let fit = linear_states(&spec).unwrap();
    near(&fit.gain[0], &[0.4, 0.4]);
    near(&[fit.innovation_condition[0].unwrap()], &[5.]);
    near(&fit.states.filtered_mean, &[2.4]);
    near(&fit.states.filtered_covariance, &[0.2]);
}

#[test]
fn stationary_covariance_transports_a_single_shock_between_states() {
    let spec = LinearStateSpec {
        system: KalmanSpec {
            initial_mean: vec![0., 0.],
            initial_covariance: vec![0.; 4],
            transition: vec![0., 1., 0., 0.],
            state_offset: vec![1., 2.],
            process_covariance: vec![0., 0., 0., 1.],
            observation: vec![1., 0.],
            observation_offset: vec![10.],
            measurement_covariance: vec![0.],
            horizon: 2,
        },
        y: vec![0.],
        observed: vec![false],
        initialization: StateInitialization::Stationary,
        cross: None,
        observation_path: None,
        regularization: 0.,
    };
    let fit = linear_states(&spec).unwrap();
    assert_eq!(fit.likelihood_terms, 0);
    near(&fit.initial_mean, &[3., 2.]);
    near(&fit.initial_covariance, &[1., 0., 0., 1.]);
    near(&fit.smoothed_signal, &[13.]);
    near(&fit.states.forecast_mean, &[13., 13.]);
    near(&fit.states.forecast_covariance, &[1., 1.]);
}

#[test]
fn riccati_does_not_lose_a_small_unconverged_state() {
    let mut spec = steady();
    spec.system.initial_mean = vec![0., 0.];
    spec.system.initial_covariance = vec![1e18, 0., 0., 0.];
    spec.system.transition = vec![0., 0., 0., 1.];
    spec.system.state_offset = vec![0., 0.];
    spec.system.process_covariance = vec![1e18, 0., 0., 0.25];
    spec.system.observation = vec![0., 1.];
    let fit = riccati(&spec).unwrap();
    near(&fit.predicted_covariance, &[1e18, 0., 0., 1.]);
    near(&fit.gain, &[0., 0.25]);
}
