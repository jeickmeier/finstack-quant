//! Independent controls for factor regressions, Bayesian paths and projected dynamics.

use finstack_quant_econ::{
    FactorPanelData, FactorQuantileSolver, FactorSmoothingKernel, FactorVarMethod, FactorVarSpec,
    QuantileFactorsSpec, factor_var, quantile_factors,
};

type Matrix = Vec<Vec<f64>>;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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
