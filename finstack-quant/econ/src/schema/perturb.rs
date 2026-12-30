//! Third-order policy perturbation example. A single path with explicit zero innovations
//! isolates the response to the supplied unit impulse.

use crate::PerturbationSpec;

pub(super) fn spec() -> PerturbationSpec {
    PerturbationSpec {
        policy: super::policy::spec(),
        order: 3,
        scale: 1.,
        initial: None,
        impulse: vec![1.],
        horizon: 3,
        paths: 1,
        seed: 42,
        innovations: Some(vec![0., 0., 0.]),
    }
}
