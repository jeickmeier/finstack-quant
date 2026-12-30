//! Local level tests distinguish a specified initial state distribution from diffuse
//! treatment of the unknown mean.
//! Independent Gaussian likelihood controls documented in reference/components.md.

use finstack_quant_econ::{
    ComponentData, ComponentMatrix, ComponentModel, ComponentParameter, ComponentTarget,
    ComponentsSpec, KalmanSpec, LinearStateSpec, StateInitialization, components,
};

const Y: [f64; 14] = [
    0.1, 1.4, -0.2, 2.8, 1.9, 3.2, 4.3, 2.6, 4.1, 4.4, 6.3, 4.2, 5.9, 6.7,
];

fn level() -> ComponentData {
    ComponentData {
        y: Y.map(Some).to_vec(),
        initial_mean: vec![0.],
        initial_covariance: vec![1.],
        measurement_variance: 1.,
        process_variance: vec![0.5],
        horizon: 2,
        initialization: None,
    }
}

fn two_states(y: Vec<Option<f64>>) -> ComponentData {
    ComponentData {
        y,
        initial_mean: vec![0., 0.],
        initial_covariance: vec![1., 0., 0., 1.],
        measurement_variance: 0.5,
        process_variance: vec![0.3, 0.1],
        horizon: 2,
        initialization: None,
    }
}

fn target(matrix: ComponentMatrix, index: usize, scale: f64) -> ComponentTarget {
    ComponentTarget {
        matrix,
        index,
        scale,
        offset: 0.,
    }
}

fn scale(targets: Vec<ComponentTarget>) -> ComponentParameter {
    ComponentParameter {
        name: "scale".into(),
        start: 1.,
        lower: Some(0.),
        upper: None,
        targets,
    }
}

fn close(values: &[f64], expected: &[f64]) {
    assert_eq!(values.len(), expected.len());
    for (value, reference) in values.iter().zip(expected) {
        assert!((value - reference).abs() <= 2e-5, "{value} vs {reference}");
    }
}

fn likelihood(value: f64, reference: f64) {
    assert!((value - reference).abs() <= 1e-7, "{value} vs {reference}");
}

#[test]
fn local_level_matches_dense_joint_likelihood() {
    let fit = components(&ComponentsSpec {
        model: ComponentModel::Level { data: level() },
        parameters: vec![],
    })
    .unwrap();
    assert_eq!(fit.state_names, ["level"]);
    assert_eq!(
        fit.parameter_names,
        ["measurement_variance", "level_variance"]
    );
    assert_eq!(fit.likelihood_terms, 14);
    assert!(fit.max_projected_score <= 1e-5);
    assert!(fit.at_bound.is_empty());
    close(&fit.estimates, &[0.7253889199174879, 0.7808292893142973]);
    likelihood(fit.log_likelihood, -24.23050497795593);
    close(
        &fit.fit.states.forecast_mean,
        &[6.238133610774146, 6.238133610774146],
    );
    close(
        &fit.fit.states.forecast_covariance,
        &[1.963641113624012, 2.74447040293831],
    );
}

#[test]
fn diffuse_constant_level_integrates_unknown_mean() {
    let data = ComponentData {
        process_variance: vec![0.],
        initialization: Some(StateInitialization::Diffuse { states: vec![0] }),
        ..level()
    };
    let fit = components(&ComponentsSpec {
        model: ComponentModel::Level { data },
        parameters: vec![],
    })
    .unwrap();
    assert_eq!(fit.likelihood_terms, 13);
    assert_eq!(fit.parameter_names, ["measurement_variance"]);
    close(&fit.estimates, &[4.586868131868132]);
    likelihood(fit.log_likelihood, -29.66651313178384);
}

#[test]
fn trend_advances_through_two_unobserved_dates() {
    let y = vec![
        Some(1.96),
        Some(1.96),
        Some(1.25),
        Some(0.16),
        Some(2.20),
        Some(1.96),
        None,
        Some(4.03),
        Some(4.80),
        Some(5.25),
        Some(7.46),
        Some(7.14),
        Some(8.96),
        Some(9.58),
        Some(12.18),
        Some(14.07),
        Some(16.23),
        None,
        Some(14.36),
        Some(14.63),
        Some(15.92),
        Some(16.55),
        Some(16.46),
        Some(17.89),
        Some(18.57),
        Some(17.91),
        Some(18.53),
        Some(18.66),
        Some(19.00),
        Some(20.83),
        Some(20.74),
        Some(22.05),
        Some(20.37),
        Some(20.15),
        Some(19.60),
        Some(20.83),
        Some(20.06),
        Some(22.26),
        Some(21.00),
        Some(21.99),
    ];
    let fit = components(&ComponentsSpec {
        model: ComponentModel::Trend {
            data: two_states(y),
        },
        parameters: vec![],
    })
    .unwrap();
    assert_eq!(fit.state_names, ["level", "slope"]);
    assert_eq!(fit.likelihood_terms, 38);
    close(
        &fit.estimates,
        &[
            0.250522061250306,
            0.7854952247079545,
            0.008_420_426_186_743_03,
        ],
    );
    likelihood(fit.log_likelihood, -61.72123763335159);
    close(
        &fit.fit.states.forecast_mean,
        &[22.24417660648097, 22.57950414011082],
    );
    close(
        &fit.fit.states.forecast_covariance,
        &[1.367693603235239, 2.464056364018916],
    );
}

