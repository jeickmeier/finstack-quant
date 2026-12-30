//! Bayesian VAR request with one series, one lag and no intercept. The short seeded chain
//! illustrates a two-step forecast with posterior summaries and no retained draws.

pub(super) fn bayesian_var() -> crate::BayesianVarSpec {
    crate::BayesianVarSpec {
        x: vec![1., 1., 0., 0., 1.],
        model: crate::VarSpec {
            names: vec!["y".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        prior: crate::BayesianVarPrior::Diffuse,
        sampler: crate::BayesianVarSampler::Direct,
        seed: 314,
        draws: 8,
        chains: 1,
        burn_in: 0,
        thin: 1,
        retain_draws: false,
        stable_only: false,
        calibration: None,
        identification: Some(crate::IdentificationMethod::Cholesky),
    }
}
