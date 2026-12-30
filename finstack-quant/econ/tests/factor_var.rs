//! Independent controls for factor regressions, Bayesian paths and projected dynamics.
use finstack_quant_econ::{
    FactorPanelData, FactorQuantileSolver, FactorSmoothingKernel, FactorVarMethod, FactorVarPath,
    FactorVarSpec, QuantileFactorsSpec, factor_var, quantile_factors,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;
type Matrix = Vec<Vec<f64>>;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Slice {
    scores: Vec<f64>,
    loadings: Vec<f64>,
    fitted: Matrix,
    loss: f64,
    r2: f64,
    errors: Option<Vec<f64>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Factors {
    spec: QuantileFactorsSpec,
    fits: Vec<Slice>,
    growth: Vec<f64>,
    gar: f64,
    es: f64,
    crossings: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Projection {
    forecast: Matrix,
    response: Vec<Matrix>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Path {
    states: Matrix,
    forecast: Matrix,
    response: Vec<Matrix>,
    panel: Vec<Projection>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct System {
    spec: FactorVarSpec,
    paths: Vec<Path>,
    errors: Option<Vec<Matrix>>,
    posterior: Option<Matrix>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Blocks {
    spec: QuantileFactorsSpec,
    slopes: Vec<f64>,
    statistic: f64,
    bootstrap: Vec<f64>,
    p_value: f64,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Case {
    Factors(Box<Factors>),
    System(Box<System>),
    Blocks(Box<Blocks>),
}

#[track_caller]
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 2e-6, "{actual} vs {expected}");
}
#[track_caller]
fn vector(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b)
    }
}
#[track_caller]
fn matrix(actual: &Matrix, expected: &Matrix) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        vector(a, b)
    }
}
#[track_caller]
fn tensor(actual: &[Matrix], expected: &[Matrix]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        matrix(a, b)
    }
}

fn check_factors(case: &Factors) -> Result<()> {
    let fit = quantile_factors(&case.spec)?;
    assert_eq!(fit.crossings, case.crossings);
    assert_eq!(fit.fits.len(), case.fits.len());
    for (j, (a, b)) in fit.fits.iter().zip(&case.fits).enumerate() {
        close(fit.losses[j], b.loss);
        assert_eq!(a.factors.len(), b.scores.len());
        assert_eq!(a.loadings.len(), b.loadings.len());
        for (row, &e) in a.factors.iter().zip(&b.scores) {
            close(row[0], e)
        }
        for (row, &e) in a.loadings.iter().zip(&b.loadings) {
            close(row[0], e)
        }
        matrix(&a.fitted, &b.fitted);
        close(a.spanning_r2[0].unwrap(), b.r2);
        if let Some(expected) = &b.errors {
            assert_eq!(a.loading_errors.len(), expected.len());
            for (se, &e) in a.loading_errors.iter().zip(expected) {
                close(se.as_ref().unwrap()[0], e)
            }
        }
    }
    let growth = fit.growth.unwrap();
    vector(&growth.raw, &case.growth);
    close(growth.growth_at_risk.unwrap(), case.gar);
    close(growth.expected_shortfall.unwrap(), case.es);
    if case.spec.solver == FactorQuantileSolver::Exact {
        assert_eq!(growth.crossings, 1);
        let mut spec = case.spec.clone();
        spec.growth.as_mut().unwrap().rearrange = false;
        let raw = quantile_factors(&spec)?.growth.unwrap();
        vector(&raw.forecast, &case.growth);
        assert_eq!(raw.growth_at_risk, None);
        assert_eq!(raw.expected_shortfall, None);
    }
    Ok(())
}

fn check_path(actual: &FactorVarPath, expected: &Path) {
    matrix(&actual.states, &expected.states);
    matrix(&actual.forecasts, &expected.forecast);
    tensor(&actual.responses, &expected.response);
    assert_eq!(actual.measurements.len(), expected.panel.len());
    for (a, b) in actual.measurements.iter().zip(&expected.panel) {
        matrix(&a.forecasts, &b.forecast);
        tensor(&a.responses, &b.response);
    }
}

fn check_system(case: &System) -> Result<()> {
    let fit = factor_var(&case.spec)?;
    if let Some(mean) = &case.posterior {
        assert_eq!(fit.draws.len(), case.paths.len());
        matrix(&fit.path.measurements[0].forecasts, mean);
        for (a, b) in fit.draws.iter().zip(&case.paths) {
            check_path(a, b)
        }
    } else {
        assert!(fit.draws.is_empty());
        check_path(&fit.path, &case.paths[0]);
    }
    if let Some(errors) = &case.errors {
        for (a, b) in fit.path.measurements.iter().zip(errors) {
            matrix(&a.signal_errors, b)
        }
    }
    Ok(())
}

