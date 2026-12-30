//! Examples for smoothed median factors and a factor VAR. Each extracts one factor from
//! three columns. The VAR keeps observed series in a separate matrix.

use crate::{
    FactorPanelData, FactorQuantileSolver, FactorSmoothingKernel, FactorVarMethod, FactorVarSpec,
    QuantileFactorsSpec,
};
pub(super) fn quantile_factors() -> QuantileFactorsSpec {
    QuantileFactorsSpec {
        panel: FactorPanelData {
            names: vec!["x".into(), "y".into(), "z".into()],
            values: vec![
                vec![-3., -6., -9.],
                vec![-2., -4., -6.],
                vec![-1., -2., -3.],
                vec![1., 2., 3.],
                vec![2., 4., 6.],
                vec![3., 6., 9.],
            ],
            rank: 1,
        },
        quantiles: vec![0.5],
        solver: FactorQuantileSolver::Smooth {
            kernel: FactorSmoothingKernel::Gaussian,
        },
        iterations: 10,
        tolerance: 1e-6,
        bandwidth: 0.5,
        hac_lags: 0,
        covariates: None,
        block_test: None,
        growth: None,
    }
}
pub(super) fn factor_var() -> FactorVarSpec {
    FactorVarSpec {
        panel: FactorPanelData {
            names: vec!["x".into(), "y".into(), "w".into()],
            values: vec![
                vec![1., 5., 0.],
                vec![-1., 0., -5.],
                vec![2., 5., 5.],
                vec![2., 3., 7.],
                vec![-2., -3., -7.],
                vec![3., 8., 7.],
                vec![-1., -2., -3.],
                vec![1., 5., 0.],
                vec![-3., -8., -7.],
                vec![2., 5., 5.],
                vec![0., 0., 0.],
                vec![2., 4., 6.],
            ],
            rank: 1,
        },
        observed_names: vec!["z".into()],
        observed: vec![
            vec![3.],
            vec![2.],
            vec![1.],
            vec![-1.],
            vec![1.],
            vec![2.],
            vec![0.],
            vec![3.],
            vec![-2.],
            vec![1.],
            vec![0.],
            vec![0.],
        ],
        lags: 1,
        horizon: 1,
        method: FactorVarMethod::TwoStep,
    }
}
