//! Huber reference, numerical stability and uncertainty checks.

use finstack_quant_core::Error;
use finstack_quant_econ::{BootstrapSpec, RobustFit, RobustSpec, predict_robust, robust};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: RobustSpec,
    x: Vec<f64>,
    y: Vec<f64>,
    holdout: Vec<f64>,
    coefficients: Vec<f64>,
    residuals: Vec<f64>,
    fitted: Vec<f64>,
    scale: f64,
    weights: Vec<f64>,
    prediction: Vec<f64>,
}

fn spec() -> RobustSpec {
    serde_json::from_str(r#"{"names":["x"],"intercept":true}"#).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
        "{actual} vs {expected}"
    );
}

fn compare(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

#[test]
fn matches_independent_mass_rlm_fits_and_predictions() {
    let suite = load_suite_from_str::<Case>(include_str!("../golden/robust.json")).unwrap();
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let fit = robust(&case.x, &case.y, &case.spec).unwrap();
        assert_eq!(fit.n_obs, case.y.len());
        assert_eq!(fit.intercept, case.spec.intercept);
        assert!(fit.uncertainty.is_none());
        assert!((1..=case.spec.max_iterations).contains(&fit.iterations));
        compare(&fit.coefficients, &case.coefficients);
        compare(&fit.fitted, &case.fitted);
        compare(&fit.residuals, &case.residuals);
        compare(&fit.weights, &case.weights);
        close(fit.scale, case.scale);

        let encoded = serde_json::to_vec(&fit).unwrap();
        let saved: RobustFit = serde_json::from_slice(&encoded).unwrap();
        let predictions = predict_robust(&saved, &case.holdout, &case.spec.names).unwrap();
        compare(&predictions, &case.prediction);
        assert!(predict_robust(&saved, &case.holdout, &["z".into(), "x".into()]).is_err());
    }
}

#[test]
fn clean_symmetric_errors_leave_ordinary_fit_unchanged() {
    let spec = spec();
    assert_eq!(spec.max_iterations, 100);
    close(spec.tolerance, 1e-8);
    close(spec.tuning, 1.345);
    let x = [-2., -1., 0., 1., 2.];
    let y = [-3., -2., 2., 4., 9.];
    let mut fit = robust(&x, &y, &spec).unwrap();
    assert_eq!(fit.names, ["intercept", "x"]);
    compare(&fit.coefficients, &[2., 3.]);
    compare(&fit.weights, &[1.; 5]);
    compare(&fit.residuals, &[1., -1., 0., -1., 1.]);
    compare(&predict_robust(&fit, &x, &spec.names).unwrap(), &fit.fitted);
    assert!(predict_robust(&fit, &[f64::NAN], &spec.names).is_err());
    fit.weights[2] = 0.;
    assert!(predict_robust(&fit, &x, &spec.names).is_err());
    fit.weights[2] = 1.;
    fit.coefficients.clear();
    assert!(predict_robust(&fit, &x, &spec.names).is_err());
}

#[test]
fn response_outlier_is_clipped_independently_of_units() {
    let mut spec = spec();
    spec.names.clear();
    spec.tolerance = 1e-11;
    // The middle two absolute residuals average to 1.5. The five inliers
    // contribute -5 * location to the score and the upper outlier contributes
    // exactly one clipping threshold, irrespective of its magnitude.
    // Huber score with tuning 1.345, native response units.
    for (units, scale, location, tolerance) in [
        (
            1e-180,
            2.223903327758403e-180,
            5.982299951670103e-181,
            1e-190,
        ),
        (1.0, 2.223903327758403, 0.5982299951670104, 1e-10),
        (
            1e+180,
            2.2239033277584033e+180,
            5.982299951670104e+179,
            1e+170,
        ),
    ] {
        let y = [-2., -1., 0., 1., 2., 60.].map(|v| v * units);
        let fit = robust(&[], &y, &spec).unwrap();
        assert!((fit.scale - scale).abs() <= tolerance + 1e-8 * scale);
        assert!((fit.coefficients[0] - location).abs() <= tolerance + 1e-8 * location);
        assert!(
            (predict_robust(&fit, &[], &[]).unwrap()[0] - location).abs()
                <= tolerance + 1e-8 * location
        );
        compare(&fit.weights[..5], &[1.; 5]);
        close(fit.weights[5], 0.050354559730992676);
    }
}