#[test]
fn quantile_panels_and_systems_match_independent_r_calculations() -> Result<()> {
    let suite = load_suite_from_str::<Case>(include_str!("golden/factor_var.json"))?;
    assert_eq!(suite.cases.len(), 9);
    for case in suite.cases {
        match case {
            Case::Factors(case) => check_factors(&case)?,
            Case::System(case) => check_system(&case)?,
            Case::Blocks(case) => {
                let output = quantile_factors(&case.spec)?;
                assert_eq!(output.fits.len(), case.slopes.len());
                for (slice, expected) in output.fits.iter().zip(case.slopes) {
                    assert!(slice.converged);
                    close(slice.slopes[0], expected);
                }
                let test = output.subspace.unwrap();
                close(test.statistic, case.statistic);
                vector(&test.bootstrap, &case.bootstrap);
                close(test.p_value, case.p_value);
            }
        }
    }
    Ok(())
}

fn balanced() -> QuantileFactorsSpec {
    QuantileFactorsSpec {
        panel: FactorPanelData {
            names: vec!["left".into(), "right".into()],
            values: vec![vec![-1., 0.], vec![0., 1.], vec![1., 0.], vec![0., -1.]],
            rank: 1,
        },
        quantiles: vec![0.5],
        solver: FactorQuantileSolver::Smooth {
            kernel: FactorSmoothingKernel::Gaussian,
        },
        iterations: 8,
        tolerance: 1e-6,
        bandwidth: 1.,
        hac_lags: 1,
        covariates: None,
        block_test: None,
        growth: None,
    }
}

#[test]
fn repeated_spectrum_excess_rank_and_malformed_panels_fail() {
    let mut spec = balanced();
    assert!(quantile_factors(&spec).is_err());
    spec.panel.values[0][0] = -2.;
    spec.panel.rank = 2;
    assert!(quantile_factors(&spec).is_err());
    spec.panel.rank = 1;
    spec.quantiles = vec![0.6, 0.5];
    assert!(quantile_factors(&spec).is_err());
    spec.quantiles = vec![0.5];
    spec.covariates = Some(vec![vec![vec![1.]]]);
    assert!(quantile_factors(&spec).is_err());
    spec.covariates = None;
    spec.iterations = usize::MAX;
    assert!(quantile_factors(&spec).is_err());
    spec.iterations = 8;
    spec.panel.values[3].clear();
    assert!(quantile_factors(&spec).is_err());
}

fn rotated_panel() -> QuantileFactorsSpec {
    let mut spec = balanced();
    // Two centered orthogonal score columns, observed through a
    // nonorthogonal loading map. Every signal lies in their span.
    spec.panel = FactorPanelData {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        values: vec![
            vec![-2., 1., -1., -3.],
            vec![-1., -1., -2., -3.],
            vec![1., -1., 0., 1.],
            vec![2., 1., 3., 5.],
            vec![-3., 0., -3., -6.],
            vec![3., 0., 3., 6.],
        ],
        rank: 2,
    };
    spec
}

#[test]
fn two_axis_rotation_recovers_the_whole_common_component() -> Result<()> {
    let spec = rotated_panel();
    let fit = quantile_factors(&spec)?;
    matrix(&fit.fits[0].fitted, &spec.panel.values);
    vector(&fit.fits[0].canonical_correlations, &[1., 1.]);
    close(fit.losses[0], 0.);
    assert_eq!(fit.fits[0].rank.selected, [2, 2, 2]);
    Ok(())
}

#[test]
fn third_axis_cannot_be_absorbed_by_two_factors() -> Result<()> {
    let mut spec = rotated_panel();
    spec.panel.values[1][3] = -1.;
    spec.panel.values[2][3] = 3.;
    // R svd gives a third singular value of 1.01543 for this panel.
    let fit = quantile_factors(&spec)?;
    assert!(fit.losses[0] > 0.);
    Ok(())
}

#[test]
fn rejected_transition_samples_and_oversized_chains() {
    let mut spec = FactorVarSpec {
        panel: balanced().panel,
        observed_names: vec!["rate".into()],
        observed: vec![vec![1.], vec![-1.], vec![2.], vec![4.]],
        lags: 1,
        horizon: 1,
        method: FactorVarMethod::TwoStep,
    };
    assert!(factor_var(&spec).is_err());
    spec.method = FactorVarMethod::Gibbs {
        seed: 1,
        draws: usize::MAX,
        burn: 10,
        tightness: 1.,
    };
    assert!(factor_var(&spec).is_err());
    spec.method = FactorVarMethod::Variational {
        quantiles: vec![0.5],
        iterations: 10,
        tolerance: 1e-5,
        scale: 0.,
    };
    assert!(factor_var(&spec).is_err());
    spec.observed.remove(0);
    assert!(factor_var(&spec).is_err());
}
