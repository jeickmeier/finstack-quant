//! Conditional variance tests follow the state recursion from initialization through
//! replacement news and multi-step forecasts.
//! Offline R and arch controls in tests/reference/conditional_variance.md.

use finstack_quant_econ::{
    ConditionalVarianceSpec, GarchModel, GarchSpec, VarianceEstimation, VarianceLaw as Law,
    VarianceModel as Model, VolatilityDistribution, conditional_variance,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn spec(model: Model) -> ConditionalVarianceSpec {
    ConditionalVarianceSpec {
        y: vec![-2., 1., -1., 0.5],
        periods: Some(vec![1, 3, 5, 6]),
        mean: 0.,
        initial_variance: 2.,
        omega: 0.2,
        model,
        distribution: Law::Normal,
        estimation: None,
        horizon: 2,
        news: vec![],
        seed: 42,
        paths: 8192,
    }
}

fn close(value: f64, reference: f64, tolerance: f64) {
    assert!(
        (value - reference).abs() < tolerance,
        "{value} differs from {reference}"
    );
}

#[derive(Deserialize)]
struct Observations {
    y: Vec<f64>,
    fits: Vec<Reference>,
}

#[derive(Deserialize)]
struct Reference {
    spec: GarchSpec,
    coefficients: [f64; 6],
    log_likelihood: f64,
    variance: [f64; 4],
}

fn sample() -> Observations {
    load_suite_from_str::<Observations>(include_str!("../../../data/econ/volatility.json"))
        .unwrap()
        .cases
        .into_iter()
        .next()
        .unwrap()
}

#[test]
fn jointly_estimated_models_match_arch_and_scipy() {
    let observations = sample();
    assert_eq!(observations.fits.len(), 4);
    for reference in observations.fits {
        let model = if reference.spec.model == GarchModel::Egarch {
            Model::Egarch {
                alpha: vec![0.2],
                gamma: vec![-0.1],
                beta: vec![0.7],
            }
        } else {
            Model::Garch {
                alpha: vec![0.2],
                beta: vec![0.7],
            }
        };
        let student = reference.spec.distribution == VolatilityDistribution::StudentT;
        let fit = conditional_variance(&ConditionalVarianceSpec {
            y: observations.y.clone(),
            periods: None,
            initial_variance: 0.4169157219649986,
            omega: 0.1,
            distribution: if student {
                Law::StudentT { nu: 6. }
            } else {
                Law::Normal
            },
            estimation: Some(VarianceEstimation {
                estimate_mean: true,
                estimate_shape: student,
            }),
            ..spec(model)
        })
        .unwrap();
        assert!(fit.iterations > 0);
        close(fit.log_likelihood, reference.log_likelihood, 1e-6);
        let [omega, a, b, g, m, nu] = reference.coefficients;
        close(fit.omega, omega, 1e-4);
        close(fit.mean, m, 1e-4);
        match fit.model {
            Model::Garch { alpha, beta } => {
                close(alpha[0], a, 1e-4);
                close(beta[0], b, 1e-4);
            }
            Model::Egarch { alpha, gamma, beta } => {
                close(alpha[0], a, 1e-4);
                close(beta[0], b, 1e-4);
                close(gamma[0], g, 1e-4);
            }
            _ => unreachable!(),
        }
        if student {
            let Law::StudentT { nu: shape } = fit.distribution else {
                unreachable!()
            };
            close(shape, nu, 1e-3);
        }
        for (index, reference) in [0, 1, 2, 399].into_iter().zip(reference.variance) {
            close(fit.variance[index], reference, 1e-4);
        }
    }
}
