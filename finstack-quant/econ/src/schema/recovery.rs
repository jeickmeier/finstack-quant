//! A directly observed scalar autoregression.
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
