//! The Huber loss: its scale, its fixed point, its budget and what it buys.

use finstack_quant_curve_fit::{Outcome, fit};
use serde_json::{Value, json};

use crate::common::{max_abs_diff, pooled, spec, spread, with, x_only, xyw};

const KNOTS: [f64; 5] = [1.0, 2.5, 5.0, 7.5, 10.0];

fn huber(lambda: f64, burn_in: u32) -> Value {
    with(
        pooled(&KNOTS, lambda),
        "/loss",
        json!({ "kind": "huber", "multiple": 1.345, "floor": 0.01, "burn_in": burn_in }),
    )
}

/// A smooth curve with small deterministic noise and four gross outliers.
fn contaminated(count: usize, outlier: f64) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let x = spread(count, 0.6, 10.5);
    let mut y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(index, x)| 40.0 + 12.0 * x.ln_1p() + 2.0 * (2.9 * index as f64).sin())
        .collect();
    for index in [6, 18, 32, 43] {
        if index < count {
            y[index] += outlier;
        }
    }
    let w = (0..count)
        .map(|index| 0.75 + (index % 3) as f64 / 2.0)
        .collect();
    (x, y, w)
}

/// Smallest value at which the cumulative weight, ascending with ties in
/// row order, reaches half the total: written here independently of the
/// crate.
fn weighted_median(values: &[f64], weights: &[f64]) -> f64 {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|left, right| values[*left].total_cmp(&values[*right]));
    let total: f64 = order.iter().map(|index| weights[*index]).sum();
    let mut cumulative = 0.0;
    for index in order {
        cumulative += weights[index];
        if cumulative >= total / 2.0 {
            return values[index];
        }
    }
    f64::NAN
}

#[test]
fn with_no_burn_in_the_scale_is_the_weighted_mad_of_the_squared_loss_residuals() {
    let (x, y, w) = contaminated(50, 60.0);
    let data = xyw(&x, &y, &w);
    let start = fit(&spec(pooled(&KNOTS, 1.5)), &data).expect("fit");
    let fitted = start.predict(&x_only(&x)).expect("predict");
    let residuals: Vec<f64> = y
        .iter()
        .zip(&fitted)
        .map(|(y, fitted)| y - fitted)
        .collect();
    let centre = weighted_median(&residuals, &w);
    let deviations: Vec<f64> = residuals.iter().map(|r| (r - centre).abs()).collect();
    let expected = 1.4826 * weighted_median(&deviations, &w);

    let robust = fit(&spec(huber(1.5, 0)), &data).expect("fit");
    let cohort = &robust.get_diagnostics().cohorts[0];
    assert_eq!(cohort.outcome, Outcome::Converged {});
    let scale = cohort.scale.expect("huber");
    assert!(
        (scale - expected).abs() < 1e-9 * expected,
        "{scale} {expected}"
    );
    let threshold = cohort.threshold.expect("huber");
    assert!((threshold - 1.345 * scale).abs() < 1e-12 * threshold);
}

#[test]
fn the_fixed_point_satisfies_the_huber_estimating_equation_at_the_frozen_scale() {
    // The basis holds the constants and the straight lines, and the penalty
    // leaves both free, so the estimating equation has two rows that need
    // no access to the basis:
    //     sum w psi(r) = 0   and   sum w x psi(r) = 0,
    // with psi the residual clipped to the frozen threshold.
    let (x, y, w) = contaminated(50, 60.0);
    let model = fit(&spec(huber(1.5, 3)), &xyw(&x, &y, &w)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.outcome, Outcome::Converged {});
    assert!(
        cohort.iterations > 3,
        "the stop test runs only after the freeze"
    );
    let threshold = cohort.threshold.expect("huber");
    let fitted = model.predict(&x_only(&x)).expect("predict");
    let mut level = 0.0;
    let mut slope = 0.0;
    let mut clipped = 0;
    for index in 0..x.len() {
        let residual = y[index] - fitted[index];
        let psi = residual.clamp(-threshold, threshold);
        if psi != residual {
            clipped += 1;
        }
        level += w[index] * psi;
        slope += w[index] * x[index] * psi;
    }
    let total: f64 = w.iter().sum();
    assert!(level.abs() < 1e-7 * total * threshold, "{level}");
    assert!(slope.abs() < 1e-7 * total * threshold * 10.0, "{slope}");
    // The four outliers, at least, are clipped.
    assert!(clipped >= 4, "{clipped}");
}

