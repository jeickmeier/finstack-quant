//! Regression checks for state timing, switch labels, tied threshold drivers
//! and missing observations in random-walk regressions. Holdout perturbations
//! separate fixed training estimates from subsequent filtering updates.

use super::*;
use crate::schema::series::{
    dynamic_regression_example, fitted_regression_example, regime_example, threshold_example,
};
use finstack_quant_core::Result;

fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

#[test]
fn real_time_filter_uses_frozen_training_parameters() -> Result<()> {
    let mut spec = regime_example();
    let fit = regime(&spec)?;
    assert!(fit.means[0] < fit.means[1]);
    near(fit.durations[0] * fit.transition[0][1], 1., 1e-14);
    near(fit.durations[1] * fit.transition[1][0], 1., 1e-14);
    for p in fit
        .filtered
        .iter()
        .chain(&fit.predicted)
        .chain(&fit.smoothed)
    {
        near(p[0] + p[1], 1., 1e-12);
    }
    let n = spec.y.len();
    spec.y[n - 1] = 2.;
    let updated = regime(&spec)?;
    assert_eq!(fit.predicted, updated.predicted);
    assert_eq!(fit.filtered[..n - 1], updated.filtered[..n - 1]);
    assert_ne!(fit.filtered[n - 1], updated.filtered[n - 1]);
    Ok(())
}

#[test]
fn switching_ar_matches_independent_likelihood() -> Result<()> {
    // Independent estimates in tests/reference/switching.R
    let mut spec = regime_example();
    spec.lags = 1;
    let fit = regime(&spec)?;
    near(fit.log_likelihood, -8.429550485946434, 1e-7);
    near(fit.coefficients[0][0], -2.044859597, 1e-5);
    near(fit.coefficients[0][1], -0.153697487, 1e-5);
    near(fit.coefficients[1][1], 0.009921176, 1e-5);
    assert_eq!(fit.filtered.len(), 17);
    // Same conditional model expressed with an external lag regressor.
    spec.x = spec.y[..17].to_vec();
    spec.names = vec!["prior".into()];
    spec.lags = 0;
    spec.y.remove(0);
    spec.train_rows -= 1;
    let regression = regime(&spec)?;
    near(regression.log_likelihood, fit.log_likelihood, 1e-9);
    Ok(())
}

#[test]
fn threshold_ties_and_past_outcomes() -> Result<()> {
    let mut spec = threshold_example();
    let fit = threshold(&spec)?;
    near(fit.rss, 2., 1e-12);
    near(fit.cutoff, 2., 1e-12);
    assert_eq!(fit.candidates, 3);
    assert_eq!(fit.states, vec![0, 0, 0, 0, 1, 1, 1, 1]);
    spec.driver = None;
    spec.lags = 1;
    spec.delays = vec![1, 2];
    spec.y = regime_example().y;
    let fit = threshold(&spec)?;
    assert_eq!(fit.delay, Some(2));
    near(fit.cutoff, 1.8, 1e-12);
    near(fit.rss, 29.42994138904877, 1e-10);
    Ok(())
}

#[test]
fn exposure_matches_batch_conditional_gaussian() -> Result<()> {
    let mut spec = dynamic_regression_example();
    let fit = dynamic_regression(&spec)?;
    near(fit.predicted[2], 5.1, 1e-12);
    near(fit.variance[2], 7.3, 1e-12);
    // Zero process noise gives posterior mean (X'X + I)^-1 X'y.
    spec.process_variance[0] = 0.;
    let fixed = dynamic_regression(&spec)?;
    near(fixed.predicted[2], 4.5, 1e-12);
    near(fixed.variance[2], 2.5, 1e-12);
    for &b in &fixed.states.smoothed_mean {
        near(b, 1.5, 1e-12);
    }
    Ok(())
}

#[test]
fn estimated_measurement_noise_ignores_holdout() -> Result<()> {
    let mut spec = dynamic_regression_example();
    spec.initial_covariance = vec![0.];
    spec.process_variance = vec![0.];
    spec.train_rows = Some(4);
    spec.y = vec![Some(-1.), Some(1.), Some(-3.), Some(3.), Some(100.)];
    spec.x = vec![1.; 5];
    let fit = dynamic_regression(&spec)?;
    near(fit.measurement_variance, 5., 1e-6);
    Ok(())
}

#[test]
fn reject_invalid_support() {
    let mut spec = threshold_example();
    spec.driver = Some(vec![0.; 8]);
    assert!(threshold(&spec).is_err());
    let mut spec = regime_example();
    spec.train_rows = 4;
    assert!(regime(&spec).is_err());
    let mut spec = dynamic_regression_example();
    spec.x[2] = f64::NAN;
    assert!(dynamic_regression(&spec).is_err());
    let mut spec = dynamic_regression_example();
    spec.train_rows = Some(6);
    spec.y = vec![Some(1.); 6];
    spec.x = vec![0.; 6];
    assert!(dynamic_regression(&spec).is_err());
}

