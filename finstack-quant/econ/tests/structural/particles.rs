//! Particle filtering tests keep missing dates in the transition path and check nonlinear
//! propagation.
//! Independent Gaussian and discrete-prior references in reference/particles.md.

use finstack_quant_econ::{
    ModelEquation, ModelOp, ModelSpec, ModelVariable, ParticleModel, ParticleSpec, PolicySpec,
    particle_filter, smc_squared, tempered_smc,
};

fn model(rho: f64, sigma: f64, prior: f64) -> ParticleModel {
    use ModelOp::{Constant, Current, Lag, Mul, Shock, Sub};
    let law = ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            ..Default::default()
        })
        .shock("e")
        .equation(ModelEquation {
            label: "law".into(),
            residual: vec![
                Current("x".into()),
                Lag("x".into()),
                Constant(rho),
                Mul,
                Sub,
                Shock("e".into()),
                Constant(sigma),
                Mul,
                Sub,
            ],
            ..Default::default()
        });
    ParticleModel {
        policy: PolicySpec::new(law),
        prior,
    }
}

fn request() -> ParticleSpec {
    ParticleSpec {
        models: vec![model(0.8, 0.3, 1.)],
        order: 1,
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

fn close(actual: f64, target: f64, tolerance: f64) {
    assert!((actual - target).abs() <= tolerance, "{actual} vs {target}");
}

#[test]
fn gaussian_filter_matches_kalman_through_missing_date() {
    let spec = ParticleSpec {
        particles: 16384,
        max_particles: 16384,
        ..request()
    };
    let fit = particle_filter(&spec).unwrap();
    close(fit.log_evidence, -0.7044187413174111, 0.025);
    close(fit.stages[0].filtered, 0.072, 0.015);
    close(fit.stages[1].predicted, 0.0576, 0.015);
    close(fit.stages[1].filtered, 0.0576, 0.015);
    close(fit.stages[1].log_increment, 0., 1e-14);
    close(fit.stages[2].filtered, -0.029428451619261477, 0.015);
    assert!(!fit.unreliable);
}

#[test]
fn quadratic_transition_preserves_the_second_order_term() {
    use ModelOp::{Constant, Lag, Mul, Pow, Sub};
    let mut nonlinear = model(0.8, 0., 1.);
    nonlinear.policy.model.equations[0].residual.extend([
        Lag("x".into()),
        Pow(2.),
        Constant(0.1),
        Mul,
        Sub,
    ]);
    let spec = ParticleSpec {
        models: vec![nonlinear],
        order: 2,
        initial: vec![1.],
        observations: vec![Some(0.6)],
        ..request()
    };
    let fit = particle_filter(&spec).unwrap();
    close(fit.stages[0].filtered, 0.9, 1e-12);
    close(fit.log_evidence, -0.2838978013305179, 1e-12);
}

#[test]
fn chronological_and_tempered_evidence_match_exact_discrete_mixture() {
    let mut spec = ParticleSpec {
        models: vec![model(0.8, 0., 0.6), model(0.4, 0., 0.4)],
        initial: vec![1.],
        replicates: 4,
        resample_fraction: 0.1,
        ..request()
    };
    let nested = smc_squared(&spec).unwrap();
    spec.temperatures = vec![0.25, 0.5, 0.75, 1.];
    let tempered = tempered_smc(&spec).unwrap();
    assert_eq!(nested.stages.len(), 3);
    assert_eq!(tempered.stages.len(), 4);
    for fit in [nested, tempered] {
        close(fit.log_evidence, -0.9598815675922757, 1e-12);
        close(fit.posterior[0], 0.15697171347193856, 1e-12);
        close(fit.posterior[1], 0.8430282865280614, 1e-12);
        close(fit.prior_overlap, 0.5569717134719386, 1e-12);
        assert!(fit.stages.iter().all(|s| !s.resampled));
    }
}

#[test]
fn delayed_acceptance_and_adaptive_exchange_replay() {
    let spec = ParticleSpec {
        models: vec![model(0.8, 0.1, 0.5), model(-0.8, 0.1, 0.5)],
        initial: vec![1.],
        observations: vec![Some(0.8), Some(0.5)],
        particles: 8,
        max_particles: 32,
        replicates: 16,
        resample_fraction: 1.,
        delayed_acceptance: true,
        ..request()
    };
    let fit = smc_squared(&spec).unwrap();
    assert_eq!(fit, smc_squared(&spec).unwrap());
    assert!(fit.stages[0].resampled);
    assert!(fit.stages[0].screened > 0);
    assert!(fit.stages[0].accepted > 0);
    assert_eq!(fit.stages[0].particles, 16);
    assert_eq!(fit.stages[1].particles, 32);
}

#[test]
fn rejects_bad_axes_counts_powers_and_collapsed_weights() {
    let mut spec = request();
    spec.observable = "unknown".into();
    assert!(particle_filter(&spec).is_err());
    spec = request();
    spec.measurement_std = 0.;
    assert!(particle_filter(&spec).is_err());
    spec = request();
    spec.scale = -1.;
    assert!(particle_filter(&spec).is_err());
    spec = request();
    spec.max_particles = usize::MAX;
    assert!(smc_squared(&spec).is_err());
    spec = request();
    spec.temperatures = vec![0.7, 0.3, 1.];
    assert!(tempered_smc(&spec).is_err());
    spec = request();
    spec.observations = vec![Some(f64::MAX)];
    assert!(
        particle_filter(&spec)
            .unwrap_err()
            .to_string()
            .contains("collapsed")
    );
    spec = request();
    spec.models[0].prior = 0.9;
    assert!(smc_squared(&spec).is_err());
}
