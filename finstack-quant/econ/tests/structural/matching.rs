//! Structural target tests check impulse responses, stationary autocovariances and the
//! ordering of recursive VAR shocks.
//! Independent controls and units are recorded in tests/reference/matching.md.
use finstack_quant_econ::{
    DsgeVarPoint, DsgeVarSpec, MatchSpec, MatchTarget, ModelEquation, ModelOp::*, ModelParameter,
    ModelSpec, ModelVariable, VarSpec, dsge_var, match_model, var,
};

fn close(actual: &[f64], expected: &[f64], tol: f64) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }
}
fn ar() -> ModelSpec {
    ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            ..Default::default()
        })
        .shock("e")
        .parameter(ModelParameter {
            name: "rho".into(),
            value: 0.8,
            lower: Some(-1.),
            upper: Some(1.),
        })
        .parameter(ModelParameter {
            name: "sigma".into(),
            value: 0.3,
            lower: Some(0.),
            upper: None,
        })
        .equation(ModelEquation {
            label: "law".into(),
            residual: vec![
                Current("x".into()),
                Parameter("rho".into()),
                Lag("x".into()),
                Mul,
                Sub,
                Parameter("sigma".into()),
                Shock("e".into()),
                Mul,
                Sub,
            ],
            ..Default::default()
        })
}
fn impulse(horizon: usize, scale: f64, value: f64) -> MatchTarget {
    MatchTarget::Impulse {
        variable: "x".into(),
        shock: "e".into(),
        horizon,
        scale,
        value,
    }
}
fn matching() -> MatchSpec {
    let mut model = ar();
    model.parameters[0].value = 0.5;
    MatchSpec {
        model,
        parameters: vec!["rho".into()],
        targets: vec![impulse(1, 1., 0.24)],
        weight: vec![vec![1.]],
        draws: None,
        burn: 0,
    }
}
#[test]
fn noiseless_response_and_stationary_autocovariance() {
    let mut spec = matching();
    let fit = match_model(&spec).unwrap();
    close(&fit.estimates, &[0.8], 1e-8);
    close(&fit.fitted, &[0.24], 1e-8);
    close(&fit.sensitivity[0], &[0.3], 1e-8);
    close(&fit.singular_values, &[0.3], 1e-8);
    assert_eq!(fit.rank, 1);
    assert!(fit.loss < 1e-16);
    spec.targets = vec![
        impulse(0, 1., 0.3),
        MatchTarget::Autocovariance {
            variable: "x".into(),
            other: "x".into(),
            lag: 1,
            value: 0.2,
        },
    ];
    spec.parameters.push("sigma".into());
    spec.weight = vec![vec![1., 0.], vec![0., 1.]];
    let fit = match_model(&spec).unwrap();
    assert_eq!(fit.rank, 2);
    close(&fit.estimates, &[0.8, 0.3], 1e-7);
    close(&fit.fitted, &[0.3, 0.2], 1e-7);
}
#[test]
fn empirical_recursive_var_targets_keep_shock_units() {
    let observed = var(
        &[2., 1., 0., 1.],
        &VarSpec {
            names: vec!["x".into()],
            lags: 1,
            intercept: false,
            horizon: 1,
        },
    )
    .unwrap();
    let spec = MatchSpec {
        parameters: vec!["rho".into(), "sigma".into()],
        targets: vec![
            impulse(0, 1., observed.irf[0]),
            impulse(1, 1., observed.irf[1]),
        ],
        weight: vec![vec![1., 0.], vec![0., 1.]],
        ..matching()
    };
    let fit = match_model(&spec).unwrap();
    close(&fit.estimates, &[0.4, 0.6324555320336759], 1e-7);
    close(&fit.fitted, &[0.6324555320336759, 0.2529822128134704], 1e-7);
}
#[test]
fn full_weighting_and_nonunit_impulses() {
    let spec = MatchSpec {
        targets: vec![impulse(1, 1., 0.24), impulse(1, 2., 0.45)],
        weight: vec![vec![2., 1.], vec![1., 3.]],
        ..matching()
    };
    let fit = match_model(&spec).unwrap();
    close(&fit.estimates, &[0.7611111111111111], 1e-8);
    close(
        &fit.residuals,
        &[-0.01166666666666667, 0.006666666666666667],
        1e-8,
    );
    close(&[fit.loss], &[0.00025], 1e-11);
}
#[test]
fn shared_draw_moments_include_the_requested_lags_and_burn() {
    let mut spec = MatchSpec {
        parameters: vec!["sigma".into()],
        targets: vec![
            MatchTarget::SimulatedMoment {
                variable: "x".into(),
                power: 2,
                value: 0.045,
            },
            MatchTarget::SimulatedCovariance {
                variable: "x".into(),
                other: "x".into(),
                lag: 2,
                value: -0.0225,
            },
        ],
        weight: vec![vec![1., 0.], vec![0., 2.]],
        draws: Some(vec![vec![0.], vec![1.], vec![-0.5], vec![-1.], vec![0.5]]),
        burn: 1,
        ..matching()
    };
    spec.model.parameters[1].value = 0.2;
    let fit = match_model(&spec).unwrap();
    close(&fit.estimates, &[0.3], 1e-7);
    close(&fit.fitted, &[0.045, -0.0225], 1e-7);
    close(&fit.sensitivity[1], &[-0.15], 1e-7);
    spec.burn = 2;
    assert!(match_model(&spec).is_err());
}
#[test]
fn rejects_unidentified_parameter_sum_and_incompatible_targets() {
    let mut spec = matching();
    spec.model.parameters[1].value = 0.1;
    spec.model.parameters.push(ModelParameter {
        name: "other".into(),
        value: 0.2,
        ..Default::default()
    });
    spec.model.equations[0].residual = vec![
        Current("x".into()),
        Parameter("sigma".into()),
        Parameter("other".into()),
        Add,
        Shock("e".into()),
        Mul,
        Sub,
    ];
    spec.parameters = vec!["sigma".into(), "other".into()];
    spec.targets = vec![impulse(0, 1., 0.3), impulse(0, 2., 0.6)];
    spec.weight = vec![vec![1., 0.], vec![0., 1.]];
    assert!(
        match_model(&spec)
            .unwrap_err()
            .to_string()
            .contains("column rank")
    );
    for bad in [
        MatchSpec {
            targets: vec![impulse(1, 0., 0.3)],
            ..matching()
        },
        MatchSpec {
            targets: vec![impulse(usize::MAX, 1., 0.3)],
            ..matching()
        },
        MatchSpec {
            weight: vec![vec![-1.]],
            ..matching()
        },
        MatchSpec {
            parameters: vec!["absent".into()],
            ..matching()
        },
        MatchSpec {
            targets: vec![MatchTarget::SimulatedMoment {
                variable: "x".into(),
                power: 2,
                value: 0.3,
            }],
            ..matching()
        },
    ] {
        assert!(match_model(&bad).is_err());
    }
}

