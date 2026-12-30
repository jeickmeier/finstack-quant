//! Regression inference, prediction and export checks. Cases distinguish an unidentified
//! design from a fitted model with unavailable term inference and preserve nulls in
//! coefficient tables.

use finstack_quant_econ::{Covariance, LinearSpec, linear};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-11, "{a} != {b}");
}

fn spec(covariance: Covariance) -> LinearSpec {
    LinearSpec {
        periods: None,
        names: vec!["x".into()],
        intercept: true,
        level: 0.95,
        covariance,
        weights: None,
        clusters: None,
        other_clusters: None,
    }
}

#[derive(Deserialize)]
struct Case {
    method: Covariance,
    beta: Vec<f64>,
    covariance: Vec<Vec<f64>>,
    lower: Vec<f64>,
    p_values: Vec<f64>,
    leverage: Vec<f64>,
    cooks: Vec<f64>,
}

#[test]
fn weighted_inference_matches_r_qr_and_is_invariant_to_weight_units() {
    let source = include_str!("../../../data/econ/linear.json");
    let suite = load_suite_from_str::<Case>(source).unwrap();
    assert_eq!(suite.cases.len(), 7);
    let x = [
        -2., 1., -1., 1., 0., -1., 1., 0., 2., 2., 3., -2., 4., 1., 6., 0.,
    ];
    let y = [2., -3., 1., 3., 6., 1., -2., 7.];
    for case in suite.cases {
        let clustered = matches!(case.method, Covariance::Cr0 | Covariance::Cr1);
        for scale in [1.0, 1e120, 1e-120] {
            let mut model = spec(case.method);
            model.names.push("z".into());
            model.weights = Some([1., 2., 1., 3., 1., 4., 2., 1.].map(|w| w * scale).to_vec());
            model.clusters = clustered.then(|| vec![1, 1, 1, 2, 2, 2, 3, 3]);
            let fit = linear(&x, &y, &model).unwrap();
            assert_eq!(fit.reference_df, if clustered { 2 } else { 5 });
            assert_eq!(fit.rank, 3);
            for i in 0..3 {
                close(fit.coefficients[i], case.beta[i]);
                close(fit.lower[i].unwrap(), case.lower[i]);
                close(fit.p_values[i].unwrap(), case.p_values[i]);
                for j in 0..3 {
                    close(fit.covariance[i][j], case.covariance[i][j]);
                }
            }
            for i in 0..8 {
                close(fit.leverage.as_ref().unwrap()[i], case.leverage[i]);
                close(
                    fit.cooks_distance.as_ref().unwrap()[i].unwrap(),
                    case.cooks[i],
                );
            }
        }
    }
}
