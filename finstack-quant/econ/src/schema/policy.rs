//! Default policy solution request for the shared one-state autoregression. Perturbation
//! and particle examples reuse this specification.

pub(super) fn spec() -> crate::PolicySpec {
    crate::PolicySpec::new(super::model::spec())
}
