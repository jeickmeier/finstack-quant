//! PCA reference comparisons, repeated eigenvalues and held-out projection.
use finstack_quant_econ::{PcaFit, PcaSpec, pca, project_pca, reconstruct_pca};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: PcaSpec,
    x: Vec<f64>,
    holdout: Vec<f64>,
    means: Vec<f64>,
    scales: Vec<f64>,
    loadings: Vec<f64>,
    scores: Vec<f64>,
    projection: Vec<f64>,
    reconstruction: Vec<f64>,
    residuals: Vec<f64>,
    eigenvalues: Vec<f64>,
    shares: Vec<f64>,
}

fn compare(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        assert!((a - b).abs() <= 1e-10 + 1e-8 * b.abs(), "{a} vs {b}");
    }
}

fn flatten(matrix: &[Vec<f64>]) -> Vec<f64> {
    matrix.iter().flatten().copied().collect()
}

fn spec(names: &[&str], k: usize) -> PcaSpec {
    PcaSpec {
        names: names.iter().map(|s| (*s).into()).collect(),
        standardize: false,
        components: Some(k),
        threshold: None,
    }
}

#[test]
fn published_pca_fit_projects_and_reconstructs_after_schema_rounding() {
    use finstack_quant_core::schema::{ValidatorCache, find_schema_artifact};
    use finstack_quant_econ::schema::ARTIFACTS;

    let artifact = find_schema_artifact(ARTIFACTS, "pca_fit.schema.json").unwrap();
    let schema = artifact.generate().unwrap();
    let example = &schema["examples"][0];
    let errors = ValidatorCache::new(ARTIFACTS)
        .validate_artifact(artifact, example)
        .unwrap();
    assert!(errors.is_empty(), "{errors:?}");
    let fit: PcaFit = serde_json::from_value(example.clone()).unwrap();
    let scores = project_pca(&fit, &[3., 4.], &fit.names).unwrap();
    compare(&scores[0], &[3.]);
    let rows = reconstruct_pca(&fit, &scores[0]).unwrap();
    compare(&rows[0], &[3., 0.]);
}

#[test]
fn training_and_held_out_decompositions_match_r_prcomp() {
    let suite = load_suite_from_str::<Case>(include_str!("../golden/pca.json")).unwrap();
    assert_eq!(suite.cases.len(), 4);
    for case in suite.cases {
        let fit = pca(&case.x, &case.spec).unwrap();
        assert_eq!(fit.names, case.spec.names);
        assert_eq!(fit.standardize, case.spec.standardize);
        assert_eq!(fit.n_obs, case.x.len() / fit.names.len());
        assert_eq!(Some(fit.components), case.spec.components);
        compare(&fit.means, &case.means);
        compare(&fit.scales, &case.scales);
        compare(&fit.eigenvalues, &case.eigenvalues);
        compare(&fit.explained_variance, &case.shares);
        compare(&flatten(&fit.loadings), &case.loadings);
        compare(&flatten(&fit.scores), &case.scores);
        compare(&flatten(&fit.residuals), &case.residuals);

        let saved: PcaFit = serde_json::from_slice(&serde_json::to_vec(&fit).unwrap()).unwrap();
        let projection = project_pca(&saved, &case.holdout, &fit.names).unwrap();
        compare(&flatten(&projection), &case.projection);
        let decoded = reconstruct_pca(&saved, &flatten(&projection)).unwrap();
        compare(&flatten(&decoded), &case.reconstruction);
        // Changing a later holdout row cannot alter the first score.
        let mut revised = case.holdout.clone();
        revised[fit.names.len()] += 1000.0;
        assert_eq!(
            project_pca(&saved, &revised, &fit.names).unwrap()[0],
            projection[0]
        );
    }
}