#[test]
fn moderately_contaminated_cohorts_converge_in_tens_of_solves() {
    // Twelve to eighty rows with at most four gross outliers, over a range
    // of burn-ins and penalties.
    let mut largest = 0;
    for count in [12, 20, 35, 50, 80] {
        for outlier in [0.0, 25.0, 400.0] {
            for burn_in in [0, 3, 8] {
                for lambda in [0.0, 1.5, 200.0] {
                    let (x, y, w) = contaminated(count, outlier);
                    let model = fit(&spec(huber(lambda, burn_in)), &xyw(&x, &y, &w)).expect("fit");
                    let cohort = &model.get_diagnostics().cohorts[0];
                    assert_eq!(
                        cohort.outcome,
                        Outcome::Converged {},
                        "count {count}, outlier {outlier}, burn_in {burn_in}, lambda {lambda}"
                    );
                    largest = largest.max(cohort.iterations);
                }
            }
        }
    }
    assert!(largest <= 50, "largest iteration count {largest}");
}

#[test]
fn a_small_heavily_contaminated_cohort_needs_a_budget_in_the_hundreds() {
    // Eight rows, two of them far off the curve, four coefficients: the
    // slowest case of the crate's bench report. The loop converges linearly,
    // so a budget of 100 runs out at this tolerance and one of 400, the
    // README example's, is more than twice what the cohort needs.
    let x = spread(8, 1.0, 20.0);
    let y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(index, x)| {
            let outlier = if index % 4 == 3 { 150.0 } else { 0.0 };
            40.0 + 60.0 * (1.0 - (-x / 6.0).exp()) + 4.0 * (index as f64 * 12.9898).sin() + outlier
        })
        .collect();
    let w: Vec<f64> = (0..8).map(|index| 1.0 + (index % 3) as f64).collect();
    let cohort = |max_iterations: u32| {
        let value = json!({
            "schema": "finstack_quant.curve_fit_spec/1",
            "cohort": { "mode": "pooled", "label": "ALL" },
            "response": { "column": "y", "transform": "identity", "unit": "bp" },
            "weights": { "kind": "effective_sample_size", "column": "w" },
            "terms": [{
                "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                "knots": { "kind": "fixed", "values": [1.0, 22.0 / 3.0, 41.0 / 3.0, 20.0] },
                "scope": "per_cohort",
                "penalties": [{ "kind": "curvature", "weight": "lambda" }]
            }],
            "loss": { "kind": "huber", "multiple": 1.345, "floor": 0.5, "burn_in": 5 },
            "search": { "kind": "fixed", "values": { "lambda": { "scalar": 2.0 } } },
            "control": {
                "tolerance": 1e-8, "max_iterations": max_iterations, "min_pivot": 1e-10,
                "feasibility_tolerance": 1e-9
            },
            "constraints": []
        });
        let model = fit(&spec(value), &xyw(&x, &y, &w)).expect("fit");
        model.get_diagnostics().cohorts[0].clone()
    };
    let short = cohort(100);
    assert_eq!(short.outcome, Outcome::NotConverged {});
    assert_eq!(short.iterations, 100);
    let enough = cohort(400);
    assert_eq!(enough.outcome, Outcome::Converged {});
    assert!(
        (150..=200).contains(&enough.iterations),
        "{} reweighted solves",
        enough.iterations
    );
}

#[test]
fn a_budget_that_runs_out_is_reported_and_not_predicted() {
    let (x, y, w) = contaminated(50, 60.0);
    let tight = with(
        huber(1.5, 1),
        "/control",
        json!({
            "tolerance": 1e-10, "max_iterations": 2, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        }),
    );
    let model = fit(&spec(tight), &xyw(&x, &y, &w)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.outcome, Outcome::NotConverged {});
    assert_eq!(cohort.iterations, 2);
    assert_eq!(cohort.degrees_of_freedom, None);
    assert!(cohort.scale.is_some() && cohort.threshold.is_some());
    let error = model
        .predict(&x_only(&[3.0]))
        .expect_err("no converged fit");
    assert!(error.to_string().contains("not_converged"), "{error}");
}