fn prior(strength: Option<f64>) -> DsgeVarPoint {
    DsgeVarPoint {
        strength,
        mass: 1.,
        parameters: Default::default(),
    }
}
fn hierarchy() -> DsgeVarSpec {
    DsgeVarSpec {
        model: ar(),
        variables: vec!["x".into()],
        data: vec![vec![0.], vec![0.3], vec![0.24], vec![0.192], vec![0.1536]],
        lags: 1,
        intercept: false,
        prior: vec![prior(Some(1.)), prior(None)],
        horizons: 2,
    }
}
#[test]
fn integrated_log_evidence_matches_sequential_student_predictions() {
    let mut spec = hierarchy();
    let fit = dsge_var(&spec).unwrap();
    assert_eq!(fit.n_obs, 4);
    assert_eq!(fit.map_index, 1);
    let p = &fit.points[0];
    assert_eq!(p.df, Some(7.));
    assert_eq!(fit.points[1].df, None);
    close(&p.autocovariances[0], &[0.25], 1e-11);
    close(&p.autocovariances[1], &[0.2], 1e-11);
    close(&p.population_coefficients, &[0.8], 1e-11);
    close(&p.population_covariance, &[0.09], 1e-11);
    close(&p.covariance, &[0.09], 1e-11);
    close(
        &[p.log_evidence, fit.points[1].log_evidence, fit.log_evidence],
        &[0.2099509579556802, 0.6401370844850535, 0.4480003332747201],
        1e-11,
    );
    close(
        &[p.probability, fit.points[1].probability],
        &[0.39408188714760106, 0.6059181128523989],
        1e-11,
    );
    close(&fit.responses, &[0.3, 0.24, 0.192], 1e-11);
    spec.prior.push(DsgeVarPoint {
        parameters: [("rho".into(), 0.5)].into(),
        strength: Some(1.125),
        mass: 2.,
    });
    let fit = dsge_var(&spec).unwrap();
    assert_eq!(fit.map_index, 2);
    let p = &fit.points[2];
    assert_eq!(p.df, Some(7.5));
    close(&p.coefficients, &[0.5763864042933811], 1e-11);
    close(&p.covariance, &[0.09224992681736867], 1e-11);
    close(
        &[p.log_evidence, fit.log_evidence, p.probability],
        &[
            0.09745245561079852,
            0.28800886153244465,
            0.41324956848433236,
        ],
        1e-11,
    );
    close(&fit.coefficients, &[0.7075917780670097], 1e-11);
}
fn rotated_model() -> ModelSpec {
    ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            ..Default::default()
        })
        .variable(ModelVariable {
            name: "y".into(),
            ..Default::default()
        })
        .shock("u")
        .shock("v")
        .equation(ModelEquation {
            label: "first".into(),
            residual: vec![
                Current("x".into()),
                Constant(0.5),
                Lag("y".into()),
                Mul,
                Sub,
                Constant(0.6),
                Shock("u".into()),
                Mul,
                Sub,
                Constant(0.8),
                Shock("v".into()),
                Mul,
                Sub,
            ],
            ..Default::default()
        })
        .equation(ModelEquation {
            label: "second".into(),
            residual: vec![
                Current("y".into()),
                Constant(0.8),
                Shock("u".into()),
                Mul,
                Add,
                Constant(0.6),
                Shock("v".into()),
                Mul,
                Sub,
            ],
            ..Default::default()
        })
}