#[test]
fn rank_one_has_known_sample_variance_and_reconstruction() {
    let mut rule = spec(&["x", "y"], 1);
    let x = [-1., -2., 0., 0., 1., 2.];
    let fit = pca(&x, &rule).unwrap();
    assert_eq!((fit.rank, fit.components), (1, 1));
    compare(&fit.singular_values, &[10_f64.sqrt()]);
    compare(&fit.eigenvalues, &[5.]);
    compare(&fit.explained_variance, &[1.]);
    compare(
        &flatten(&fit.loadings),
        &[1. / 5_f64.sqrt(), 2. / 5_f64.sqrt()],
    );
    compare(&flatten(&fit.residuals), &[0.; 6]);
    let prediction = project_pca(&fit, &[2., 4.], &fit.names).unwrap();
    compare(&prediction[0], &[2. * 5_f64.sqrt()]);
    compare(
        &reconstruct_pca(&fit, &prediction[0]).unwrap()[0],
        &[2., 4.],
    );
    rule.components = Some(2);
    assert!(pca(&x, &rule).is_err());
    rule.components = None;
    rule.threshold = Some(1.0);
    rule.standardize = true;
    let standardized = pca(&x, &rule).unwrap();
    compare(&standardized.scales, &[1., 2.]);
    compare(&standardized.eigenvalues, &[2.]);
}

#[test]
fn tied_eigenspace_must_be_retained_together_and_has_a_stable_projector() {
    let points = [
        [2., 0., 0.],
        [-2., 0., 0.],
        [0., 2., 0.],
        [0., -2., 0.],
        [0., 0., 1.],
        [0., 0., -1.],
    ];
    let mut rule = spec(&["x", "y", "z"], 1);
    assert!(pca(points.as_flattened(), &rule).is_err());
    rule.components = None;
    rule.threshold = Some(0.2);
    assert!(pca(points.as_flattened(), &rule).is_err());
    rule.threshold = Some(0.75);
    let mut reversed = points;
    reversed.reverse();
    for rows in [points, reversed] {
        let fit = pca(rows.as_flattened(), &rule).unwrap();
        assert_eq!((fit.rank, fit.components), (3, 2));
        compare(&fit.explained_variance, &[4. / 9., 4. / 9.]);
        compare(&flatten(&fit.loadings), &[1., 0., 0., 1., 0., 0.]);
        let basis = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
        let scores = project_pca(&fit, &basis, &rule.names).unwrap();
        let projector = reconstruct_pca(&fit, &flatten(&scores)).unwrap();
        compare(&flatten(&projector), &[1., 0., 0., 0., 1., 0., 0., 0., 0.]);
    }
}

#[test]
fn tall_and_wide_matrices_use_the_thin_rank() {
    let fit = pca(&[10., 20., 30.], &spec(&["x"], 1)).unwrap();
    compare(&fit.eigenvalues, &[100.]);
    compare(&flatten(&fit.scores), &[-10., 0., 10.]);
    let width = 2048;
    let mut rule = spec(&["x"], 1);
    rule.names = (0..width).map(|j| format!("series {j}")).collect();
    let x = [vec![-1.; width], vec![1.; width]].concat();
    let fit = pca(&x, &rule).unwrap();
    assert_eq!(fit.rank, 1);
    compare(&fit.singular_values, &[64.]);
    compare(&fit.eigenvalues, &[4096.]);
    compare(&fit.explained_variance, &[1.]);
    let magnitude = (width as f64).sqrt();
    compare(&flatten(&fit.scores), &[-magnitude, magnitude]);
    let held_out = project_pca(&fit, &vec![2.; width], &rule.names).unwrap();
    compare(&held_out[0], &[2. * magnitude]);
    compare(
        &flatten(&reconstruct_pca(&fit, &flatten(&fit.scores)).unwrap()),
        &x,
    );
    let tall = [-1., -1., 1., 1.].repeat(width / 2);
    let fit = pca(&tall, &spec(&["x", "y"], 1)).unwrap();
    compare(&fit.singular_values, &[64.]);
    compare(&fit.eigenvalues, &[4096. / 2047.]);
    compare(&flatten(&fit.residuals), &vec![0.; tall.len()]);
}

