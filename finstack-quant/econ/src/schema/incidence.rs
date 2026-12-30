//! Incidence example for the shared production network. The request evaluates zero, half
//! and full shock scales with an explicit differentiation step.

pub(super) fn spec() -> crate::IncidenceSpec {
    crate::IncidenceSpec {
        network: super::network::spec(),
        scales: vec![0., 0.5, 1.],
        full: false,
        step: 0.001,
    }
}
