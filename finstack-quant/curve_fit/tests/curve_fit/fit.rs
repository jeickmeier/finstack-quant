//! `fit` and `predict`: the solve, the clamp, cohorts, weights and
//! categorical effects, reached only through the public entry points.

use finstack_quant_core::math::stats::ols;
use finstack_quant_curve_fit::{Outcome, fit};
use serde_json::json;

use crate::common::{
    floats, max_abs_diff, pooled, spec, spread, strings, table, with, x_only, xyw,
};

/// A smooth target with a wiggle the spline cannot follow exactly.
fn target(x: f64, index: usize) -> f64 {
    50.0 + 20.0 * x.ln_1p() + 4.0 * (1.3 * index as f64).sin()
}

fn sample(count: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let x = spread(count, 0.5, 11.0);
    let y = x
        .iter()
        .enumerate()
        .map(|(index, x)| target(*x, index))
        .collect();
    let w = (0..count).map(|index| 0.5 + (index % 4) as f64).collect();
    (x, y, w)
}

#[test]
fn an_unpenalized_unit_weight_fit_equals_ordinary_least_squares() {
    // The natural cubic splines on three knots are spanned by 1, x and one
    // truncated-power function. Regressing on that basis with core's
    // SVD-based OLS reaches the same fitted values by another basis and
    // another solver.
    let knots = [2.0, 5.0, 9.0];
    let (x, y, _) = sample(30);
    let w = vec![1.0; x.len()];
    let model = fit(&spec(pooled(&knots, 0.0)), &xyw(&x, &y, &w)).expect("fit");
    assert_eq!(
        model.get_diagnostics().cohorts[0].outcome,
        Outcome::Converged {}
    );
    let fitted = model.predict(&x_only(&x)).expect("predict");

    let cube = |value: f64| value.max(0.0).powi(3);
    let truncated = |x: f64| {
        (cube(x - knots[0]) - cube(x - knots[2])) / (knots[2] - knots[0])
            - (cube(x - knots[1]) - cube(x - knots[2])) / (knots[2] - knots[1])
    };
    let features: Vec<f64> = x.iter().flat_map(|x| [*x, truncated(*x)]).collect();
    let reference = ols(&features, x.len(), 2, &y, true).expect("ols");
    let ours: Vec<f64> = y
        .iter()
        .zip(&fitted)
        .map(|(y, fitted)| y - fitted)
        .collect();
    assert!(max_abs_diff(&ours, &reference.residuals) < 1e-9);

    let edf = model.get_diagnostics().cohorts[0]
        .degrees_of_freedom
        .expect("converged");
    assert!((edf - 3.0).abs() < 1e-9, "{edf}");
}

#[test]
fn a_heavy_curvature_penalty_gives_the_weighted_least_squares_line() {
    // The penalty leaves constants and straight lines free and nothing
    // else, so its limit is the weighted regression line. The distance to
    // the line falls as one over the penalty weight; a weight far beyond
    // this one costs digits instead, because the scaled pivot falls at the
    // same rate (see the identifiability tests).
    let (x, y, w) = sample(40);
    let model = fit(&spec(pooled(&[1.0, 3.0, 6.0, 10.0], 1e8)), &xyw(&x, &y, &w)).expect("fit");
    let fitted = model.predict(&x_only(&x)).expect("predict");

    let total: f64 = w.iter().sum();
    let mean_x = x.iter().zip(&w).map(|(x, w)| x * w).sum::<f64>() / total;
    let mean_y = y.iter().zip(&w).map(|(y, w)| y * w).sum::<f64>() / total;
    let covariance: f64 = x
        .iter()
        .zip(&y)
        .zip(&w)
        .map(|((x, y), w)| w * (x - mean_x) * (y - mean_y))
        .sum();
    let variance: f64 = x
        .iter()
        .zip(&w)
        .map(|(x, w)| w * (x - mean_x).powi(2))
        .sum();
    let slope = covariance / variance;
    let line: Vec<f64> = x.iter().map(|x| mean_y + slope * (x - mean_x)).collect();
    assert!(max_abs_diff(&fitted, &line) < 1e-4);

    let edf = model.get_diagnostics().cohorts[0]
        .degrees_of_freedom
        .expect("converged");
    assert!((edf - 2.0).abs() < 1e-5, "{edf}");
}