#[test]
fn opposing_outliers_cannot_mask_a_material_location_update() {
    let mut spec = spec();
    spec.names.clear();
    let y = [-1e10, -2., 0., 0., 0., 2., 5., 1e10 - 4.];
    let fit = robust(&[], &y, &spec).unwrap();
    // The extremes' clipped scores cancel. The observation at 5 also clips.
    // The five inliers sum to zero and the median absolute residual is 2.
    let scale = 2.965204437011204;
    let location = 0.7976399935560138;
    assert!(fit.iterations > 1);
    close(fit.scale, scale);
    close(fit.coefficients[0], location);
    compare(&fit.fitted, &[location; 8]);
}

#[test]
fn row_and_issuer_resampling_are_repeatable_and_leave_estimates_unchanged() {
    let mut spec = spec();
    let x: Vec<_> = (0..96).map(|i| f64::from(i % 3)).collect();
    let y: Vec<_> = x
        .iter()
        .enumerate()
        .map(|(i, xi)| 2. * xi + ((i / 3) as f64).sin() + 0.1 * (i as f64).cos())
        .collect();
    let original = robust(&x, &y, &spec).unwrap();
    let mut errors = Vec::new();
    for clustered in [false, true] {
        spec.bootstrap = Some(BootstrapSpec {
            seed: 43,
            replications: 32,
            level: 0.95,
            clusters: clustered.then(|| (0..96).map(|i| i / 3).collect()),
        });
        let fit = robust(&x, &y, &spec).unwrap();
        assert_eq!(fit, robust(&x, &y, &spec).unwrap());
        compare(&fit.coefficients, &original.coefficients);
        let inference = fit.uncertainty.unwrap();
        assert_eq!(inference.cluster_count, clustered.then_some(32));
        assert_eq!(inference.lower.as_ref().unwrap().len(), 2);
        assert_eq!(inference.upper.as_ref().unwrap().len(), 2);
        let se = inference.std_errors.unwrap();
        assert!(se.iter().all(|value| *value > 0.0));
        errors.push(se);
    }
    assert_ne!(errors[0], errors[1]);
}

#[test]
fn rejects_unresolved_scale_rank_invalid_controls_and_stalled_iterations() {
    let mut spec = spec();
    let x = [0., 1., 2., 3., 4., 5.];
    let y = [1., 3., 2., 60., 4., 5.];
    assert!(robust(&x, &x, &spec).is_err());
    assert!(robust(&x, &[1.; 6], &spec).is_err());
    assert!(robust(&[1.; 6], &y, &spec).is_err());
    assert!(robust(&x[..5], &y, &spec).is_err());
    assert!(robust(&x, &[f64::INFINITY; 6], &spec).is_err());
    spec.max_iterations = 1;
    assert!(matches!(robust(&x, &y, &spec), Err(Error::Computation(_))));
    spec.max_iterations = 0;
    assert!(matches!(robust(&x, &y, &spec), Err(Error::Validation(_))));
    spec.max_iterations = 100;
    for bad in [0., -1., f64::NAN, f64::INFINITY] {
        spec.tuning = bad;
        assert!(matches!(robust(&x, &y, &spec), Err(Error::Validation(_))));
        spec.tuning = 1.345;
        spec.tolerance = bad;
        assert!(matches!(robust(&x, &y, &spec), Err(Error::Validation(_))));
        spec.tolerance = 1e-8;
    }
    spec.names[0] = "intercept".into();
    assert!(robust(&x, &y, &spec).is_err());
}

#[test]
fn single_extreme_outlier_does_not_mask_bulk_residual_scale() {
    let spec = spec();
    let x = [0., 1., 2., 3., 4., 5., 6., 7., 8., 9.];
    let y = [0.0, 1.1, 1.9, 3.1, 3.9, 5.1, 5.9, 7.1, 7.9, 1e16];
    let fit = robust(&x, &y, &spec).unwrap();
    assert!((fit.coefficients[1] - 1.0).abs() < 0.05);

    let constant_residual = [0., 1., 2., 3., 4., 5., 6., 7., 8., 1e16];
    assert!(robust(&x, &constant_residual, &spec).is_err());
}
