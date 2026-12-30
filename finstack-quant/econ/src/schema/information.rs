//! Gaussian information example with a scalar prior of variance four. The one-bit budget
//! constrains the signal under unit quadratic loss.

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