#[test]
fn drifting_loadings_include_the_future_design() {
    let y = [
        -0.53, -1.25, -1.17, -2.37, 1.13, -0.10, -0.50, -3.58, -2.24, -3.06, -1.10, -2.4, -0.69,
        -3.4, -0.82, -1.60, 1.17, 1.53, 1.23, 0.34, -0.09, -1.46, -0.26, 0.58, 1.91, 0.24, 0.32,
        -1.91, 1.85, 1.94, 3.29, 0.80, 0.75, -2.66, 3.25, 1.64, 3.60, -1.83, 0., -4.57,
    ];
    let x = [1., -1., 0., -2., 2., 1.]
        .repeat(7)
        .into_iter()
        .map(|v| vec![1., v])
        .collect();
    let fit = components(&ComponentsSpec {
        model: ComponentModel::Drifting {
            data: two_states(y.map(Some).to_vec()),
            names: vec!["constant".into(), "exposure".into()],
            x,
        },
        parameters: vec![],
    })
    .unwrap();
    assert_eq!(
        fit.parameter_names,
        [
            "measurement_variance",
            "constant_variance",
            "exposure_variance"
        ]
    );
    close(
        &fit.estimates,
        &[0.2216116269129987, 0.4347850005456921, 0.05021502437605514],
    );
    likelihood(fit.log_likelihood, -61.37391993199265);
    close(
        &fit.fit.states.forecast_mean,
        &[4.152174643327397, 1.998281014805914],
    );
    close(
        &fit.fit.states.forecast_covariance,
        &[2.351173157794442, 2.030058247033875],
    );
}

fn custom() -> ComponentsSpec {
    let model = ComponentModel::Custom {
        names: vec!["persistent".into()],
        spec: Box::new(LinearStateSpec {
            system: KalmanSpec {
                initial_mean: vec![0.],
                initial_covariance: vec![1.],
                transition: vec![0.5],
                state_offset: vec![0.],
                process_covariance: vec![0.75],
                observation: vec![1.],
                observation_offset: vec![0.],
                measurement_covariance: vec![0.5],
                horizon: 2,
            },
            y: Y.to_vec(),
            observed: vec![true; 14],
            initialization: StateInitialization::Stationary,
            cross: Some(vec![0.25]),
            observation_path: None,
            regularization: 0.,
        }),
    };
    ComponentsSpec {
        model,
        parameters: vec![
            ComponentParameter {
                name: "mean".into(),
                start: 0.,
                lower: Some(-6.),
                upper: Some(6.),
                targets: vec![target(ComponentMatrix::ObservationOffset, 0, 1.)],
            },
            scale(vec![
                target(ComponentMatrix::ProcessCovariance, 0, 0.75),
                target(ComponentMatrix::MeasurementCovariance, 0, 0.5),
                target(ComponentMatrix::Cross, 0, 0.25),
            ]),
        ],
    }
}

#[test]
fn tied_correlated_shocks_and_stationary_start_match_gls() {
    let fit = components(&custom()).unwrap();
    assert_eq!(fit.parameter_names, ["mean", "scale"]);
    close(&fit.estimates, &[3.40625, 2.363323412698413]);
    likelihood(fit.log_likelihood, -26.85394372964673);
}

#[test]
fn symmetric_covariance_is_assigned_once() {
    let mut input = custom();
    if let ComponentModel::Custom { spec, .. } = &mut input.model {
        spec.system.observation = vec![0., 0.];
        spec.system.observation_offset = vec![0., 0.];
        spec.system.measurement_covariance = vec![1., 0., 0., 1.];
        spec.cross = None;
        spec.y = vec![1., 2., -1., -1., 0., 3., 0., -2.];
        spec.observed = vec![true; 8];
    }
    use ComponentMatrix::MeasurementCovariance;
    input.parameters = vec![scale(vec![
        target(MeasurementCovariance, 0, 1.),
        target(MeasurementCovariance, 1, 0.25),
        target(MeasurementCovariance, 3, 1.),
    ])];
    let fit = components(&input).unwrap();
    close(&fit.estimates, &[2.466666666666667]);
    close(
        &fit.fitted.system.measurement_covariance,
        &[
            2.466666666666667,
            0.6166666666666667,
            0.6166666666666667,
            2.466666666666667,
        ],
    );
    input.parameters[0]
        .targets
        .push(target(MeasurementCovariance, 2, 0.25));
    assert!(components(&input).is_err());
}

