//! Hand transfer systems, joint Gaussian conditioning and independent household controls.
use finstack_quant_core::Error;
use finstack_quant_econ::{
    HouseholdInput, HouseholdSpec, RealizationData, RealizationSource, RealizationSpec, household,
    realize,
};

fn scalar() -> RealizationSpec {
    RealizationSpec {
        source: RealizationSource::Responses {
            inputs: vec!["shock".into()],
            outputs: vec!["output".into()],
            responses: vec![
                vec![1.],
                vec![1.],
                vec![0.5],
                vec![0.25],
                vec![0.125],
                vec![0.0625],
            ],
        },
        block_rows: 2,
        block_columns: 2,
        tolerance: 1e-10,
        order: None,
        inference: None,
    }
}

fn close(x: f64, target: f64, tolerance: f64) {
    assert!((x - target).abs() <= tolerance, "{x} differs from {target}");
}

fn measurements() -> RealizationData {
    RealizationData {
        y: vec![1., -1.],
        observed: vec![true, true],
        shock_variances: vec![1.],
        measurement_variances: vec![1.],
        stationary: false,
        horizon: 1,
    }
}

#[test]
fn direct_feedthrough_informs_tomorrows_state_and_held_out_lag() {
    let fit = realize(&RealizationSpec {
        inference: Some(measurements()),
        ..scalar()
    })
    .unwrap();
    assert_eq!((fit.rank, fit.order), (1, 1));
    close(fit.singular_values[0], 1.25, 1e-13);
    close(fit.transition[0], 0.5, 1e-13);
    close(fit.direct[0], 1., 1e-13);
    close(fit.reconstructed[5][0], 0.0625, 1e-13);
    assert!(fit.max_error < 1e-13);
    let inference = fit.inference.unwrap();
    close(inference.states.log_likelihood, -3.3425960226263953, 1e-12);
    close(inference.states.forecast_mean[0], -0.5, 1e-12);
    close(inference.states.forecast_covariance[0], 2.5, 1e-12);
}

#[test]
fn stationary_prior_and_missing_measurement_recover_unconditional_variance() {
    let data = RealizationData {
        y: vec![123., 0.],
        observed: vec![false, true],
        stationary: true,
        ..measurements()
    };
    let fit = realize(&RealizationSpec {
        inference: Some(data),
        ..scalar()
    })
    .unwrap();
    let inference = fit.inference.unwrap();
    assert_eq!(inference.likelihood_terms, 1);
    close(inference.states.log_likelihood, -1.5209249353676408, 1e-12);
}

#[test]
fn retained_order_reports_discarded_mode_without_changing_direct_effects() {
    let fit = realize(&RealizationSpec {
        source: RealizationSource::Responses {
            inputs: vec!["a".into(), "b".into()],
            outputs: vec!["x".into(), "y".into()],
            responses: vec![
                vec![0., 1., 2., 0.],
                vec![3., 0., 0., 1.],
                vec![1.5, 0., 0., -0.25],
                vec![0.75, 0., 0., 0.0625],
            ],
        },
        block_rows: 1,
        block_columns: 1,
        order: Some(1),
        ..scalar()
    })
    .unwrap();
    assert_eq!((fit.rank, fit.order), (2, 1));
    assert_eq!(fit.direct, [0., 1., 2., 0.]);
    close(fit.transition[0], 0.5, 1e-13);
    close(fit.reconstructed[3][0], 0.75, 1e-13);
    close(fit.reconstructed[3][3], 0., 1e-13);
    close(fit.max_error, 1., 1e-13);
}

#[test]
fn household_news_columns_connect_to_the_balanced_realization() {
    let solution = household(&HouseholdSpec {
        grid: vec![0., 0.25, 0.5, 1., 2., 4., 8.],
        income: vec![0.4, 1.4],
        transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
        beta: 0.9,
        risk_aversion: 2.,
        rate: 0.02,
        market: None,
        search: None,
        initial: None,
        refinements: 0,
        horizon: 3,
        inputs: vec![HouseholdInput::Rate, HouseholdInput::Finding],
        shocks: vec![],
        step: None,
        curvature_step: None,
    })
    .unwrap();
    let fit = realize(&RealizationSpec {
        source: RealizationSource::Household {
            jacobians: solution.jacobians,
        },
        inference: Some(RealizationData {
            y: vec![0., 0.],
            observed: vec![true, true],
            shock_variances: vec![1., 1.],
            measurement_variances: vec![1., 1.],
            stationary: false,
            horizon: 1,
        }),
        block_rows: 1,
        block_columns: 1,
        ..scalar()
    })
    .unwrap();
    assert_eq!(fit.rank, 2);
    assert_eq!(fit.inputs, ["rate", "finding"]);
    assert_eq!(fit.outputs, ["consumption", "assets"]);
    close(fit.direct[0], 0.111433757943313, 2e-8);
    close(fit.direct[3], -0.009162577840893, 2e-8);
    close(fit.reconstructed[1][1], 0.082347413032924, 2e-8);
    close(fit.reconstructed[2][2], 0.190696215379704, 2e-8);
    close(fit.reconstructed[2][3], 0.017388720699452, 2e-8);
    assert!(fit.max_error < 1e-12);
    let conditional = fit.inference.unwrap().states;
    close(conditional.log_likelihood, -1.8938935140603508, 2e-8);
    close(conditional.forecast_covariance[0], 1.0253922950198366, 5e-8);
    close(
        conditional.forecast_covariance[1],
        0.05531547487847302,
        5e-8,
    );
    close(conditional.forecast_covariance[3], 1.1617700509633223, 5e-8);
}

#[test]
fn rejects_rank_deficiency_malformed_sequences_and_excessive_requests() {
    for spec in [
        RealizationSpec {
            source: RealizationSource::Responses {
                inputs: vec!["a".into(), "b".into()],
                outputs: vec!["x".into(), "y".into()],
                responses: vec![
                    vec![0., 0., 0., 0.],
                    vec![1., 0., 0., 1.],
                    vec![0.5, 0., 0., 0.5],
                ],
            },
            block_rows: 1,
            block_columns: 1,
            order: Some(1),
            ..scalar()
        },
        RealizationSpec {
            order: Some(2),
            ..scalar()
        },
        RealizationSpec {
            block_rows: usize::MAX,
            ..scalar()
        },
        RealizationSpec {
            source: RealizationSource::Household { jacobians: vec![] },
            ..scalar()
        },
        RealizationSpec {
            tolerance: 0.,
            ..scalar()
        },
        RealizationSpec {
            inference: Some(RealizationData {
                horizon: usize::MAX,
                ..measurements()
            }),
            ..scalar()
        },
        RealizationSpec {
            inference: Some(RealizationData {
                shock_variances: vec![-1.],
                ..measurements()
            }),
            ..scalar()
        },
        RealizationSpec {
            source: RealizationSource::Responses {
                inputs: vec!["a".into()],
                outputs: vec!["b".into()],
                responses: vec![vec![0.]; 5],
            },
            ..scalar()
        },
    ] {
        assert!(matches!(realize(&spec), Err(Error::Validation(_))));
    }
}
