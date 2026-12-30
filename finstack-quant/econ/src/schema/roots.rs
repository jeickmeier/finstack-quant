//! Phillips–Perron unit root example with a constant. The test uses bandwidth two, a fixed
//! simulation seed and a 5% significance level.

pub(super) fn unit_root() -> crate::RootSpec {
    crate::RootSpec {
        y: vec![2., 1., 3., 2., 4., 5., 3., 4., 2., 5., 4., 7.],
        periods: None,
        method: crate::RootMethod::PhillipsPerron,
        regression: crate::AdfRegression::Constant,
        lags: 0,
        lag_search: None,
        bandwidth: Some(2),
        season: None,
        seasonal_dummies: None,
        breaks: None,
        shift: None,
        trim: None,
        frequency: None,
        max_frequency: None,
        simulations: 39,
        seed: 107,
        level: 0.05,
    }
}
