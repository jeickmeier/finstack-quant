//! Simulation checks track cluster labels, threshold effects and the behavior of invalid
//! instruments.
//! Unmodified economic draws compared with independent references in reference/generators.md.
#[path = "generators_batch.rs"]
mod batch;
#[path = "generators_time.rs"]
mod time;
#[path = "generators_vector.rs"]
mod vector;

use finstack_quant_econ::{
    CrossOutcome as Outcome, FactorDesign, GeneratorDesign as Design, GeneratorFit,
    GeneratorSource as Source, GeneratorSpec, ModelEquation, ModelOp, ModelSpec, ModelVariable,
    PolicySpec, generate_sample,
};

fn fixed(design: Design, innovations: Vec<Vec<f64>>) -> GeneratorSpec {
    GeneratorSpec {
        design,
        observations: innovations.len(),
        burn_in: 0,
        source: Source::Fixed { innovations },
        mask: None,
    }
}

fn cross(outcome: Outcome, z: Vec<Vec<f64>>) -> GeneratorFit {
    let spec = fixed(
        Design::Cross {
            beta: vec![0., 1.],
            outcome,
        },
        z,
    );
    generate_sample(&spec).unwrap()
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

#[test]
fn additive_designs_preserve_cluster_identity_and_threshold_effects() {
    let ordinary = cross(Outcome::Ols, vec![vec![2., -1.]]);
    assert_eq!(ordinary.values[0], vec![Some(1.), Some(2.)]);
    let robust = cross(Outcome::Hc, vec![vec![-2., 1.]]);
    assert_eq!(robust.values[0][0], Some(0.5));
    let q = cross(Outcome::Quantile { probability: 0.5 }, vec![vec![1., 2.]]);
    assert_eq!(q.values[0][0], Some(4.));
    let cluster = cross(
        Outcome::Cluster { size: 2, rho: 1. },
        vec![vec![2., 4., 3.], vec![-2., 2., -2.]],
    );
    assert_eq!(cluster.values[0], vec![Some(5.), Some(2.), Some(0.)]);
    assert_eq!(cluster.values[1], vec![Some(1.), Some(-2.), Some(0.)]);
    let jump = cross(
        Outcome::Discontinuity {
            cutoff: 1.,
            effect: -2.,
        },
        vec![vec![1., 0.]],
    );
    assert_eq!(jump.values[0], vec![Some(-1.), Some(1.), Some(1.)]);
}

#[test]
fn invalid_instruments_have_nonzero_population_moments() {
    let fit = cross(
        Outcome::Iv {
            first_stage: vec![2., 1.],
            direct: vec![0., 0.5],
            rho: 1.,
        },
        vec![vec![1., 0., 2., -1.]],
    );
    assert_eq!(
        fit.values[0],
        vec![Some(4.5), Some(4.), Some(2.), Some(-1.)]
    );
    assert_eq!(fit.truth["instrument_moments"], vec![0., 0.5]);
}

#[test]
fn binary_probabilities_and_analytic_marginal_effects() {
    let fit = cross(Outcome::Logit, vec![vec![0., 1.], vec![0., -1.]]);
    assert_eq!(fit.values[0][0], Some(0.));
    assert_eq!(fit.values[1][0], Some(1.));
    assert_eq!(fit.truth["ame"], vec![0., 0.25]);
    close(fit.truth["population_ame"][1], 0.20662096414190706, 1e-13);
    let probit = cross(Outcome::Probit, vec![vec![0., -1.]]);
    close(probit.truth["ame"][1], 0.3989422804014327, 1e-14);
    close(
        probit.truth["population_ame"][1],
        0.28209479177387814,
        1e-14,
    );
    let steep = generate_sample(&fixed(
        Design::Cross {
            beta: vec![1., 5.],
            outcome: Outcome::Logit,
        },
        vec![vec![0., 0.]],
    ))
    .unwrap();
    close(steep.truth["population_ame"][1], 0.36909568549197463, 1e-13);
    let extreme = cross(Outcome::Logit, vec![vec![43., 9.], vec![44., 9.]]);
    assert_eq!(extreme.values[0][0], Some(0.));
    assert_eq!(extreme.values[1][0], Some(1.));
    let extreme = cross(Outcome::Probit, vec![vec![10., 9.]]);
    assert_eq!(extreme.values[0][0], Some(1.));
    let ordered = cross(
        Outcome::Ordered {
            cutpoints: vec![-1., 1.],
        },
        vec![vec![2., 0.]],
    );
    assert_eq!(ordered.values[0][0], Some(2.));
    let multi = cross(
        Outcome::Multinomial {
            additional: vec![vec![2., 0.]],
        },
        vec![vec![1., 0., 0., 0.]],
    );
    assert_eq!(multi.values[0][0], Some(2.));
}

#[test]
fn count_quantiles_and_nonrandom_observation_masks() {
    let poisson = cross(Outcome::Poisson, vec![vec![0., 1.]]);
    let negative = cross(Outcome::NegativeBinomial { size: 2. }, vec![vec![0., 1.]]);
    assert_eq!(poisson.values[0][0], Some(2.));
    assert_eq!(negative.values[0][0], Some(2.));
    let tobit = cross(Outcome::Tobit { floor: 0. }, vec![vec![1., -2.]]);
    assert_eq!(tobit.values[0][0], Some(0.));
    let truncated = cross(Outcome::Truncated { floor: 0. }, vec![vec![1., -2.]]);
    assert_eq!(truncated.values[0][0], None);
    assert_eq!(truncated.truth["latent"], vec![-1.]);
    let selected = cross(
        Outcome::Heckman {
            selection: vec![0., 0., 1.],
            rho: 0.,
        },
        vec![vec![1., 2., -1., 0.], vec![1., 2., 1., 0.]],
    );
    assert_eq!(selected.values[0][0], None);
    assert_eq!(selected.values[1][0], Some(3.));
    assert_eq!(selected.truth["latent"], vec![3., 3.]);
}

#[test]
fn panel_dynamics_staggered_pretrends_and_poor_overlap() {
    let panel = generate_sample(&fixed(
        Design::Panel {
            periods: 2,
            beta: [0., 1.],
            mundlak: 1.,
            persistence: 0.5,
            serial: 0.5,
            common_std: 1.,
        },
        vec![vec![1., 0., 1., 2.], vec![3., 0., 0., 0.]],
    ))
    .unwrap();
    assert_eq!(panel.values[0][3], Some(6.));
    assert_eq!(panel.values[1][3], Some(9.));
    let did = generate_sample(&fixed(
        Design::Staggered {
            cohorts: vec![2, 0],
            effects: vec![vec![2., 4.], vec![]],
            pretrend: 0.5,
            slope: 1.,
        },
        vec![vec![0.; 4]; 6],
    ))
    .unwrap();
    assert_eq!(did.values[0][5], Some(-0.5));
    assert_eq!(did.truth["att"], vec![3.]);
    assert_eq!(did.truth["att_by_event"], vec![2., 4.]);
    assert_eq!(did.values[5][5], Some(0.));
    let ps = generate_sample(&fixed(
        Design::Propensity {
            assignment: vec![0., 15.],
            outcome: vec![2., 1.],
            effect: 3.,
        },
        vec![vec![1., 0., 0.]],
    ))
    .unwrap();
    close(ps.truth["propensity"][0], 0.999999694097773, 1e-14);
    assert_eq!(ps.values[0][0], Some(6.));
}

#[test]
fn mixed_frequency_factor_aggregation_preserves_monthly_truth() {
    let design = Design::Factors(FactorDesign {
        transition: vec![vec![0.]],
        impact: None,
        loadings: vec![vec![1.], vec![1.]],
        lagged: None,
        log_scale: None,
        persistence: 0.,
        std: 0.,
        quantile: Some(0.5),
        degrees: None,
        quarterly: 1,
    });
    let mut spec = fixed(
        design,
        vec![
            vec![1., 0., 0.],
            vec![2., 0., 0.],
            vec![3., 0., 0.],
            vec![4., 0., 0.],
            vec![5., 0., 0.],
            vec![6., 0., 0.],
        ],
    );
    spec.mask = Some(vec![vec![false, true]; 6]);
    let fit = generate_sample(&spec).unwrap();
    assert_eq!(fit.values[2], vec![None, None]);
    assert_eq!(fit.values[5], vec![None, Some(36.)]);
    assert_eq!(fit.truth["quantile"][10], 6.);
    assert_eq!(fit.truth["monthly"][11], 6.);
}

#[test]
fn multivariate_volatility_and_policy_draw_scales() {
    let spec = fixed(
        Design::MultivariateGarch {
            impact: vec![vec![1., 0.], vec![0., 1.]],
            omega: vec![0.5, 0.5],
            alpha: 0.25,
            beta: 0.25,
        },
        vec![vec![1., 0.], vec![2., -1.]],
    );
    let fit = generate_sample(&spec).unwrap();
    assert_eq!(fit.truth["variance"], vec![1., 1., 1., 0.75]);
    close(fit.values[1][1].unwrap(), -0.8660254037844386, 1e-14);
    let draw = generate_sample(&fixed(
        Design::PolicyEffects {
            effects: vec![0., 1., 2.],
            std: 2.,
            correlation: -1.,
        },
        vec![vec![1., 0., 0.]],
    ))
    .unwrap();
    assert_eq!(draw.values[0], vec![Some(2.), Some(-1.), Some(4.)]);
}

#[test]
fn structural_signals_include_only_declared_measurement_terms() {
    use ModelOp::{Constant, Current, Lag, Mul, Shock, Sub};
    let model = ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            ..Default::default()
        })
        .shock("e")
        .equation(ModelEquation {
            label: "state".into(),
            residual: vec![
                Current("x".into()),
                Lag("x".into()),
                Constant(0.5),
                Mul,
                Sub,
                Shock("e".into()),
                Sub,
            ],
            ..Default::default()
        });
    let spec = fixed(
        Design::Structural {
            policy: Box::new(PolicySpec::new(model)),
            order: 1,
            scale: 1.,
            initial: vec![0.],
            observables: vec!["x".into()],
            trends: vec![2.],
            measurement_std: vec![0.5],
        },
        vec![vec![2., 1.], vec![0., -1.]],
    );
    let fit = generate_sample(&spec).unwrap();
    close(fit.truth["states"][1], 1., 1e-12);
    close(fit.truth["signal"][1], 3., 1e-12);
    close(fit.values[1][0].unwrap(), 2.5, 1e-12);
}

