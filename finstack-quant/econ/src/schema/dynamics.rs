//! Dated response example for the shared autoregression. Three successive innovation rows
//! apply a unit shock on impact and no additional shocks thereafter.

pub(super) fn spec() -> crate::DynamicsSpec {
    crate::DynamicsSpec {
        policy: crate::PolicySpec::new(super::model::spec()),
        horizon: 3,
        initial: None,
        innovations: vec![vec![1.], vec![0.], vec![0.]],
        dates: None,
    }
}