#[test]
fn dynamic_variance_recovers_units_from_poor_starts() -> Result<()> {
    let mut spec = dynamic_regression_example();
    spec.train_rows = Some(10);
    spec.x = vec![1.; 11];
    spec.process_variance = vec![0.];
    spec.initial_covariance = vec![0.];
    for (scale, variance, likelihood, tol) in [
        (1000000.0, 1000000000000.0, -152.3444909116895, 10000.0),
        (1.0, 1.0, -14.189385332046726, 1e-08),
        (1e-06, 1e-12, 123.96572024759601, 1e-20),
    ] {
        spec.y = (0..10)
            .map(|i| Some(if i % 2 == 0 { scale } else { -scale }))
            .chain([None])
            .collect();
        for start in [1., variance] {
            spec.measurement_variance = start;
            let fit = dynamic_regression(&spec)?;
            near(fit.measurement_variance, variance, tol);
            near(fit.states.log_likelihood, likelihood, 1e-10);
        }
    }
    spec.y = vec![Some(2.); 11];
    spec.initial_covariance[0] = 1.;
    spec.measurement_variance = 1.;
    assert!(dynamic_regression(&spec).is_err());
    Ok(())
}

#[test]
fn fitted_variance_uses_only_training_data() -> Result<()> {
    let mut spec = fitted_regression_example();
    let fit = dynamic_regression(&spec)?;
    near(fit.measurement_variance, 21.50208878237951, 2e-6);
    assert_eq!(fit.process_variance, [0.]);
    spec.y[10] = Some(1e8);
    spec.x[11] = 1e6;
    let changed = dynamic_regression(&spec)?;
    assert_eq!(fit.iterations, changed.iterations);
    assert_eq!(fit.measurement_variance, changed.measurement_variance);
    assert_eq!(fit.process_variance, changed.process_variance);
    assert_eq!(
        fit.states.filtered_mean[..10],
        changed.states.filtered_mean[..10]
    );
    Ok(())
}

#[test]
fn rank_one_projection_uses_the_same_noise_and_gain() -> Result<()> {
    let spec = DynamicRegressionSpec {
        y: vec![Some(1.), None, Some(2.)],
        x: [16777216., -16777215.].repeat(3),
        initial_mean: vec![0.; 2],
        initial_covariance: vec![1.; 4],
        names: vec!["a".into(), "b".into()],
        measurement_variance: 0.01,
        process_variance: vec![0.; 2],
        train_rows: None,
    };
    let fit = dynamic_regression(&spec)?;
    near(fit.variance[0], 1.01, 1e-12);
    near(fit.variance[2], 0.0199009900990099, 1e-12);
    near(fit.predicted[2], 0.9900990099009901, 1e-12);
    for b in &fit.states.filtered_mean[..4] {
        near(*b, 0.9900990099009901, 1e-12);
    }
    for v in &fit.states.filtered_covariance[..8] {
        near(*v, 0.009900990099009901, 1e-12);
    }
    for b in fit.states.smoothed_mean {
        near(b, 1.492537313432836, 1e-12);
    }
    for v in fit.states.smoothed_covariance {
        near(v, 0.004975124378109453, 1e-12);
    }
    let mut first = spec;
    first.y[2] = None;
    near(
        dynamic_regression(&first)?.states.log_likelihood,
        -1.4189632035817517,
        1e-12,
    );
    first.x = [4503599627370496., -4503599627370495.].repeat(3);
    near(dynamic_regression(&first)?.variance[0], 1.01, 1e-12);
    Ok(())
}

#[test]
fn state_design_needs_variation_within_each_state() -> Result<()> {
    let mut spec = RegimeSpec {
        names: vec!["x".into()],
        lags: 0,
        train_rows: 100,
        x: vec![0.; 50],
        y: vec![],
    };
    spec.x.extend([1., -1.].repeat(25));
    spec.y = spec
        .x
        .iter()
        .enumerate()
        .map(|(i, &x)| (if x == 0. { -3. } else { 3. + 0.5 * x }) + 0.03 * ((i % 7) as f64 - 3.))
        .collect();
    for step in [0., 1e-12] {
        for (i, v) in spec.x[..50].iter_mut().enumerate() {
            *v = step * (i % 3) as f64;
        }
        assert!(regime(&spec).unwrap_err().to_string().contains("full-rank"));
    }
    // Give both states full-rank predictors, then reverse the input columns.
    spec.names = vec!["first".into(), "second".into()];
    spec.x = (0..100)
        .flat_map(|i| [f64::from(i % 5) - 2., f64::from(i % 4) - 1.])
        .collect();
    let fit = regime(&spec)?;
    spec.names.reverse();
    for row in spec.x.as_chunks_mut::<2>().0 {
        row.reverse();
    }
    let changed = regime(&spec)?;
    near(fit.log_likelihood, changed.log_likelihood, 1e-8);
    for i in [0, 1] {
        near(fit.coefficients[i][1], changed.coefficients[i][2], 1e-8);
        near(fit.coefficients[i][2], changed.coefficients[i][1], 1e-8);
    }
    Ok(())
}

#[test]
fn changing_exposure_matches_batch_likelihood_in_two_units() -> Result<()> {
    let mut spec = fitted_regression_example();
    spec.x = vec![1.; 10];
    for (unit, measurement, process, likelihood, tolerance) in [
        (
            1.,
            0.4766579291422691,
            1.9962487296975147,
            -19.097581465849522,
            2e-6,
        ),
        (
            1e6,
            476657929142.2691,
            1996248729697.5146,
            -157.25268704549225,
            2e6,
        ),
    ] {
        spec.y = [1., 2., 1., 4., 3., 5., 6., 7., 6., 9.]
            .into_iter()
            .map(|v| Some(unit * v))
            .collect();
        spec.initial_covariance[0] = unit * unit;
        let fit = dynamic_regression(&spec)?;
        near(fit.measurement_variance, measurement, tolerance);
        near(fit.process_variance[0], process, tolerance);
        near(fit.states.log_likelihood, likelihood, 1e-10);
    }
    Ok(())
}
