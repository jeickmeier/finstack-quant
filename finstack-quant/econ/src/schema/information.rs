//! A scalar prior and a one-bit Gaussian signal.
pub(super) fn spec() -> crate::InformationSpec {
    crate::InformationSpec::Gaussian {
        prior: vec![vec![4.]],
        loss: vec![vec![1.]],
        budget: crate::InformationBudget::Bits(1.),
        transition: None,
        discount: None,
        target: None,
    }
}