#[test]
fn two_lag_projection_retains_cross_dynamics_and_structural_rotation() {
    let mut spec = DsgeVarSpec {
        model: rotated_model(),
        variables: vec!["x".into(), "y".into()],
        data: vec![vec![0., 0.]; 7],
        lags: 2,
        intercept: true,
        prior: vec![prior(None)],
        horizons: 2,
    };
    let fit = dsge_var(&spec).unwrap();
    let p = &fit.points[0];
    close(&p.autocovariances[0], &[1.25, 0., 0., 1.], 1e-11);
    close(&p.autocovariances[1], &[0., 0.5, 0., 0.], 1e-11);
    close(&p.autocovariances[2], &[0.; 4], 1e-11);
    close(
        &p.coefficients,
        &[0., 0., 0.5, 0., 0., 0., 0., 0., 0., 0.],
        1e-11,
    );
    close(&p.rotation, &[0.6, 0.8, -0.8, 0.6], 1e-11);
    close(
        &fit.responses,
        &[0.6, 0.8, -0.8, 0.6, -0.4, 0.3, 0., 0., 0., 0., 0., 0.],
        1e-11,
    );
    close(&[fit.log_evidence], &[-9.189385332046728], 1e-11);
    spec.model.equations[1].residual = vec![
        Current("y".into()),
        Constant(0.6),
        Shock("u".into()),
        Mul,
        Sub,
        Constant(0.8),
        Shock("v".into()),
        Mul,
        Sub,
    ];
    assert!(dsge_var(&spec).is_err());
}

