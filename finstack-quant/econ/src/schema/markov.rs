//! Two-regime filtering example with fixed parameters. A single observation has a
//! likelihood ratio of three under equal initial probabilities and a common variance.

pub(super) fn markov_switching() -> crate::SwitchingSpec {
    crate::SwitchingSpec {
        y: vec![0.],
        names: vec![],
        x: vec![],
        periods: None,
        regimes: 2,
        lags: 0,
        switching_variance: false,
        switching_ar: false,
        initial: Some(vec![0.5, 0.5]),
        train_rows: None,
        forecast: None,
        parameters: Some(crate::SwitchingParameters {
            coefficients: vec![vec![0.], vec![1.]],
            ar: vec![],
            variances: vec![0.45511961331341866],
            transition: vec![vec![0.9, 0.1], vec![0.2, 0.8]],
        }),
    }
}