#[test]
fn proportional_columns_preserve_total_energy_and_scores_across_aspect_ratios() {
    for n in [2, 3, 7, 19, 64, 129] {
        for p in [2, 3, 5, 8, 17, 33] {
            let mut rule = spec(&["x"], 1);
            rule.names = (0..p).map(|j| format!("x{j}")).collect();
            let x: Vec<_> = (0..n)
                .flat_map(|i| (1..=p).map(move |j| (i * j) as f64))
                .collect();
            let fit = pca(&x, &rule).unwrap();
            assert_eq!(fit.rank, 1);
            let variance = (n * (n + 1)) as f64 / 12.0;
            let norm_sq = (p * (p + 1) * (2 * p + 1)) as f64 / 6.0;
            compare(&fit.eigenvalues, &[variance * norm_sq]);
            compare(&flatten(&fit.residuals), &vec![0.; x.len()]);
        }
    }
}

#[test]
fn malformed_sample_selection_and_fit_metadata_fail_before_projection() {
    let rule = spec(&["x", "y"], 1);
    let x = [0., 5., 1., 5., 2., 5.];
    for values in [&[][..], &x[..2], &x[..3], &[1.; 4], &[1., 0., 2., f64::NAN]] {
        assert!(pca(values, &rule).is_err());
    }
    assert!(pca(&x, &spec(&["a", "a"], 1)).is_err());
    assert!(pca(&x, &spec(&["x", ""], 1)).is_err());
    assert!(
        pca(
            &x,
            &PcaSpec {
                standardize: true,
                ..rule.clone()
            }
        )
        .is_err()
    );
    for (components, threshold) in [
        (Some(0), None),
        (None, None),
        (Some(1), Some(1.0)),
        (None, Some(0.0)),
        (None, Some(f64::NAN)),
        (None, Some(1.1)),
    ] {
        assert!(
            pca(
                &x,
                &PcaSpec {
                    components,
                    threshold,
                    ..rule.clone()
                }
            )
            .is_err()
        );
    }

    let fit = pca(&x, &rule).unwrap();
    assert!(project_pca(&fit, &x, &["y".into(), "x".into()]).is_err());
    assert!(project_pca(&fit, &x[1..], &fit.names).is_err());
    assert!(reconstruct_pca(&fit, &[f64::INFINITY]).is_err());
    let mut broken = fit.clone();
    broken.means.clear();
    assert!(project_pca(&broken, &x, &fit.names).is_err());
    let mut broken = fit.clone();
    broken.loadings[0][0] *= 2.0;
    assert!(reconstruct_pca(&broken, &[1.]).is_err());
    let mut broken = fit.clone();
    broken.components = usize::MAX;
    assert!(project_pca(&broken, &x, &fit.names).is_err());
    let mut broken = fit;
    broken.n_obs = usize::MAX;
    assert!(reconstruct_pca(&broken, &[1.]).is_err());
}