#[test]
fn predictions_are_flat_outside_the_range_the_cohort_was_fitted_on() {
    let (x, y, w) = sample(30);
    let low = x.iter().copied().fold(f64::INFINITY, f64::min);
    let high = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Knots beyond the data on both sides, so the range ends lie on the
    // spline proper and not on a boundary knot.
    let model = fit(&spec(pooled(&[0.0, 4.0, 8.0, 14.0], 0.5)), &xyw(&x, &y, &w)).expect("fit");
    let at = model
        .predict(&x_only(&[
            low,
            high,
            low - 0.25,
            low - 100.0,
            high + 0.25,
            high + 100.0,
        ]))
        .expect("predict");
    assert_eq!(at[2], at[0]);
    assert_eq!(at[3], at[0]);
    assert_eq!(at[4], at[1]);
    assert_eq!(at[5], at[1]);
    // Inside the range the curve is not flat.
    let inside = model
        .predict(&x_only(&[low + 0.25, high - 0.25]))
        .expect("predict");
    assert!((inside[0] - at[0]).abs() > 1e-3);
    assert!((inside[1] - at[1]).abs() > 1e-3);
}

/// Two cohorts in one table, with the rows of `B` before the rows of `A`
/// when `b_first` is set and interleaved otherwise.
fn two_cohorts(b_first: bool) -> finstack_quant_core::table::TableEnvelope {
    let (x, y, w) = sample(24);
    let mut rows: Vec<(String, f64, f64, f64)> = Vec::new();
    for index in 0..x.len() {
        let cohort = if index % 2 == 0 { "A" } else { "B" };
        let shift = if cohort == "A" { 0.0 } else { 30.0 };
        rows.push((cohort.to_string(), x[index], y[index] + shift, w[index]));
    }
    if b_first {
        // A stable sort keeps each cohort's rows in their original order.
        rows.sort_by(|left, right| right.0.cmp(&left.0));
    }
    table(vec![
        strings(
            "rating",
            &rows.iter().map(|row| row.0.clone()).collect::<Vec<_>>(),
        ),
        floats("x", &rows.iter().map(|row| row.1).collect::<Vec<_>>()),
        floats("y", &rows.iter().map(|row| row.2).collect::<Vec<_>>()),
        floats("w", &rows.iter().map(|row| row.3).collect::<Vec<_>>()),
    ])
}

fn by_rating(levels: &[&str]) -> serde_json::Value {
    with(
        pooled(&[1.0, 4.0, 8.0], 1.0),
        "/cohort",
        json!({ "mode": "independent", "column": "rating", "levels": levels }),
    )
}

#[test]
fn cohorts_are_reported_in_declared_order_whatever_the_row_order() {
    let model = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(false)).expect("fit");
    let reordered = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(true)).expect("fit");
    assert_eq!(model.get_diagnostics(), reordered.get_diagnostics());
    let labels: Vec<&str> = model
        .get_diagnostics()
        .cohorts
        .iter()
        .map(|cohort| cohort.cohort.as_str())
        .collect();
    assert_eq!(labels, ["A", "B"]);

    // Declaring the cohorts the other way round reverses the report and
    // changes no number.
    let swapped = fit(&spec(by_rating(&["B", "A"])), &two_cohorts(false)).expect("fit");
    assert_eq!(
        swapped.get_diagnostics().cohorts[0],
        model.get_diagnostics().cohorts[1]
    );
    assert_eq!(
        swapped.get_diagnostics().cohorts[1],
        model.get_diagnostics().cohorts[0]
    );

    let grid = table(vec![
        strings("rating", &["A", "B", "A", "B"]),
        floats("x", &[2.0, 2.0, 7.5, 7.5]),
    ]);
    let values = model.predict(&grid).expect("predict");
    assert_eq!(values, reordered.predict(&grid).expect("predict"));
    assert_eq!(values, swapped.predict(&grid).expect("predict"));
    // The cohorts are different curves.
    assert!((values[1] - values[0]).abs() > 10.0);
}

#[test]
fn a_cohort_is_fitted_from_its_own_rows_alone() {
    let both = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(false)).expect("fit");
    // The same rows of `A` as a pooled table.
    let (x, y, w) = sample(24);
    let keep = |values: &[f64]| -> Vec<f64> { values.iter().copied().step_by(2).collect() };
    let alone = fit(
        &spec(pooled(&[1.0, 4.0, 8.0], 1.0)),
        &xyw(&keep(&x), &keep(&y), &keep(&w)),
    )
    .expect("fit");
    let grid = [1.0, 3.3, 6.0, 9.5];
    let from_both = both
        .predict(&table(vec![
            strings("rating", &["A"; 4]),
            floats("x", &grid),
        ]))
        .expect("predict");
    assert_eq!(from_both, alone.predict(&x_only(&grid)).expect("predict"));
}

