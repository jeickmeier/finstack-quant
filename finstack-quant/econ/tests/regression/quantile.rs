//! Quantile fit and prediction against independent LP solutions and hand examples.
use finstack_quant_econ::{BootstrapSpec, QuantileFit, QuantileSpec, predict_quantile, quantile};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: QuantileSpec,
    x: Vec<f64>,
    y: Vec<f64>,
    holdout: Vec<f64>,
    coefficients: Vec<Vec<f64>>,
    fitted: Vec<Vec<f64>>,
    objectives: Vec<f64>,
    predictions: Vec<Vec<f64>>,
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
        "{actual} vs {expected}"
    );
}

fn compare(actual: &[Vec<f64>], expected: &[Vec<f64>]) {
    assert_eq!(actual.len(), expected.len());
    for (row, reference) in actual.iter().zip(expected) {
        assert_eq!(row.len(), reference.len());
        for (&a, &b) in row.iter().zip(reference) {
            close(a, b);
        }
    }
}

fn constant(quantiles: &[f64]) -> QuantileSpec {
    QuantileSpec {
        names: vec![],
        intercept: true,
        quantiles: quantiles.to_vec(),
        bootstrap: None,
    }
}

#[test]
fn unique_fits_objectives_and_holdout_predictions_match_r_quantreg() {
    let suite = load_suite_from_str::<Case>(include_str!("../golden/quantile.json")).unwrap();
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let fit = quantile(&case.x, &case.y, &case.spec).unwrap();
        compare(&fit.coefficients, &case.coefficients);
        compare(&fit.fitted, &case.fitted);
        assert_eq!(fit.quantiles, case.spec.quantiles);
        assert_eq!(fit.n_obs, case.y.len());
        assert!(fit.uncertainty.is_none());
        for (j, &expected) in case.objectives.iter().enumerate() {
            close(fit.objectives[j], expected);
            assert!(fit.feasibility[j] <= 1e-8);
            assert!(fit.duality_gaps[j] < 1e-8 * (1.0 + expected));
            for (i, &y) in case.y.iter().enumerate() {
                close(fit.residuals[j][i] + fit.fitted[j][i], y);
            }
        }
        let saved: QuantileFit =
            serde_json::from_slice(&serde_json::to_vec(&fit).unwrap()).unwrap();
        let forecast = predict_quantile(&saved, &case.holdout, &case.spec.names).unwrap();
        compare(&forecast.predictions, &case.predictions);
        if case.spec.intercept {
            assert_eq!(fit.crossings, 1);
            assert_eq!(forecast.crossings, 2);
        }
        assert!(predict_quantile(&fit, &case.holdout, &["z".into(), "x".into()]).is_err());
    }
}

#[test]
fn empirical_quantiles_handle_rare_tails_and_nonunique_medians() {
    let fit = quantile(
        &[],
        &[0., 1., 3., 5., 100.],
        &constant(&[0.001, 0.5, 0.999]),
    )
    .unwrap();
    assert_eq!(fit.names, ["intercept"]);
    assert_eq!(fit.crossings, 0);
    let p = predict_quantile(&fit, &[], &[]).unwrap();
    assert!(p.predictions[0][0].abs() < 1e-7);
    close(p.predictions[1][0], 3.);
    close(p.predictions[2][0], 100.);
    close(fit.objectives[1], 52.);
    // Any point of [2, 4] has the same minimum check loss.
    let tied = quantile(&[], &[2., 2., 4., 4.], &constant(&[0.5])).unwrap();
    assert!((2.0 - 1e-9..=4.0 + 1e-9).contains(&tied.coefficients[0][0]));
    close(tied.objectives[0], 2.);
    assert!(tied.duality_gaps[0] < 1e-8);
    let extreme = quantile(&[], &[0., 1., 3., 5., 1e30], &constant(&[0.5])).unwrap();
    assert_eq!(extreme.coefficients[0][0], 3.);
}

