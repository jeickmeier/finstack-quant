//! Particle filter example for one policy with a second-order approximation. The middle
//! date has no measurement and stays in the observation grid.

pub(super) fn spec() -> crate::ParticleSpec {
    crate::ParticleSpec {
        models: vec![crate::ParticleModel {
            policy: super::policy::spec(),
            prior: 1.,
        }],
        order: 2,
        scale: 1.,
        initial: vec![0.],
        observable: "x".into(),
        observations: vec![Some(0.2), None, Some(-0.1)],
        measurement_std: 0.4,
        particles: 64,
        max_particles: 64,
        replicates: 1,
        resample_fraction: 0.5,
        delayed_acceptance: false,
        temperatures: vec![1.],
        seed: 1729,
    }
}
