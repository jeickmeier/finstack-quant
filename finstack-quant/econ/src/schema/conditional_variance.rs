//! Conditional variance example with a fixed Gaussian GARCH(1,1) recursion. One observation
//! updates the initial variance before the two-step forecast.

pub(super) fn conditional_variance() -> crate::ConditionalVarianceSpec {
    crate::ConditionalVarianceSpec {
        y: vec![3.],
        periods: None,
        mean: 0.,
        initial_variance: 2.,
        omega: 0.2,
        model: crate::VarianceModel::Garch {
            alpha: vec![0.1],
            beta: vec![0.7],
        },
        distribution: crate::VarianceLaw::Normal,
        estimation: None,
        horizon: 2,
        news: vec![0., 3., -3.],
        seed: 0,
        paths: 4096,
    }
}