#[test]
fn group_medians_reject_unresolved_complementary_slackness() {
    let mut groups = constant(&[0.5]);
    groups.names.push("group".into());
    let x = [0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
    let mut y = [0., 1., 3., 5., 8., 1., 2., 4., 6., 9.];
    // Group medians of 3 and 4 imply intercept 3 and slope 1.
    let fit = quantile(&x, &y, &groups).expect("well-scaled group medians");
    compare(&fit.coefficients, &[vec![3., 1.]]);

    // The medians are unchanged, but a global scale of 1e30 hides local
    // residual errors. The solver must reject the uncertified optimum.
    y[4] = 1e30;
    let error = quantile(&x, &y, &groups).expect_err("unresolved group medians");
    assert!(
        matches!(&error, finstack_quant_core::Error::Computation(message)
            if message == "quantile 0.5 has unresolved complementary slackness at row 0"),
        "{error}"
    );
}

#[test]
fn prediction_keeps_crossings_and_original_units() {
    // Separate empirical distributions at x=0 and x=1 have quartile
    // spreads of 2 and 6. Extrapolation to x=-1 inverts the quartiles.
    let mut spec = constant(&[0.25, 0.75]);
    spec.names.push("driver".into());
    let y = [1., 2., 3., 4., 5., 2., 3., 6., 9., 10.];
    let x = [0., 0., 0., 0., 0., 1e-12, 1e-12, 1e-12, 1e-12, 1e-12];
    let fit = quantile(&x, &y, &spec).unwrap();
    assert_eq!(fit.crossings, 0);
    let out = predict_quantile(&fit, &[-1e-12], &spec.names).unwrap();
    compare(&out.predictions, &[vec![1.], vec![-1.]]);
    assert_eq!(out.crossings, 1);
    let mut shifted = fit;
    for beta in &mut shifted.coefficients {
        beta[0] += 1e9;
    }
    let translated = predict_quantile(&shifted, &[-1e-12], &spec.names).unwrap();
    assert_eq!(translated.crossings, 1);
}

#[test]
fn one_design_predicts_all_deciles_and_rejects_late_invalid_coefficients() {
    let names = vec!["first".to_owned(), "second".to_owned()];
    // Each column selects one of two groups with different empirical deciles.
    // Negating the second indicator reverses all eight adjacent comparisons.
    let mut x = Vec::new();
    let mut y = Vec::new();
    for i in 0..11 {
        x.extend([1., 0., 0., 1.]);
        y.extend([f64::from(i), f64::from(i + 11)]);
    }
    for count in [1, 3, 9] {
        let spec = QuantileSpec {
            names: names.clone(),
            intercept: false,
            quantiles: (1..=count).map(|i| f64::from(i) / 10.).collect(),
            bootstrap: None,
        };
        let mut fit = quantile(&x, &y, &spec).unwrap();
        let holdout = [1., 0., 0., -1.];
        let out = predict_quantile(&fit, &holdout, &names).unwrap();
        assert_eq!(out.crossings, fit.quantiles.len() - 1);
        for (idx, row) in out.predictions.iter().enumerate() {
            close(row[0], idx as f64 + 1.);
            close(row[1], -(idx as f64 + 12.));
        }
        let reversed = [names[1].clone(), names[0].clone()];
        assert!(predict_quantile(&fit, &holdout, &reversed).is_err());
        assert!(predict_quantile(&fit, &holdout[..3], &names).is_err());
        assert!(predict_quantile(&fit, &[], &names).is_err());
        assert!(predict_quantile(&fit, &[1., f64::NAN], &names).is_err());
        fit.coefficients.last_mut().unwrap()[1] = f64::NAN;
        assert!(predict_quantile(&fit, &holdout, &names).is_err());
        fit.coefficients.last_mut().unwrap().pop();
        assert!(predict_quantile(&fit, &holdout, &names).is_err());
    }
}

#[test]
fn bootstrap_resamples_all_quantiles_together_and_reports_rank_failures() {
    let mut spec = constant(&[0.25, 0.75]);
    let y = [0., 1., 2., 3., 4., 5., 6., 7., 8.];
    for clusters in [None, Some(vec![3, 3, 3, 4, 4, 4, 7, 7, 7])] {
        let count = clusters.as_ref().map(|_| 3);
        spec.bootstrap = Some(BootstrapSpec {
            seed: 11,
            replications: 24,
            level: 0.9,
            clusters,
        });
        let a = quantile(&[], &y, &spec).unwrap().uncertainty.unwrap();
        let b = quantile(&[], &y, &spec).unwrap().uncertainty.unwrap();
        assert_eq!(a, b);
        assert_eq!(a.cluster_count, count);
        assert_eq!(a.failed, 0);
        assert_eq!(a.std_errors.unwrap().len(), 2);
        for (&lo, hi) in a.lower.unwrap().iter().zip(a.upper.unwrap()) {
            assert!(lo <= hi);
        }
    }
    // Each issuer supplies just one distinct predictor. Drawing one
    // issuer twice makes the design rank deficient for both quantiles.
    spec.names.push("group".into());
    spec.bootstrap.as_mut().unwrap().clusters = Some(vec![1, 1, 1, 1, 2, 2, 2, 2, 2]);
    let fit = quantile(&[0., 0., 0., 0., 1., 1., 1., 1., 1.], &y, &spec).unwrap();
    let inference = fit.uncertainty.unwrap();
    assert!(inference.failed > 1);
    assert!(inference.std_errors.is_none());
    assert!(inference.lower.is_none() && inference.upper.is_none());
    assert!(!inference.warnings.is_empty());
}

#[test]
fn invalid_probabilities_ranks_and_malformed_predictions_are_rejected() {
    let y = [0., 1., 2., 3., 4.];
    for probs in [&[][..], &[0.], &[1.], &[f64::NAN], &[0.4, 0.4], &[0.9, 0.1]] {
        assert!(quantile(&[], &y, &constant(probs)).is_err());
    }
    let mut spec = constant(&[0.5]);
    spec.names.push("x".into());
    assert!(quantile(&[1.; 5], &y, &spec).is_err());
    assert!(quantile(&[0.; 4], &y, &spec).is_err());
    assert!(quantile(&y, &[f64::NAN; 5], &spec).is_err());
    let mut fit = quantile(&y, &[1., 2., 1., 3., 7.], &spec).unwrap();
    assert!(predict_quantile(&fit, &[f64::INFINITY], &spec.names).is_err());
    fit.coefficients[0].clear();
    assert!(predict_quantile(&fit, &[1.], &spec.names).is_err());
    fit.coefficients.clear();
    assert!(predict_quantile(&fit, &[1.], &spec.names).is_err());
}

#[test]
fn shifted_complementarity_non_dyadic_ties_and_residual_validation() {
    let mid = quantile(&[], &[1., 2., 3., 4., 5.], &constant(&[0.2, 0.8])).unwrap();
    compare(&mid.coefficients, &[vec![1.5], vec![4.5]]);

    let x = [-2., -1., 0., 1., 2.];
    let y = [1e10 - 2.0, 1e10 - 1.0, 1e10, 1e10 + 1.0, 1e10 + 2.0];
    let spec = QuantileSpec {
        names: vec!["x".into()],
        intercept: true,
        quantiles: vec![0.5],
        bootstrap: None,
    };
    let shifted = quantile(&x, &y, &spec).unwrap();
    assert!((shifted.coefficients[0][0] - 1e10).abs() < 1e-4);
    assert!((shifted.coefficients[0][1] - 1.0).abs() < 1e-6);

    let mut bad = shifted;
    bad.residuals.clear();
    assert!(predict_quantile(&bad, &[0.], &spec.names).is_err());
}
