//! Limited outcome tests cover censoring and selection, including the likelihood
//! contribution at a censoring boundary.
//! The econ goldens hold the comparisons with independent references.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    CensoredModel, CensoredSpec, CountSpec, HeckmanMethod, HeckmanSpec, censored, count_regression,
    heckman,
};

fn compare(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 2e-5,
        "{actual} differs from {expected}"
    );
}

fn compare_rows(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        compare(a, b);
    }
}

#[test]
fn logistic_location_survives_extreme_tail_limits() {
    // Each group has a symmetric pair of interior observations at distance
    // one from its location (-1 and +1). At these limits the clipped tail
    // adjustments are below binary64 resolution.
    let mut spec = CensoredSpec {
        y: vec![-2., 0., 0., 2.],
        x: vec![vec![-1.], vec![-1.], vec![1.], vec![1.]],
        names: vec!["group".into()],
        lower: Some(-1000.),
        upper: Some(1000.),
        model: CensoredModel::Logistic,
    };
    let fit = censored(&spec).unwrap();
    compare_rows(&fit.coefficients, &[0., 1.]);
    compare_rows(&fit.fitted, &[-1., -1., 1., 1.]);
    spec.x[1].push(0.);
    assert!(matches!(censored(&spec), Err(Error::Validation(_))));
}

#[test]
fn invalid_support_and_censored_rows_in_truncated_sample_fail() {
    let mut spec = CensoredSpec {
        y: vec![
            -2.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, -2.0, 0.0, 2.0, 2.0, 0.0, 1.0, 2.0, -1.0,
        ],
        x: [-1., 0., 1.]
            .iter()
            .flat_map(|&x| vec![vec![x]; 5])
            .collect(),
        names: vec!["x".into()],
        lower: Some(-2.),
        upper: Some(2.),
        model: CensoredModel::TruncatedNormal,
    };
    assert!(matches!(censored(&spec), Err(Error::Validation(_))));
    spec.model = CensoredModel::Normal;
    spec.lower = Some(0.);
    assert!(matches!(censored(&spec), Err(Error::Validation(_))));
    spec.lower = None;
    spec.upper = None;
    assert!(matches!(censored(&spec), Err(Error::Validation(_))));
}

#[test]
fn doubling_exposure_changes_the_intercept_from_log_two_to_zero() {
    let mut spec = CountSpec {
        y: vec![0., 1., 2., 5.],
        x: vec![vec![]; 4],
        names: vec![],
        offset: None,
        exposure: None,
        model: finstack_quant_econ::CountModel::Poisson,
    };
    let unit = count_regression(&spec).unwrap();
    compare(unit.coefficients[0], std::f64::consts::LN_2);
    compare(unit.covariance[0][0], 0.125);
    compare(unit.robust_covariance[0][0], 0.21875);
    spec.exposure = Some(vec![2.; 4]);
    let doubled = count_regression(&spec).unwrap();
    compare(doubled.coefficients[0], 0.);
    compare_rows(&doubled.fitted, &[2.; 4]);
    spec.exposure = Some(vec![0.; 4]);
    assert!(matches!(count_regression(&spec), Err(Error::Validation(_))));
    spec.exposure = None;
    spec.y[0] = 0.5;
    assert!(matches!(count_regression(&spec), Err(Error::Validation(_))));
}

#[test]
fn degenerate_selection_is_rejected_before_estimation() {
    let mut spec = HeckmanSpec {
        y: vec![Some(1.); 6],
        x: vec![vec![0.], vec![1.], vec![0.], vec![2.], vec![1.], vec![3.]],
        names: vec!["xo".into()],
        selection: vec![vec![1.], vec![0.], vec![2.], vec![1.], vec![3.], vec![0.]],
        selection_names: vec!["xs".into()],
        method: HeckmanMethod::Joint,
    };
    assert!(matches!(heckman(&spec), Err(Error::Validation(_))));
    spec.y.fill(None);
    assert!(matches!(heckman(&spec), Err(Error::Validation(_))));
}

#[test]
fn separated_zero_counts_and_perfectly_predicted_selection_are_unidentified() {
    let spec = CountSpec {
        y: vec![0., 0., 1., 2., 4., 3.],
        x: vec![vec![0.], vec![0.], vec![1.], vec![1.], vec![1.], vec![1.]],
        names: vec!["group".into()],
        offset: None,
        exposure: None,
        model: finstack_quant_econ::CountModel::Poisson,
    };
    assert!(count_regression(&spec).is_err());
    let sample = HeckmanSpec {
        y: vec![None, None, Some(1.), Some(2.), Some(4.), Some(3.)],
        x: vec![vec![]; 6],
        names: vec![],
        selection: spec.x,
        selection_names: spec.names,
        method: HeckmanMethod::Joint,
    };
    assert!(heckman(&sample).is_err());
}

#[test]
fn nb2_requires_interior_dispersion_and_a_bounded_design() {
    let mut spec = CountSpec {
        y: vec![1., 1., 1., 1.],
        x: vec![vec![]; 4],
        names: vec![],
        offset: None,
        exposure: None,
        model: finstack_quant_econ::CountModel::Nb2,
    };
    assert!(count_regression(&spec).is_err());
    spec.names = (0..32).map(|j| format!("x{j}")).collect();
    assert!(matches!(count_regression(&spec), Err(Error::Validation(_))));
}
