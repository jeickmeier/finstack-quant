//! Raw Gaussian moments, a lognormal level and a uniform integral.
//! Fixed analytical references are recorded in tests/reference/expectations.md.
use finstack_quant_econ::{ExpectationSpec, ForecastLaw, ForecastMoment, expectation};
fn example() -> ExpectationSpec {
    ExpectationSpec {
        law: ForecastLaw::Normal {
            mean: vec![0., 0.],
            covariance: vec![vec![4., 1.], vec![1., 1.]],
        },
        terms: vec![
            ForecastMoment {
                powers: vec![1, 1],
                tilt: None,
            },
            ForecastMoment {
                powers: vec![4, 0],
                tilt: None,
            },
        ],
        order: 5,
        tolerance: Some(1e-10),
    }
}

#[test]
fn correlated_gaussian_moments_and_refinement() {
    let fit = expectation(&example()).unwrap();
    assert_eq!((fit.order, fit.nodes), (7, 74));
    assert!((fit.values[0] - 1.).abs() < 1e-12);
    assert!((fit.values[1] - 48.).abs() < 1e-11);
    let mut spec = example();
    spec.terms = vec![ForecastMoment {
        powers: vec![0, 0],
        tilt: Some(vec![0., 1.]),
    }];
    let fit = expectation(&spec).unwrap();
    assert!((fit.values[0] - 1.6487212707001282).abs() < 1e-10);
    assert!(fit.order > 7);
    spec.order = 20;
    assert!(expectation(&spec).is_err());
}
#[test]
fn uniform_sixth_moment_and_unsupported_dimensions() {
    let mut spec = ExpectationSpec {
        law: ForecastLaw::UnitUniform { dimension: 1 },
        terms: vec![ForecastMoment {
            powers: vec![6],
            tilt: None,
        }],
        order: 4,
        tolerance: None,
    };
    let fit = expectation(&spec).unwrap();
    assert!((fit.values[0] - 0.14285714285714285).abs() < 1e-14);
    assert!(fit.changes.is_none());
    spec.law = ForecastLaw::UnitUniform { dimension: 19 };
    spec.terms[0].powers = vec![1; 19];
    assert!(expectation(&spec).is_err());
}
#[test]
fn invalid_laws_and_misaligned_loadings_fail() {
    let mut spec = example();
    spec.terms[0].tilt = Some(vec![1.]);
    assert!(expectation(&spec).is_err());
    spec.terms[0].tilt = None;
    spec.order = 3;
    assert!(expectation(&spec).is_err());
    spec.order = 5;
    spec.law = ForecastLaw::Normal {
        mean: vec![0., 0.],
        covariance: vec![vec![1., 1.], vec![1., 1.]],
    };
    assert!(expectation(&spec).is_err());
}
