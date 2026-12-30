//! Reduced-form VAR checks use noncommuting lag matrices to test the order of forecast
//! propagation and joint path conditioning.
//! Independent controls and Monte Carlo limits are declared in goldens/data/econ/reduced.md.

use finstack_quant_econ::{
    SimulationSpec, VarAnalysisSpec, VarBootstrapSpec, VarConditions, VarRestriction, VarSpec,
    var_analysis,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    system: System,
    published: Vec<f64>,
    bootstrap: Bootstrap,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct System {
    x: Vec<f64>,
    likelihood: Vec<f64>,
    coefficients: Vec<f64>,
    companion: Vec<f64>,
    roots: Vec<[f64; 2]>,
    long_run: Vec<f64>,
    forecast: Vec<f64>,
    corrected: Vec<f64>,
    portmanteau: f64,
    pt_probability: f64,
    normality: f64,
    jb_probability: f64,
    mean: Vec<f64>,
    covariance: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bootstrap {
    x: Vec<f64>,
    bias: f64,
    point: Vec<f64>,
    mean: Vec<f64>,
    lower: Vec<f64>,
    upper: Vec<f64>,
}

fn reference() -> Reference {
    let suite =
        load_suite_from_str::<Reference>(include_str!("../../../data/econ/reduced.json")).unwrap();
    assert_eq!(suite.cases.len(), 1);
    suite.cases.into_iter().next().unwrap()
}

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
fn noncommuting_lags_system_diagnostics_and_joint_path_match_independent_r() {
    let r = reference().system;
    let spec = VarAnalysisSpec {
        x: r.x,
        model: VarSpec {
            names: vec!["a".into(), "b".into()],
            lags: 2,
            intercept: true,
            horizon: 3,
        },
        diagnostic_lags: 4,
        bootstrap: None,
        conditions: Some(VarConditions {
            restrictions: vec![
                hard(vec![0., 1., 0., 0., 0., 0.], 1.),
                hard(vec![1., 0., 0., 0., -1., 0.], 0.5),
            ],
            simulation: None,
        }),
    };
    let report = var_analysis(&spec).unwrap();
    assert_eq!(report.fit.spec, spec.model);
    assert_eq!(report.fit.n_obs, 18);
    assert_eq!(
        report.retained_rows,
        [
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19
        ]
    );
    assert_eq!(report.residual_df, 13);
    assert_eq!(report.selection.n_obs, 18);
    assert_eq!(report.fit.granger.len(), 2);
    assert!(report.fit.stable);
    vector(&report.design[..5], &[1., 2., 5., 0., 3.], 2e-12);
    vector(&report.fit.coefficients, &r.coefficients, 2e-9);
    vector(&report.companion, &r.companion, 2e-9);
    vector(&report.fit.forecasts, &r.forecast, 2e-9);
    vector(&report.corrected_covariance, &r.corrected, 2e-9);
    vector(&report.candidate_log_likelihoods, &r.likelihood, 2e-9);
    vector(&report.long_run_multiplier.unwrap(), &r.long_run, 2e-9);
    assert_eq!(report.roots.len(), 4);
    for (actual, target) in report.roots.iter().zip(r.roots) {
        vector(actual, &target, 2e-9);
    }
    assert_eq!(report.normality.df, 4);
    assert_eq!(report.portmanteau.df, 8);
    near(report.normality.statistic, r.normality, 2e-9);
    near(report.normality.p_value, r.jb_probability, 2e-9);
    near(report.portmanteau.statistic, r.portmanteau, 2e-9);
    near(report.portmanteau.p_value, r.pt_probability, 2e-9);
    let path = report.conditional.unwrap();
    assert!(!path.simulated_moments);
    assert_eq!(path.hard_rank, 2);
    vector(&path.mean, &r.mean, 2e-9);
    vector(&path.covariance, &r.covariance, 2e-9);
    vector(&path.residuals, &[0., 0.], 2e-9);
}

#[test]
fn no_constant_var_matches_published_vars_estimates() {
    let mut spec = scalar();
    spec.x = reference().published;
    spec.model.names = vec!["x".into(), "y".into()];
    let report = var_analysis(&spec).unwrap();
    assert_eq!(report.fit.n_obs, 1499);
    assert_eq!(report.residual_df, 1497);
    vector(
        &report.fit.coefficients,
        &[0.01875557, 0.08164559, 0.03966199, 0.79508475],
        5.1e-9,
    );
}

#[test]
fn kilian_refits_and_new_innovations_match_independent_r_simulation() {
    let r = reference().bootstrap;
    let mut spec = scalar();
    spec.x = r.x;
    spec.model.horizon = 3;
    spec.bootstrap = Some(VarBootstrapSpec {
        pilot: 4096,
        level: 0.8,
        simulation: SimulationSpec {
            seed: 928103,
            replications: 4096,
            retain_draws: true,
        },
    });
    let result = var_analysis(&spec).unwrap().bootstrap.unwrap();
    assert_eq!(result.pilot_accepted, 4096);
    assert_eq!(result.accepted, 4096);
    assert_eq!(result.draws.as_ref().unwrap().len(), 4096);
    near(result.bias[0], r.bias, 0.03);
    vector(&result.point, &r.point, 0.04);
    vector(&result.mean, &r.mean, 0.16);
    vector(&result.lower, &r.lower, 0.25);
    vector(&result.upper, &r.upper, 0.25);
    assert_eq!(result, var_analysis(&spec).unwrap().bootstrap.unwrap());
}