#[test]
fn finite_strength_rotation_matches_multivariate_predictive_updates() {
    let fit = dsge_var(&DsgeVarSpec {
        model: rotated_model(),
        variables: vec!["x".into(), "y".into()],
        data: vec![
            vec![0., 0.],
            vec![1., 0.],
            vec![0., -1.],
            vec![0.5, 2.],
            vec![-0.5, 1.],
            vec![1., -0.5],
            vec![-1., -1.],
        ],
        lags: 1,
        intercept: true,
        prior: vec![prior(Some(1.))],
        horizons: 1,
    })
    .unwrap();
    close(&[fit.log_evidence], &[-20.616006786177316], 1e-11);
    close(
        &fit.coefficients,
        &[
            0.08607436539149085,
            -0.19221487307829818,
            0.23435824097247052,
            0.06569538791562395,
            -0.1381390775831248,
            -0.008044333214158095,
        ],
        1e-11,
    );
    close(
        &fit.points[0].covariance,
        &[
            1.645745813967346,
            0.11944903765939695,
            0.11944903765939695,
            2.174079743177214,
        ],
        1e-11,
    );
    close(
        &fit.responses,
        &[
            0.7697197496675298,
            1.0262929995567063,
            -1.1213599545774577,
            0.9574087922341509,
            -0.4107515304399461,
            0.027107861788634863,
            -0.09730778308895204,
            -0.1494728836356779,
        ],
        1e-11,
    );
}
#[test]
fn observed_subset_survives_a_rank_one_state_innovation() {
    // The unobserved series records the unit innovation directly.
    // Its presence cannot change the law of x or the projected VAR.
    let mut model = ar()
        .variable(ModelVariable {
            name: "latent".into(),
            ..Default::default()
        })
        .equation(ModelEquation {
            label: "record".into(),
            residual: vec![Current("latent".into()), Shock("e".into()), Sub],
            ..Default::default()
        });
    model.parameters[1].value = 0.30000000000000004;
    let fit = dsge_var(&DsgeVarSpec {
        model,
        ..hierarchy()
    })
    .unwrap();
    close(&fit.points[0].autocovariances[0], &[0.25], 1e-11);
    close(&fit.responses, &[0.3, 0.24, 0.192], 1e-11);
    close(&[fit.log_evidence], &[0.4480003332747201], 1e-11);
}

#[test]
fn identical_extreme_densities_preserve_prior_odds() {
    let fit = dsge_var(&DsgeVarSpec {
        data: vec![vec![0.], vec![1e100]],
        prior: vec![
            prior(None),
            DsgeVarPoint {
                mass: 3.,
                ..prior(None)
            },
        ],
        ..hierarchy()
    })
    .unwrap();
    assert_eq!(fit.map_index, 1);
    close(
        &[fit.points[0].probability, fit.points[1].probability],
        &[0.25, 0.75],
        1e-11,
    );
}

#[test]
fn conditioning_and_prior_domain_are_checked() {
    for bad in [
        DsgeVarSpec {
            prior: vec![prior(Some(0.25))],
            ..hierarchy()
        },
        DsgeVarSpec {
            prior: vec![prior(Some(f64::NAN))],
            ..hierarchy()
        },
        DsgeVarSpec {
            variables: vec!["absent".into()],
            ..hierarchy()
        },
        DsgeVarSpec {
            prior: vec![],
            ..hierarchy()
        },
        DsgeVarSpec {
            lags: 5,
            ..hierarchy()
        },
        DsgeVarSpec {
            data: vec![vec![0.], vec![f64::INFINITY]],
            ..hierarchy()
        },
        DsgeVarSpec {
            horizons: usize::MAX,
            ..hierarchy()
        },
    ] {
        assert!(dsge_var(&bad).is_err());
    }
}
