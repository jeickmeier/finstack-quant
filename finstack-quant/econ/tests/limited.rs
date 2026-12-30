//! Limited outcome tests cover censoring and selection, including the likelihood
//! contribution at a censoring boundary.
//! Independent references and declared tolerances are in golden/limited.md.
use finstack_quant_core::Error;
use finstack_quant_econ::{
    CensoredModel, CensoredSpec, CountSpec, HeckmanMethod, HeckmanSpec, censored, count_regression,
    heckman,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cases {
    censored: Vec<Censor>,
    count: Vec<Count>,
    selection: Selection,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Censor {
    spec: CensoredSpec,
    beta: [f64; 2],
    scale: f64,
    ll: f64,
    fitted: Vec<f64>,
    effects: [f64; 3],
    intensive: f64,
    extensive: f64,
    covariance: Option<[[f64; 2]; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Count {
    spec: CountSpec,
    beta: [f64; 2],
    alpha: Option<f64>,
    test: f64,
    p: f64,
    ll: f64,
    fitted: Vec<f64>,
    ratio: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    spec: HeckmanSpec,
    probit: [f64; 2],
    outcome: [f64; 3],
    sigma: f64,
    rho: f64,
    covariance: [[f64; 2]; 2],
}

fn cases() -> Cases {
    let suite = load_suite_from_str::<Cases>(include_str!("golden/limited.json")).unwrap();
    assert_eq!(suite.cases.len(), 1);
    suite.cases.into_iter().next().unwrap()
}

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
fn limits_match_survreg_and_conditional_normal_likelihood() {
    let cases = cases().censored;
    assert_eq!(cases.len(), 10);
    for case in cases {
        let fit = censored(&case.spec).unwrap();
        assert_eq!(fit.names, ["intercept", "x"]);
        assert_eq!(fit.model, case.spec.model);
        assert_eq!(fit.effects.len(), 1);
        assert_eq!(fit.effects[0].name, "x");
        compare_rows(&fit.coefficients, &case.beta);
        compare(fit.scale, case.scale);
        compare(fit.log_likelihood, case.ll);
        compare_rows(&fit.fitted, &case.fitted);
        let effect = &fit.effects[0];
        compare(effect.probability, case.effects[0]);
        compare(effect.conditional, case.effects[1]);
        compare(effect.observed, case.effects[2]);
        compare(effect.intensive, case.intensive);
        compare(effect.extensive, case.extensive);
        if let Some(covariance) = case.covariance {
            compare_rows(&fit.covariance[0], &covariance[0]);
            compare_rows(&fit.covariance[1], &covariance[1]);
        }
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
fn offsets_and_unequal_exposures_match_glm_and_mass_including_dispersion() {
    let cases = cases().count;
    assert_eq!(cases.len(), 3);
    for case in cases {
        let fit = count_regression(&case.spec).unwrap();
        assert_eq!(fit.names, ["intercept", "x"]);
        assert_eq!(fit.model, case.spec.model);
        assert_eq!(fit.rate_ratios.len(), 1);
        compare_rows(&fit.coefficients, &case.beta);
        compare(fit.log_likelihood, case.ll);
        compare(fit.rate_ratios[0], case.ratio);
        compare_rows(&fit.fitted, &case.fitted);
        let test = fit.dispersion.unwrap();
        compare(test.statistic, case.test);
        compare(test.p_value, case.p);
        if let Some(alpha) = case.alpha {
            compare(fit.alpha.unwrap(), alpha);
        } else {
            assert!(fit.alpha.is_none());
        }
    }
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
fn two_step_matches_probit_and_corrected_generated_regressor_covariance() {
    let mut case = cases().selection;
    case.spec.method = HeckmanMethod::TwoStep;
    let fit = heckman(&case.spec).unwrap();
    assert_eq!(fit.selected, 328);
    assert_eq!(fit.names, ["intercept", "xo"]);
    assert_eq!(fit.selection_names, ["intercept", "xs"]);
    compare_rows(&fit.selection_coefficients, &case.probit);
    compare_rows(&fit.coefficients, &case.outcome[..2]);
    compare(fit.mills_coefficient, case.outcome[2]);
    compare(fit.sigma, case.sigma);
    compare(fit.rho, case.rho);
    compare_rows(&fit.covariance[0], &case.covariance[0]);
    compare_rows(&fit.covariance[1], &case.covariance[1]);
    assert!(fit.log_likelihood.is_none());
}

#[test]
fn joint_matches_published_sample_selection_tobit_two_with_exclusion() {
    let case = cases().selection;
    let fit = heckman(&case.spec).unwrap();
    assert_eq!(fit.selected, 328);
    assert_eq!(fit.names, ["intercept", "xo"]);
    assert_eq!(fit.selection_names, ["intercept", "xs"]);
    // Rounded package summary on pp. 8–9 of the sampleSelection vignette.
    for (actual, expected) in [
        (fit.log_likelihood.unwrap(), -712.3163),
        (fit.selection_coefficients[0], -0.2228),
        (fit.selection_coefficients[1], 1.3377),
        (fit.coefficients[0], -0.0002265),
        (fit.coefficients[1], 0.7299070),
        (fit.sigma, 0.9190),
        (fit.rho, -0.5392),
    ] {
        assert!(
            (actual - expected).abs() < 1e-4,
            "{actual} differs from {expected}"
        );
    }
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
