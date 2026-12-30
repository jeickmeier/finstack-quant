//! Batch simulation tests compare indexed paths with standalone streams and retain the
//! failing replication index.
//! Independent PCG64 controls and coverage protocol in reference/generators.md.
use super::{Design, Outcome, Source, close};
use finstack_quant_econ::{
    Covariance, GeneratorBatchSpec, GeneratorSpec, LinearSpec, generate_batch, generate_sample,
    linear,
};

fn indexed() -> GeneratorBatchSpec {
    GeneratorBatchSpec {
        sample: GeneratorSpec {
            design: Design::Hac { rho: 0.5 },
            observations: 2,
            burn_in: 0,
            source: Source::Seeded {
                seed: "18446744073709551615".into(),
                replicate: 1_234_567,
            },
            mask: None,
        },
        replications: 3,
        chunk_size: 2,
    }
}

#[test]
fn consecutive_indices_reproduce_standalone_streams_and_numpy_pairs() {
    let mut spec = indexed();
    let batch = generate_batch(&spec).unwrap();
    assert_eq!(batch.failed, 0);
    assert_eq!(batch.outcomes.len(), 3);
    assert_eq!(batch.seed, "18446744073709551615");
    for (entry, (index, first, second)) in batch.outcomes.iter().zip([
        (1_234_567, -2.544124294232863, -0.36245517382735193),
        (1_234_568, -1.0881197815209869, 1.5417047569067535),
        (1_234_569, 1.1188575611885438, 0.041180715488093586),
    ]) {
        assert_eq!(entry.replicate, index);
        assert!(entry.error.is_none());
        let path = entry.sample.as_ref().unwrap();
        close(path.innovations[0][0], first, 1e-13);
        close(path.innovations[1][0], second, 1e-13);
        spec.sample.source = Source::Seeded {
            seed: batch.seed.clone(),
            replicate: index,
        };
        assert_eq!(path, &generate_sample(&spec.sample).unwrap());
    }
}

#[test]
fn indexed_failures_keep_later_paths_in_place() {
    let mut spec = indexed();
    spec.sample.design = Design::PolicyEffects {
        effects: vec![0.],
        std: 1e308,
        correlation: 0.,
    };
    spec.sample.observations = 1;
    let batch = generate_batch(&spec).unwrap();
    assert_eq!(batch.failed, 1);
    assert_eq!(batch.outcomes.len(), 3);
    let failed = &batch.outcomes[0];
    assert_eq!(failed.replicate, 1_234_567);
    assert!(failed.sample.is_none());
    assert!(failed.error.as_deref().unwrap().contains("nonfinite"));
    for (path, expected) in batch.outcomes[1..]
        .iter()
        .zip([-1.0881197815209869, 1.1188575611885438])
    {
        assert!(path.error.is_none());
        close(
            path.sample.as_ref().unwrap().innovations[0][0],
            expected,
            1e-13,
        );
    }
    spec.chunk_size = 1;
    assert_eq!(generate_batch(&spec).unwrap(), batch);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn schedule_and_chunk_boundaries_do_not_change_the_retained_law() {
    let mut spec = indexed();
    spec.replications = 37;
    spec.sample.burn_in = 1;
    spec.sample.mask = Some(vec![vec![false], vec![true]]);
    let run = |threads, chunk_size| {
        let request = GeneratorBatchSpec {
            chunk_size,
            ..spec.clone()
        };
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| generate_batch(&request).unwrap())
    };
    let serial = run(1, 1);
    assert_eq!(serial, run(2, 5));
    assert_eq!(serial, run(4, 37));
    let path = serial.outcomes[0].sample.as_ref().unwrap();
    assert_eq!(path.burn_in, 1);
    assert_eq!(path.values[0], [None]);
    close(path.innovations[2][0], 0.10599935216400727, 1e-13);
}

