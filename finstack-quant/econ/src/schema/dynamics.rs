//! One unit of news and two dates without additional innovations.
pub(super) fn spec() -> crate::DynamicsSpec {
    crate::DynamicsSpec {
        policy: crate::PolicySpec::new(super::model::spec()),
        horizon: 3,
        initial: None,
        innovations: vec![vec![1.], vec![0.], vec![0.]],
        dates: None,
    }
}
