//! Resistant estimation checks compare location and scale roots and reject unidentified
//! scale.
//! Fixed reference values from reference/resistant.R. See reference/resistant.md.

use finstack_quant_econ::{
    QuantileInference, QuantileInferenceSpec, QuantileSolver, quantile_inference,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

#[test]
fn irls_matches_saved_quantreg_fits_with_and_without_intercept() {
    #[derive(serde::Deserialize)]
    struct Case {
        spec: finstack_quant_econ::QuantileSpec,
        x: Vec<f64>,
        y: Vec<f64>,
        coefficients: Vec<Vec<f64>>,
        objectives: Vec<f64>,
    }
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Case>(include_str!(
        "../../../data/econ/quantile.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let spec = QuantileInferenceSpec {
            x: case.x,
            y: case.y,
            names: case.spec.names,
            intercept: case.spec.intercept,
            quantiles: case.spec.quantiles,
            solver: QuantileSolver::Irls {
                max_iterations: 10_000,
                tolerance: 1e-10,
            },
            inference: QuantileInference::Powell { bandwidth: 1. },
        };
        let result = quantile_inference(&spec).unwrap();
        assert_eq!(result.coefficients.len(), 3);
        for (actual, expected) in result.coefficients.iter().zip(case.coefficients) {
            assert_eq!(actual.len(), expected.len());
            for (&a, b) in actual.iter().zip(expected) {
                close(a, b, 1e-6);
            }
        }
        for (&a, b) in result.objectives.iter().zip(case.objectives) {
            close(a, b, 1e-6);
        }
    }
}