#[test]
fn stream_end_is_inclusive_and_batch_controls_are_checked_before_work() {
    let mut spec = indexed();
    spec.sample.source = Source::Seeded {
        seed: "18446744073709551615".into(),
        replicate: 4_294_967_294,
    };
    assert!(generate_batch(&spec).is_err());
    spec.replications = 2;
    let fit = generate_batch(&spec).unwrap();
    assert_eq!(fit.outcomes[1].replicate, u32::MAX);
    close(
        fit.outcomes[1].sample.as_ref().unwrap().innovations[0][0],
        -0.00953344528803417,
        1e-13,
    );
    for chunk_size in [0, 3] {
        assert!(
            generate_batch(&GeneratorBatchSpec {
                chunk_size,
                ..spec.clone()
            })
            .is_err()
        );
    }
    spec.replications = 0;
    assert!(generate_batch(&spec).is_err());
    spec = indexed();
    spec.sample.source = Source::Fixed {
        innovations: vec![vec![0.], vec![1.]],
    };
    assert!(generate_batch(&spec).is_err());
    spec = indexed();
    spec.sample.design = Design::Hac { rho: 1. };
    assert!(generate_batch(&spec).is_err());
}

#[test]
fn tiny_chunks_do_not_bypass_design_work_or_storage_bounds() {
    let mut spec = indexed();
    spec.sample.design = Design::Cross {
        beta: vec![1., 0.5],
        outcome: Outcome::NegativeBinomial { size: 2. },
    };
    spec.chunk_size = 1;
    spec.sample.observations = 100;
    spec.replications = 2000;
    assert!(
        generate_batch(&spec)
            .unwrap_err()
            .to_string()
            .contains("work limit")
    );
    spec.sample.design = Design::Hac { rho: 0.5 };
    spec.sample.observations = 10_000;
    assert!(
        generate_batch(&spec)
            .unwrap_err()
            .to_string()
            .contains("workspace")
    );
}

#[test]
fn gaussian_linear_intervals_cover_both_population_coefficients() {
    let spec = GeneratorBatchSpec {
        sample: GeneratorSpec {
            design: Design::Cross {
                beta: vec![1., 0.5],
                outcome: Outcome::Ols,
            },
            observations: 32,
            burn_in: 0,
            mask: None,
            source: Source::Seeded {
                seed: "20261230".into(),
                replicate: 0,
            },
        },
        replications: 2000,
        chunk_size: 64,
    };
    let model = LinearSpec {
        intercept: true,
        names: vec!["x1".into()],
        covariance: Covariance::Classical,
        level: 0.95,
        weights: None,
        periods: None,
        clusters: None,
        other_clusters: None,
    };
    let batch = generate_batch(&spec).unwrap();
    assert_eq!(batch.failed, 0);
    assert_eq!(batch.outcomes.len(), 2000);
    let mut bands = Vec::new();
    for outcome in batch.outcomes {
        let path = outcome.sample.unwrap();
        let (y, x): (Vec<_>, Vec<_>) = path
            .values
            .iter()
            .map(|row| (row[0].unwrap(), row[1].unwrap()))
            .unzip();
        let fit = linear(&x, &y, &model).unwrap();
        bands.push((fit.lower, fit.upper));
    }
    // R exact binomial quantiles with the stated family error budget.
    for (term, truth, reference) in [(0, 1., 1880), (1, 0.5, 1924)] {
        let hits = bands
            .iter()
            .filter(|(lo, hi)| {
                let bounds = lo[term].unwrap()..=hi[term].unwrap();
                bounds.contains(&truth)
            })
            .count();
        // Independent NumPy streams and R lm intervals, in addition to the
        // prespecified statistical acceptance range.
        assert_eq!(hits, reference);
        assert!(
            (1872..=1926).contains(&hits),
            "coefficient {term}: {hits} hits"
        );
    }
}

#[test]
fn sign_randomization_has_its_exact_discrete_size() {
    use finstack_quant_econ::{WildClusterSpec, WildWeights, wild_cluster};
    let mut spec = indexed();
    spec.sample.source = Source::Seeded {
        seed: "20261231".into(),
        replicate: 0,
    };
    spec.sample.design = Design::Hac { rho: 0. };
    spec.sample.observations = 5;
    spec.replications = 2000;
    spec.chunk_size = 63;
    let test = WildClusterSpec {
        names: vec![],
        intercept: true,
        clusters: vec![0, 1, 2, 3, 4],
        term: "intercept".into(),
        nulls: vec![0.],
        level: 0.9375,
        restricted: true,
        weights: WildWeights::Exact,
        draws: vec![],
        seed: None,
        replications: None,
    };
    let batch = generate_batch(&spec).unwrap();
    assert_eq!(batch.failed, 0);
    assert_eq!(batch.outcomes.len(), 2000);
    let decisions = batch.outcomes.into_iter().map(|entry| {
        let y: Vec<_> = entry
            .sample
            .unwrap()
            .values
            .iter()
            .map(|row| row[0].unwrap())
            .collect();
        let fit = wild_cluster(&[], &y, &test).unwrap();
        assert_eq!(fit.replications, 32);
        fit.accepted[0]
    });
    let hits = decisions.filter(|accepted| *accepted).count();
    assert_eq!(hits, 1864);
    assert!((1846..=1902).contains(&hits), "{hits} accepted signs");
}