#[test]
fn a_per_cohort_hyperparameter_applies_to_its_own_cohort() {
    let per_cohort = with(
        by_rating(&["A", "B"]),
        "/search/values/lambda",
        json!({ "per_cohort": { "A": 1.0, "B": 1e8 } }),
    );
    let model = fit(&spec(per_cohort), &two_cohorts(false)).expect("fit");
    let scalar = fit(&spec(by_rating(&["A", "B"])), &two_cohorts(false)).expect("fit");
    let cohorts = &model.get_diagnostics().cohorts;
    assert_eq!(cohorts[0], scalar.get_diagnostics().cohorts[0]);
    // The heavily penalized cohort is a straight line.
    assert!((cohorts[1].degrees_of_freedom.expect("converged") - 2.0).abs() < 1e-5);
}

#[test]
fn the_diagnostics_report_the_weights_as_given_and_their_kish_size() {
    let x = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let y = [3.0, 5.0, 4.0, 6.0, 7.0, 6.5];
    let w = [1.0, 2.0, 3.0, 4.0, 2.0, 2.0];
    let model = fit(&spec(pooled(&[1.0, 3.5, 6.0], 1.0)), &xyw(&x, &y, &w)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.observations, 6);
    assert_eq!(cohort.weight_sum, 14.0);
    // (1 + 2 + 3 + 4 + 2 + 2)^2 / (1 + 4 + 9 + 16 + 4 + 4) = 196 / 38.
    assert!((cohort.effective_sample_size - 196.0 / 38.0).abs() < 1e-12);
    assert_eq!(cohort.iterations, 0);
    assert_eq!(cohort.scale, None);
    assert_eq!(cohort.threshold, None);
}

#[test]
fn scaling_every_weight_and_every_lambda_by_one_factor_leaves_the_fit_unchanged() {
    let (x, y, w) = sample(40);
    let knots = [1.0, 3.0, 6.0, 10.0];
    let base = fit(&spec(pooled(&knots, 2.0)), &xyw(&x, &y, &w)).expect("fit");
    let factor = 250.0;
    let scaled_w: Vec<f64> = w.iter().map(|w| w * factor).collect();
    let scaled = fit(&spec(pooled(&knots, 2.0 * factor)), &xyw(&x, &y, &scaled_w)).expect("fit");
    let grid = x_only(&spread(15, 0.5, 11.0));
    let left = base.predict(&grid).expect("predict");
    let right = scaled.predict(&grid).expect("predict");
    assert!(max_abs_diff(&left, &right) < 1e-9);
    // Raw weights are used as given: the same lambda with larger weights is
    // a different, less smooth fit.
    let rougher = fit(&spec(pooled(&knots, 2.0)), &xyw(&x, &y, &scaled_w)).expect("fit");
    assert!(max_abs_diff(&left, &rougher.predict(&grid).expect("predict")) > 1e-3);
}

#[test]
fn effective_sample_size_weights_do_not_depend_on_the_scale_of_the_column() {
    let (x, y, w) = sample(40);
    let knots = [1.0, 3.0, 6.0, 10.0];
    let scheme = with(
        pooled(&knots, 2.0),
        "/weights",
        json!({ "kind": "effective_sample_size", "column": "w" }),
    );
    let base = fit(&spec(scheme.clone()), &xyw(&x, &y, &w)).expect("fit");
    let scaled_w: Vec<f64> = w.iter().map(|w| w * 1e6).collect();
    let scaled = fit(&spec(scheme), &xyw(&x, &y, &scaled_w)).expect("fit");
    let grid = x_only(&spread(15, 0.5, 11.0));
    assert!(
        max_abs_diff(
            &base.predict(&grid).expect("predict"),
            &scaled.predict(&grid).expect("predict")
        ) < 1e-9
    );

    // Rescaling the weights to sum to the Kish size is the raw fit with
    // lambda multiplied by sum(w) / n_eff.
    let cohort = &base.get_diagnostics().cohorts[0];
    let ratio = cohort.weight_sum / cohort.effective_sample_size;
    let raw = fit(&spec(pooled(&knots, 2.0 * ratio)), &xyw(&x, &y, &w)).expect("fit");
    assert!(
        max_abs_diff(
            &base.predict(&grid).expect("predict"),
            &raw.predict(&grid).expect("predict")
        ) < 1e-9
    );
}

