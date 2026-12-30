//! Shock recovery for the shared scalar autoregression. The state is observed in levels
//! without added measurement variance and the projection uses one lag.

pub(super) fn spec() -> crate::RecoverySpec {
    crate::RecoverySpec {
        policy: crate::PolicySpec::new(super::model::spec()),
        observables: vec!["x".into()],
        differences: false,
        measurement_variance: None,
        subset_size: None,
        horizon: 3,
        lags: 1,
    }
}