#[test]
fn gross_outliers_move_the_robust_curve_by_less_than_the_threshold() {
    // Stated bound: with four outliers in fifty rows, each up to three
    // thousand times the noise, the Huber curve stays within one threshold
    // of the curve fitted to the clean rows. The squared-loss curve moves in
    // proportion to the outlier.
    let grid = x_only(&spread(40, 0.6, 10.5));
    let (x, clean, w) = contaminated(50, 0.0);
    let clean_fit = fit(&spec(huber(1.5, 3)), &xyw(&x, &clean, &w)).expect("fit");
    let reference = clean_fit.predict(&grid).expect("predict");

    for outlier in [60.0, 6_000.0] {
        let (_, dirty, _) = contaminated(50, outlier);
        let robust = fit(&spec(huber(1.5, 3)), &xyw(&x, &dirty, &w)).expect("fit");
        let threshold = robust.get_diagnostics().cohorts[0]
            .threshold
            .expect("huber");
        let moved = max_abs_diff(&robust.predict(&grid).expect("predict"), &reference);
        assert!(
            moved < threshold,
            "outlier {outlier}: moved {moved}, threshold {threshold}"
        );

        let squared = fit(&spec(pooled(&KNOTS, 1.5)), &xyw(&x, &dirty, &w)).expect("fit");
        let squared_moved = max_abs_diff(&squared.predict(&grid).expect("predict"), &reference);
        assert!(
            squared_moved > 0.15 * outlier,
            "outlier {outlier}: moved {squared_moved}"
        );
    }
}

#[test]
fn a_scale_frozen_before_it_settles_keeps_the_contamination() {
    // The scale is re-estimated from each of the first `burn_in` fits and
    // frozen after them. The first fit is the squared-loss one, which gross
    // outliers drag, so a short burn-in freezes a scale that is still
    // falling: the threshold is then too wide to clip what it should.
    let (x, clean, w) = contaminated(50, 0.0);
    let (_, dirty, _) = contaminated(50, 6e5);
    let scale = |burn_in: u32, y: &[f64]| {
        let model = fit(&spec(huber(1.5, burn_in)), &xyw(&x, y, &w)).expect("fit");
        let cohort = model.get_diagnostics().cohorts[0].clone();
        assert_eq!(cohort.outcome, Outcome::Converged {});
        cohort.scale.expect("huber")
    };
    let settled = scale(20, &clean);
    assert!(scale(0, &dirty) > 1_000.0 * settled);
    assert!(scale(3, &dirty) > 50.0 * settled);
    for burn_in in [8, 20] {
        let ratio = scale(burn_in, &dirty) / settled;
        assert!((0.7..1.3).contains(&ratio), "burn_in {burn_in}: {ratio}");
    }
}

#[test]
fn clean_data_inside_the_threshold_is_the_squared_loss_fit() {
    // A threshold floor far above every residual clips nothing, so the
    // robustness weights are all one.
    let (x, y, w) = contaminated(40, 0.0);
    let wide = with(
        pooled(&KNOTS, 1.5),
        "/loss",
        json!({ "kind": "huber", "multiple": 1.345, "floor": 1e6, "burn_in": 2 }),
    );
    let robust = fit(&spec(wide), &xyw(&x, &y, &w)).expect("fit");
    let squared = fit(&spec(pooled(&KNOTS, 1.5)), &xyw(&x, &y, &w)).expect("fit");
    let grid = x_only(&spread(20, 0.6, 10.5));
    assert_eq!(
        robust.predict(&grid).expect("predict"),
        squared.predict(&grid).expect("predict")
    );
    assert_eq!(robust.get_diagnostics().cohorts[0].threshold, Some(1e6));
    assert_eq!(robust.get_diagnostics().cohorts[0].iterations, 3);
}
