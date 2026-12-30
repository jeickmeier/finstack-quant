//! Structural VAR and posterior summary examples. Recursive identification orders output
//! before the rate and the summary pairs each response draw with its log densities.

pub(super) fn identify() -> crate::IdentificationSpec {
    crate::IdentificationSpec {
        spec: crate::VarSpec {
            names: vec!["output".into(), "rate".into()],
            lags: 1,
            intercept: false,
            horizon: 1,
        },
        coefficients: vec![0.4, 0.2, 0., 0.5],
        covariance: vec![4., 2., 2., 2.],
        innovations: None,
        periods: None,
        method: crate::IdentificationMethod::Cholesky,
    }
}

pub(super) fn summarize_shocks() -> crate::ShockSummarySpec {
    crate::ShockSummarySpec {
        draws: vec![
            crate::ShockDraw {
                responses: vec![vec![1., 2.], vec![2., 1.]],
                log_density: vec![0., -1.],
            },
            crate::ShockDraw {
                responses: vec![vec![3., 4.], vec![4., 3.]],
                log_density: vec![-2., -3.],
            },
        ],
        level: 0.5,
    }
}