/// A pooled spec with a spline and one categorical in column `level`.
fn with_categorical(unseen: &str, ridge: f64) -> serde_json::Value {
    let mut value = pooled(&[1.0, 4.0, 8.0], 1.0);
    value["terms"].as_array_mut().expect("terms").push(json!({
        "kind": "categorical", "name": "ccy", "column": "level", "unseen": unseen,
        "scope": "per_cohort",
        "penalties": [{ "kind": "ridge", "weight": "ridge" }]
    }));
    value["search"]["values"]["ridge"] = json!({ "scalar": ridge });
    value
}

fn categorical_sample() -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<&'static str>) {
    let (x, mut y, w) = sample(36);
    let levels: Vec<&str> = (0..x.len())
        .map(|index| ["USD", "EUR", "USD", "GBP", "USD", "EUR"][index % 6])
        .collect();
    for (y, level) in y.iter_mut().zip(&levels) {
        *y += match *level {
            "EUR" => -6.0,
            "GBP" => 11.0,
            _ => 1.5,
        };
    }
    (x, y, w, levels)
}

#[test]
fn categorical_effects_sum_to_zero_over_the_weighted_mix() {
    let (x, y, w, levels) = categorical_sample();
    let data = table(vec![
        floats("x", &x),
        floats("y", &y),
        floats("w", &w),
        strings("level", &levels),
    ]);
    let model = fit(&spec(with_categorical("zero", 0.25)), &data).expect("fit");
    assert_eq!(
        model.get_diagnostics().cohorts[0].outcome,
        Outcome::Converged {}
    );

    // An unseen level under `zero` is the base curve, so each effect is a
    // difference of two predictions at one x.
    let at = model
        .predict(&table(vec![
            floats("x", &[5.0; 4]),
            strings("level", &["EUR", "GBP", "USD", "JPY"]),
        ]))
        .expect("predict");
    let effects = [at[0] - at[3], at[1] - at[3], at[2] - at[3]];
    let total: f64 = w.iter().sum();
    let share = |name: &str| -> f64 {
        w.iter()
            .zip(&levels)
            .filter(|(_, level)| **level == name)
            .map(|(w, _)| w)
            .sum::<f64>()
            / total
    };
    let weighted =
        share("EUR") * effects[0] + share("GBP") * effects[1] + share("USD") * effects[2];
    assert!(weighted.abs() < 1e-9, "{weighted}");
    // The effects have the signs and order of the shifts that built the data.
    assert!(effects[0] < effects[2] && effects[2] < effects[1]);
    // The effect does not depend on x: the model is additive.
    let elsewhere = model
        .predict(&table(vec![
            floats("x", &[2.0; 2]),
            strings("level", &["GBP", "JPY"]),
        ]))
        .expect("predict");
    assert!((elsewhere[0] - elsewhere[1] - effects[1]).abs() < 1e-9);
}

#[test]
fn a_single_level_categorical_has_an_effect_of_zero() {
    let (x, y, w) = sample(20);
    let levels = vec!["USD"; x.len()];
    let data = table(vec![
        floats("x", &x),
        floats("y", &y),
        floats("w", &w),
        strings("level", &levels),
    ]);
    let model = fit(&spec(with_categorical("zero", 0.25)), &data).expect("fit");
    let at = model
        .predict(&table(vec![
            floats("x", &[3.0, 3.0]),
            strings("level", &["USD", "EUR"]),
        ]))
        .expect("predict");
    assert_eq!(at[0], at[1]);
    // And the fit is the fit without the term.
    let plain = fit(&spec(pooled(&[1.0, 4.0, 8.0], 1.0)), &xyw(&x, &y, &w)).expect("fit");
    assert!((at[0] - plain.predict(&x_only(&[3.0])).expect("predict")[0]).abs() < 1e-9);
}

#[test]
fn the_fit_is_reproduced_bit_for_bit_from_equal_input() {
    let (x, y, w, levels) = categorical_sample();
    let data = table(vec![
        floats("x", &x),
        floats("y", &y),
        floats("w", &w),
        strings("level", &levels),
    ]);
    let huber = with(
        with_categorical("zero", 0.25),
        "/loss",
        json!({ "kind": "huber", "multiple": 1.345, "floor": 0.01, "burn_in": 3 }),
    );
    let first = fit(&spec(huber.clone()), &data).expect("fit");
    let second = fit(&spec(huber), &data).expect("fit");
    assert_eq!(first.get_diagnostics(), second.get_diagnostics());
    let bits = |values: Vec<f64>| -> Vec<u64> { values.into_iter().map(f64::to_bits).collect() };
    assert_eq!(
        bits(first.predict(&data).expect("predict")),
        bits(second.predict(&data).expect("predict"))
    );
}
