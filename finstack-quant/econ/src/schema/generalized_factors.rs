//! Generalized factor example with two proportional series in their original units. A
//! single common component supports the one-step forecast.

pub(super) fn generalized_factors() -> crate::GeneralizedFactorsSpec {
    crate::GeneralizedFactorsSpec {
        names: vec!["a".into(), "b".into()],
        values: vec![
            vec![Some(-1.), Some(-2.)],
            vec![Some(0.), Some(0.)],
            vec![Some(1.), Some(2.)],
            vec![Some(0.), Some(0.)],
            vec![Some(-1.), Some(-2.)],
            vec![Some(0.), Some(0.)],
            vec![Some(1.), Some(2.)],
        ],
        periods: None,
        rank: 1,
        bandwidth: 1,
        standardize: false,
        integrated: false,
        local_window: None,
        band: None,
        history: None,
        auto_window: None,
        cointegration: None,
        block_lags: None,
        static_rank: None,
        rank_test: None,
        horizon: 1,
    }
}