#[test]
fn finite_endpoint_checks_the_inward_score() {
    let data = ComponentData {
        y: [0.25, -0.25, 0.25, -0.25, 0.25, -0.25].map(Some).to_vec(),
        process_variance: vec![0.],
        ..level()
    };
    let mut variance = scale(vec![target(ComponentMatrix::MeasurementCovariance, 0, 1.)]);
    variance.lower = Some(0.5);
    let fit = components(&ComponentsSpec {
        model: ComponentModel::Level { data },
        parameters: vec![variance],
    })
    .unwrap();
    assert_eq!(fit.at_bound, ["scale"]);
    assert_eq!(fit.estimates, [0.5]);
    close(&fit.scores, &[-0.7211538461538461]);
    assert_eq!(fit.max_projected_score, 0.);
}

#[test]
fn invalid_mapping_bound_prior_sample_and_workspace_fail() {
    let mut missing = custom();
    missing.parameters.clear();
    assert!(components(&missing).is_err());
    let mut bad = custom();
    bad.parameters[0].start = 6.;
    assert!(components(&bad).is_err());
    for m in [
        target(ComponentMatrix::InitialMean, 0, 1.),
        target(ComponentMatrix::Transition, usize::MAX, 1.),
        target(ComponentMatrix::ObservationPath, 0, 1.),
        target(ComponentMatrix::Observation, 0, 0.),
        target(ComponentMatrix::Cross, 0, 1.),
    ] {
        let mut input = custom();
        input.parameters[0].targets.push(m);
        assert!(components(&input).is_err());
    }
    for data in [
        ComponentData {
            horizon: usize::MAX,
            ..level()
        },
        ComponentData {
            initial_covariance: vec![-1.],
            ..level()
        },
        ComponentData {
            process_variance: vec![-1.],
            ..level()
        },
        ComponentData {
            y: vec![Some(1.), None, Some(0.)],
            ..level()
        },
    ] {
        assert!(
            components(&ComponentsSpec {
                model: ComponentModel::Level { data },
                parameters: vec![]
            })
            .is_err()
        );
    }
}

#[test]
fn flat_likelihood_and_incomplete_predictors_fail() {
    for x in [vec![vec![0.]; 16], vec![vec![1.]; 14]] {
        let input = ComponentsSpec {
            model: ComponentModel::Drifting {
                data: level(),
                names: vec!["slope".into()],
                x,
            },
            parameters: vec![],
        };
        assert!(components(&input).is_err());
    }
}

#[test]
fn affine_parameter_updates_sample_and_forecast_loadings_together() {
    let mut input = custom();
    if let ComponentModel::Custom { spec, .. } = &mut input.model {
        spec.system.initial_mean = vec![1.];
        spec.system.initial_covariance = vec![0.];
        spec.system.transition = vec![1.];
        spec.system.process_covariance = vec![0.];
        spec.system.measurement_covariance = vec![1.];
        spec.initialization = StateInitialization::Explicit;
        spec.observation_path = Some(vec![1.; 6]);
        spec.cross = None;
        spec.y = vec![1.2, 3., 4.1, 5.8];
        spec.observed = vec![true; 4];
    }
    input.parameters = vec![ComponentParameter {
        name: "slope".into(),
        start: 0.,
        lower: None,
        upper: None,
        targets: [0.5, 1., 1.5, 2., 2.5, 3.]
            .into_iter()
            .enumerate()
            .map(|(index, scale)| ComponentTarget {
                matrix: ComponentMatrix::ObservationPath,
                index,
                scale,
                offset: 1.,
            })
            .collect(),
    }];
    let fit = components(&input).unwrap();
    close(&fit.estimates, &[2.18]);
    close(&fit.fit.states.forecast_mean, &[6.45, 7.54]);
    likelihood(fit.log_likelihood, -4.199254132818691);
    input.parameters[0].targets = vec![target(ComponentMatrix::ObservationPath, 5, 1.)];
    assert!(components(&input).is_err());
}

#[test]
fn finite_upper_bound_projects_the_positive_score() {
    let data = ComponentData {
        y: [2., -2., 2., -2., 2., -2.].map(Some).to_vec(),
        process_variance: vec![0.],
        ..level()
    };
    let variance = ComponentParameter {
        start: 0.25,
        lower: None,
        upper: Some(0.5),
        ..scale(vec![target(ComponentMatrix::MeasurementCovariance, 0, 1.)])
    };
    let fit = components(&ComponentsSpec {
        model: ComponentModel::Level { data },
        parameters: vec![variance],
    })
    .unwrap();
    assert_eq!(fit.at_bound, ["scale"]);
    assert_eq!(fit.estimates, [0.5]);
    close(&fit.scores, &[7.153846153846151]);
    assert_eq!(fit.max_projected_score, 0.);
}

#[test]
fn two_variances_identified_only_through_their_sum_fail() {
    let mut input = custom();
    if let ComponentModel::Custom { spec, .. } = &mut input.model {
        spec.system.transition = vec![0.];
        spec.cross = None;
        spec.y = vec![1., 2., -1., -2.];
        spec.observed = vec![true; 4];
    }
    input.parameters = vec![
        ComponentParameter {
            name: "process".into(),
            ..scale(vec![target(ComponentMatrix::ProcessCovariance, 0, 1.)])
        },
        scale(vec![target(ComponentMatrix::MeasurementCovariance, 0, 1.)]),
    ];
    assert!(components(&input).is_err());
}
