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

// SciPy cardinal splines, independently solved with weighted least
// squares and lower weighted MAD (1.4826), frozen after the stated
// number of burn-in fits. The fit stops at relative change 1e-10.
#[derive(serde::Deserialize)]
struct Reference {
    size: f64,
    burn: u32,
    scale: f64,
    threshold: f64,
    predictions: Vec<f64>,
    squared: Vec<f64>,
}
fn check_huber(size: f64, burn: u32) {
    let cases: Vec<Reference> =
        serde_json::from_str(include_str!("../data/checks/huber.json")).unwrap();
    let case = cases
        .iter()
        .find(|r| r.size == size && r.burn == burn)
        .unwrap();
    let (x, y, w) = contaminated(50, size);
    let data = xyw(&x, &y, &w);
    let model = fit(&spec(huber(1.5, burn)), &data).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.outcome, Outcome::Converged {});
    assert!(cohort.iterations > burn);
    assert!((cohort.scale.unwrap() - case.scale).abs() < 1e-10 * case.scale.max(1.));
    assert!((cohort.threshold.unwrap() - case.threshold).abs() < 1e-12 * case.threshold.max(1.));
    let grid = x_only(&spread(40, 0.6, 10.5));
    assert!(
        max_abs_diff(&model.predict(&grid).unwrap(), &case.predictions)
            < 1e-8 * case.threshold.max(20.)
    );
    let squared = fit(&spec(pooled(&KNOTS, 1.5)), &data).unwrap();
    assert!(max_abs_diff(&squared.predict(&grid).unwrap(), &case.squared) < 1e-8);
}
#[test]
fn no_burn_in_freezes_the_initial_scale() {
    check_huber(60., 0);
}
#[test]
fn frozen_huber_fit_matches_independent_solution() {
    check_huber(60., 3);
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
fn gross_outliers_have_bounded_effects() {
    for x in [0., 60., 6000.] {
        check_huber(x, 3);
    }
}
#[test]
fn scale_freezes_at_the_requested_burn_in() {
    check_huber(0., 20);
    for n in [0, 3, 8, 20] {
        check_huber(6e5, n);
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
