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

#[test]
fn training_and_held_out_decompositions_match_r_prcomp() {
    let suite = load_suite_from_str::<Case>(include_str!("../../../data/econ/pca.json")).unwrap();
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
        let mut revised = case.holdout;
        revised[fit.names.len()] += 1000.0;
        assert_eq!(
            project_pca(&saved, &revised, &fit.names).unwrap()[0],
            projection[0]
        );
    }
}
