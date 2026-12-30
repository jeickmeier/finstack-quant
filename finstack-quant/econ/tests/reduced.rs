//! Reduced-form VAR checks use noncommuting lag matrices to test the order of forecast
//! propagation and joint path conditioning.
//! The econ goldens hold the comparisons with independent R calculations.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    SimulationSpec, VarAnalysisSpec, VarBootstrapSpec, VarConditions, VarRestriction, VarSpec,
    var_analysis,
};

fn near(value: f64, target: f64, tol: f64) {
    assert!(
        (value - target).abs() < tol,
        "{value} differs from {target}, tolerance {tol}"
    );
}

fn vector(values: &[f64], targets: &[f64], tol: f64) {
    assert_eq!(values.len(), targets.len());
    for (&value, &target) in values.iter().zip(targets) {
        near(value, target, tol);
    }
}

fn hard(weights: Vec<f64>, target: f64) -> VarRestriction {
    VarRestriction {
        weights,
        lower: Some(target),
        upper: Some(target),
    }
}

fn scalar() -> VarAnalysisSpec {
    VarAnalysisSpec {
        x: vec![1., 1., 0., 0., 1.],
        model: VarSpec {
            names: vec!["y".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        diagnostic_lags: 2,
        bootstrap: None,
        conditions: None,
    }
}

#[test]
fn gaussian_projection_preserves_the_conditional_innovation_and_redundant_targets() {
    let mut spec = scalar();
    spec.conditions = Some(VarConditions {
        restrictions: vec![hard(vec![1., 0.], 2.), hard(vec![-2., 0.], -4.)],
        simulation: Some(SimulationSpec {
            seed: 311,
            replications: 12,
            retain_draws: true,
        }),
    });
    let report = var_analysis(&spec).unwrap();
    assert_eq!(report.residual_df, 3);
    vector(&report.fit.covariance, &[0.375], 2e-12);
    vector(&report.corrected_covariance, &[0.5], 2e-12);
    vector(&report.fit.forecasts, &[0.5, 0.25], 2e-12);
    vector(&report.fit.forecast_covariance, &[0.375, 0.46875], 2e-12);
    vector(&report.long_run_multiplier.unwrap(), &[2.], 2e-12);
    let path = report.conditional.unwrap();
    assert_eq!(path.hard_rank, 1);
    assert_eq!(path.accepted, 12);
    vector(&path.mean, &[2., 1.], 2e-12);
    vector(&path.covariance, &[0., 0., 0., 0.375], 2e-12);
    vector(&path.values, &[2., -4.], 2e-12);
    vector(&path.residuals, &[0., 0.], 2e-12);
    for draw in path.draws.unwrap() {
        near(draw[0], 2., 2e-12);
    }
}

#[test]
fn hard_then_soft_forecast_recovers_half_normal_moments() {
    let mut spec = scalar();
    spec.conditions = Some(VarConditions {
        restrictions: vec![
            VarRestriction {
                weights: vec![0., 1.],
                lower: Some(1.),
                upper: None,
            },
            hard(vec![1., 0.], 2.),
        ],
        simulation: Some(SimulationSpec {
            seed: 4203,
            replications: 8192,
            retain_draws: true,
        }),
    });
    let path = var_analysis(&spec).unwrap().conditional.unwrap();
    assert!(path.simulated_moments);
    assert_eq!(path.attempted, 8192);
    assert!((3840..=4352).contains(&path.accepted));
    near(path.mean[1], 1.4886025119, 0.04);
    near(path.covariance[3], 0.1362675854, 0.03);
    let draws = path.draws.unwrap();
    assert_eq!(draws.len(), path.accepted);
    for draw in draws {
        near(draw[0], 2., 2e-12);
        assert!(draw[1] >= 1.);
    }
}

#[test]
fn unstable_fits_retain_short_forecasts_without_stationary_calculations() {
    let mut spec = scalar();
    spec.x = vec![1., 2., 3., 6., 9.];
    let fit = var_analysis(&spec).unwrap();
    assert!(!fit.fit.stable);
    near(fit.roots[0][0], 1.6, 2e-12);
    assert!(fit.long_run_multiplier.is_none());
    vector(&fit.fit.forecasts, &[14.4, 23.04], 2e-12);
    spec.bootstrap = Some(VarBootstrapSpec {
        pilot: 15,
        level: 0.9,
        simulation: SimulationSpec {
            seed: 1,
            replications: 25,
            retain_draws: false,
        },
    });
    assert!(matches!(var_analysis(&spec), Err(Error::Validation(_))));
}

#[test]
fn contradictory_and_malformed_restrictions_are_rejected() {
    let mut spec = scalar();
    for restrictions in [
        vec![hard(vec![1., 0.], 1.), hard(vec![2., 0.], 3.)],
        vec![hard(vec![0., 0.], 1.)],
        vec![hard(vec![1.], 1.)],
        vec![VarRestriction {
            weights: vec![1., 0.],
            lower: Some(2.),
            upper: Some(1.),
        }],
        vec![VarRestriction {
            weights: vec![1., 0.],
            lower: None,
            upper: Some(1.),
        }],
    ] {
        spec.conditions = Some(VarConditions {
            restrictions,
            simulation: None,
        });
        assert!(matches!(var_analysis(&spec), Err(Error::Validation(_))));
    }
}

#[test]
fn infeasible_proposals_and_excessive_allocation_fail_explicitly() {
    let mut spec = scalar();
    spec.conditions = Some(VarConditions {
        restrictions: vec![VarRestriction {
            weights: vec![1., 0.],
            lower: Some(100.),
            upper: None,
        }],
        simulation: Some(SimulationSpec {
            seed: 348,
            replications: 64,
            retain_draws: false,
        }),
    });
    assert!(matches!(var_analysis(&spec), Err(Error::Computation(_))));
    spec.conditions
        .as_mut()
        .unwrap()
        .simulation
        .as_mut()
        .unwrap()
        .replications = usize::MAX;
    assert!(matches!(var_analysis(&spec), Err(Error::Validation(_))));
    spec.conditions = None;
    spec.diagnostic_lags = 1;
    assert!(matches!(var_analysis(&spec), Err(Error::Validation(_))));
    spec.diagnostic_lags = 2;
    spec.model.horizon = usize::MAX;
    assert!(matches!(var_analysis(&spec), Err(Error::Validation(_))));
}

#[test]
fn forecast_restrictions_are_invariant_to_small_loading_units() {
    let mut spec = scalar();
    spec.conditions = Some(VarConditions {
        restrictions: vec![
            hard(vec![1e-200, 0.], 2e-200),
            hard(vec![0., 1.], 0.),
            VarRestriction {
                weights: vec![0., 1.],
                lower: Some(0.),
                upper: Some(2.),
            },
        ],
        simulation: Some(SimulationSpec {
            seed: 7,
            replications: 10,
            retain_draws: false,
        }),
    });
    let path = var_analysis(&spec).unwrap().conditional.unwrap();
    assert_eq!(path.hard_rank, 2);
    assert_eq!(path.accepted, 10);
    assert!(!path.simulated_moments);
    vector(&path.mean, &[2., 0.], 2e-12);
    vector(&path.covariance, &[0.; 4], 2e-12);
}