#[test]
fn burn_in_replay_index_and_masks_are_independent() {
    let mut spec = fixed(
        Design::Hac { rho: 0.5 },
        vec![vec![1.], vec![0.], vec![-1.]],
    );
    spec.observations = 2;
    spec.burn_in = 1;
    spec.mask = Some(vec![vec![false], vec![true]]);
    let fit = generate_sample(&spec).unwrap();
    assert_eq!(fit.values, vec![vec![None], vec![Some(-0.75)]]);
    assert_eq!(fit.truth["long_run_variance"], vec![4.]);
    spec.source = Source::Seeded {
        seed: "18446744073709551615".into(),
        replicate: 1_234_567,
    };
    let seeded = generate_sample(&spec).unwrap();
    close(seeded.innovations[0][0], -2.544124294232863, 1e-13);
    close(seeded.innovations[1][0], -0.36245517382735193, 1e-13);
    close(seeded.innovations[2][0], 0.10599935216400727, 1e-13);
    assert_eq!(seeded, generate_sample(&spec).unwrap());
    spec.source = Source::Fixed {
        innovations: seeded.innovations.clone(),
    };
    assert_eq!(generate_sample(&spec).unwrap().values, seeded.values);
}

#[test]
fn bad_seeds_wrong_width_and_oversize_jobs_fail() {
    let mut spec = fixed(Design::Hac { rho: 0.5 }, vec![vec![0., 1.]]);
    assert!(generate_sample(&spec).is_err());
    spec.source = Source::Seeded {
        seed: "18446744073709551616".into(),
        replicate: 1,
    };
    assert!(generate_sample(&spec).is_err());
    spec.observations = usize::MAX;
    spec.burn_in = 1;
    assert!(generate_sample(&spec).is_err());
}

#[test]
fn companion_factors_keep_lagged_signals_and_student_quantiles() {
    let design = Design::Factors(FactorDesign {
        transition: vec![vec![0.5, 0.], vec![1., 0.]],
        impact: Some(vec![vec![1.], vec![0.]]),
        loadings: vec![vec![1., 0.]],
        lagged: Some(vec![vec![0., 1.]]),
        log_scale: Some(vec![vec![0., 0.]]),
        persistence: 0.,
        std: 1.,
        degrees: Some(5.),
        quantile: Some(0.95),
        quarterly: 0,
    });
    let fit = generate_sample(&fixed(
        design,
        vec![vec![1., 1.], vec![0., 0.], vec![0., 0.]],
    ))
    .unwrap();
    assert_eq!(fit.truth["factors"], vec![1., 0., 0.5, 1., 0.25, 0.5]);
    assert_eq!(fit.truth["common"], vec![1., 0.5, 1.25]);
    close(fit.truth["idiosyncratic"][0], 0.860_194_696_769_153, 2e-8);
    close(fit.truth["quantile"][0], 2.5608497583442285, 2e-8);
}
