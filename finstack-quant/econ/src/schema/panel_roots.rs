//! Balanced panel unit root example. Rows represent four named series and columns span
//! twelve periods. The IPS regressions include an intercept and no lagged differences.

pub(super) fn panel_roots() -> crate::PanelRootSpec {
    crate::PanelRootSpec {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        periods: (1..=12).collect(),
        levels: vec![
            vec![1., 3., 2., 4., 7., 8., 6., 5., 9., 7., 8., 12.],
            vec![5., 6., 2., 4., 3., 1., 8., 7., 5., 9., 10., 7.],
            vec![9., 8., 6., 2., 1., 3., 5., 7., 6., 4., 6., 1.],
            vec![2., 3., 1., 4., 7., 9., 6., 8., 4., 3., 7., 8.],
        ],
        method: crate::PanelRootMethod::Ips,
        regression: crate::AdfRegression::Constant,
        lags: 0,
        factors: 0,
        replications: 39,
        seed: 123,
    }
}