#[test]
fn wild_cluster_replays_full_pilot_schedules_and_reports_degenerate_draw_index() {
    use finstack_quant_econ::{WildClusterSpec, WildWeights, wild_cluster};
    let x = [1., 2., 3., 4., 5., 6., 7., 8.];
    let y = [1., 4., 3., 8., 9., 8., 10., 13.];
    let mut spec = WildClusterSpec {
        names: vec!["x".into()],
        intercept: true,
        clusters: vec![4, -1, 4, 3, 0, -1, 3, 0],
        term: "x".into(),
        nulls: vec![0., 1., 1.5, 1.7, 2.],
        level: 0.75,
        restricted: true,
        weights: WildWeights::Webb,
        draws: vec![],
        seed: Some(42),
        replications: Some(2000),
    };
    for (restricted, weights, counts) in [
        (true, WildWeights::Rademacher, [250, 250, 1751, 958, 250]),
        (false, WildWeights::Rademacher, [0, 215, 1501, 1219, 215]),
        (true, WildWeights::Webb, [88, 70, 1686, 954, 110]),
        (false, WildWeights::Webb, [51, 243, 1611, 1061, 256]),
    ] {
        spec.restricted = restricted;
        spec.weights = weights;
        let fit = wild_cluster(&x, &y, &spec).unwrap();
        assert_eq!(fit.exceedances, counts);
        assert_eq!(fit.replications, 2000);
    }
    let degenerate = WildClusterSpec {
        names: vec![],
        intercept: true,
        clusters: vec![0, 1, 2],
        term: "intercept".into(),
        nulls: vec![0.],
        level: 0.75,
        restricted: true,
        weights: WildWeights::Exact,
        draws: vec![],
        seed: None,
        replications: None,
    };
    let err = wild_cluster(&[], &[-1., 1., 1.], &degenerate).unwrap_err();
    assert!(err.to_string().contains("wild cluster draw 1"), "{err}");
}

#[test]
fn a_structural_domain_exit_affects_only_its_own_stream() {
    use finstack_quant_econ::{ModelEquation, ModelOp, ModelSpec, ModelVariable, PolicySpec};
    // The first state is the first innovation. Only stream 1234567 falls below −2.
    let model = ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            lower: Some(-2.),
            ..Default::default()
        })
        .shock("e")
        .equation(ModelEquation {
            label: "state".into(),
            residual: vec![
                ModelOp::Current("x".into()),
                ModelOp::Lag("x".into()),
                ModelOp::Constant(0.5),
                ModelOp::Mul,
                ModelOp::Sub,
                ModelOp::Shock("e".into()),
                ModelOp::Sub,
            ],
            ..Default::default()
        });
    let mut spec = indexed();
    spec.sample.observations = 1;
    spec.sample.design = Design::Structural {
        policy: Box::new(PolicySpec::new(model)),
        order: 1,
        scale: 1.,
        initial: vec![0.],
        observables: vec!["x".into()],
        trends: vec![0.],
        measurement_std: vec![0.],
    };
    let batch = generate_batch(&spec).unwrap();
    assert_eq!(batch.failed, 1);
    assert!(
        batch.outcomes[0]
            .error
            .as_deref()
            .unwrap()
            .contains("outside its open domain")
    );
    for (path, expected) in batch.outcomes[1..]
        .iter()
        .zip([-1.0881197815209869, 1.1188575611885438])
    {
        close(
            path.sample.as_ref().unwrap().values[0][0].unwrap(),
            expected,
            1e-13,
        );
    }
    if let Design::Structural { initial, .. } = &mut spec.sample.design {
        initial[0] = -2.;
    }
    assert!(generate_batch(&spec).is_err());
}
