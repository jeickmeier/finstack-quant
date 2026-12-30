pub(super) fn tvp_var() -> crate::TvpVarSpec {
    crate::TvpVarSpec {
        model: crate::VarSpec {
            names: vec!["growth".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        x: vec![1., 0., 2., 1., 3., 1., 2.],
        training: 4,
        coefficients: None,
        volatility: None,
        response_dates: vec![4, 6],
        stability: crate::TvpStability::Terminal,
        seed: 321,
        burn_in: 0,
        thin: 1,
        draws: 4,
        retain_draws: false,
    }
}