#[test]
fn two_part_centers_preserve_offset_variances_and_adjacent_reconstructions() {
    // Two-part centering recovers exact score variances and reconstructions even when
    // the physical mean collapses onto an endpoint.
    let fit_pair = pca(&[1e16, 1e16 + 2.0], &spec(&["signal"], 1)).unwrap();
    compare(&fit_pair.eigenvalues, &[2.0]);
    let saved_pair: PcaFit =
        serde_json::from_slice(&serde_json::to_vec(&fit_pair).unwrap()).unwrap();
    let rec_pair = reconstruct_pca(&saved_pair, &flatten(&saved_pair.scores)).unwrap();
    assert_eq!(rec_pair, vec![vec![1e16], vec![1e16 + 2.0]]);

    let mut standardized = spec(&["signal"], 1);
    standardized.standardize = true;
    let fit_std = pca(&[1e16, 1e16, 1e16 + 2.0], &standardized).unwrap();
    compare(&fit_std.eigenvalues, &[1.0]);
    let saved_std: PcaFit = serde_json::from_slice(&serde_json::to_vec(&fit_std).unwrap()).unwrap();
    let rec_std = reconstruct_pca(&saved_std, &flatten(&saved_std.scores)).unwrap();
    assert_eq!(rec_std, vec![vec![1e16], vec![1e16], vec![1e16 + 2.0]]);

    // Slice 27 acceptance: rows [1e16, 0] and [1e16 + 2, 1] recover leading sample variance 2.5.
    let fit_two = pca(&[1e16, 0.0, 1e16 + 2.0, 1.0], &spec(&["a", "b"], 1)).unwrap();
    compare(&fit_two.eigenvalues, &[2.5]);
    let saved_two: PcaFit = serde_json::from_slice(&serde_json::to_vec(&fit_two).unwrap()).unwrap();
    let rec_two = reconstruct_pca(&saved_two, &flatten(&saved_two.scores)).unwrap();
    assert_eq!(rec_two, vec![vec![1e16, 0.0], vec![1e16 + 2.0, 1.0]]);

    // Slice 27 acceptance: [0.001, 0] and [nextUp(0.001), 0] survive bit-exact reconstruction after round trip.
    let next = 0.001_f64.next_up();
    let fit_adj = pca(&[0.001, 0.0, next, 0.0], &spec(&["a", "b"], 1)).unwrap();
    let saved_adj: PcaFit = serde_json::from_slice(&serde_json::to_vec(&fit_adj).unwrap()).unwrap();
    let rec_adj = reconstruct_pca(&saved_adj, &flatten(&saved_adj.scores)).unwrap();
    assert_eq!(rec_adj[0][0].to_bits(), 0.001_f64.to_bits());
    assert_eq!(rec_adj[0][1].to_bits(), 0.0_f64.to_bits());
    assert_eq!(rec_adj[1][0].to_bits(), next.to_bits());
    assert_eq!(rec_adj[1][1].to_bits(), 0.0_f64.to_bits());

    // Malformed center_origins / center_offsets fail validation before projection or reconstruction.
    let mut bad_origin = saved_adj.clone();
    bad_origin.center_origins.clear();
    assert!(project_pca(&bad_origin, &[0.001, 0.0], &fit_adj.names).is_err());
    let mut bad_offset = saved_adj;
    bad_offset.center_offsets[0] = f64::NAN;
    assert!(reconstruct_pca(&bad_offset, &[0.0]).is_err());

    for scale in [1e-200, 1e200] {
        let rule = spec(&["signal"], 1);
        let x = [-scale, 0., scale];
        assert!(pca(&x, &rule).is_err());
        let fit = pca(
            &x,
            &PcaSpec {
                standardize: true,
                ..rule
            },
        )
        .unwrap();
        compare(&fit.eigenvalues, &[1.]);
    }
}

#[test]
fn tied_eigenspace_remains_orthonormal_and_shifted_columns_match() {
    let x = [
        1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, -1.0, -1.0, -1.0, 1.0,
    ];
    let tied = pca(&x, &spec(&["a", "b", "c"], 3)).unwrap();
    for (i, u) in tied.loadings.iter().enumerate() {
        let norm: f64 = u.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!((norm - 1.0).abs() < 1e-12);
        for v in &tied.loadings[i + 1..] {
            let dot: f64 = u.iter().zip(v).map(|(a, b)| a * b).sum();
            assert!(dot.abs() < 1e-12, "non-orthogonal tied vectors: {dot}");
        }
    }
    let shifted: Vec<_> = x.iter().map(|&v| v + 1e10).collect();
    let fit_shifted = pca(&shifted, &spec(&["a", "b", "c"], 3)).unwrap();
    compare(&fit_shifted.eigenvalues, &tied.eigenvalues);
}
