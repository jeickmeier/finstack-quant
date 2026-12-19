//! Cohorts the data cannot identify end with an outcome, never with
//! coefficients, and never fail the run.

use finstack_quant_core::ErrorKind;
use finstack_quant_curve_fit::{IdentifiabilityCheck, Outcome, fit};
use serde_json::json;

use crate::common::{floats, pooled, spec, spread, strings, table, with, x_only, xyw};

fn unidentified(check: IdentifiabilityCheck) -> Outcome {
    Outcome::Unidentified { check }
}

#[test]
fn a_cohort_with_one_distinct_x_is_unidentified_and_is_not_predicted() {
    let x = [4.0; 6];
    let y = [1.0, 2.0, 3.0, 2.5, 1.5, 2.0];
    let w = [1.0; 6];
    let model = fit(&spec(pooled(&[1.0, 4.0, 8.0], 1.0)), &xyw(&x, &y, &w)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(
        cohort.outcome,
        unidentified(IdentifiabilityCheck::DistinctX)
    );
    assert_eq!(cohort.observations, 6);
    assert_eq!(cohort.weight_sum, 6.0);
    assert_eq!(cohort.degrees_of_freedom, None);
    assert_eq!(cohort.min_pivot, None);

    let error = model
        .predict(&x_only(&[4.0]))
        .expect_err("no fit to predict from");
    assert_eq!(error.kind(), ErrorKind::Validation);
    let message = error.to_string();
    assert!(
        message.contains("row 0") && message.contains("unidentified"),
        "{message}"
    );
}

#[test]
fn two_nearly_coincident_x_values_are_unidentified_by_the_pivot_check() {
    // Two distinct values pass the first check, but they are too close to
    // fix the slope of the line the penalty leaves free.
    let x = [4.0, 4.0 + 1e-9, 4.0, 4.0 + 1e-9];
    let y = [1.0, 2.0, 1.5, 2.5];
    let w = [1.0; 4];
    let model = fit(&spec(pooled(&[1.0, 4.0, 8.0], 1.0)), &xyw(&x, &y, &w)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.outcome, unidentified(IdentifiabilityCheck::Pivot));
    assert!(cohort.min_pivot.expect("the failing pivot") < 1e-10);
    assert_eq!(cohort.degrees_of_freedom, None);
    assert!(model.predict(&x_only(&[4.0])).is_err());
}

#[test]
fn a_coefficient_with_neither_data_nor_penalty_is_unidentified() {
    // Every row sits on one of the first two knots, where the third knot's
    // basis function is exactly zero, and the penalty is switched off.
    let x = [1.0, 4.0, 1.0, 4.0];
    let y = [1.0, 2.0, 1.5, 2.5];
    let w = [1.0; 4];
    let model = fit(&spec(pooled(&[1.0, 4.0, 8.0], 0.0)), &xyw(&x, &y, &w)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.outcome, unidentified(IdentifiabilityCheck::Pivot));
    assert_eq!(cohort.min_pivot, Some(0.0));
}

#[test]
fn the_pivot_threshold_separates_the_outcomes_as_it_says() {
    // Every row lies left of the second knot, so the data alone leaves one
    // direction free and only a light penalty holds it: the smallest pivot
    // is small enough to put a valid threshold on either side of it.
    const LAMBDA: f64 = 1e-3;
    let x = spread(30, 0.5, 3.0);
    let y: Vec<f64> = x.iter().map(|x| 10.0 + x.sqrt()).collect();
    let w = vec![1.0; x.len()];
    let knots = [1.0, 3.0, 6.0, 10.0];
    let data = xyw(&x, &y, &w);
    let pivot = fit(&spec(pooled(&knots, LAMBDA)), &data)
        .expect("fit")
        .get_diagnostics()
        .cohorts[0]
        .min_pivot
        .expect("converged");
    // Independent Schur complements allowing any first unit-diagonal pivot.
    let range = 0.012039471042826103..=0.013048379058149259;
    assert!(range.contains(&pivot));
    let at = |threshold: f64| {
        let control = json!({
            "tolerance": 1e-10, "max_iterations": 200, "min_pivot": threshold,
            "feasibility_tolerance": 1e-9
        });
        fit(
            &spec(with(pooled(&knots, LAMBDA), "/control", control)),
            &data,
        )
        .expect("fit")
        .get_diagnostics()
        .cohorts[0]
            .clone()
    };
    let below = at(0.006019735521413052);
    assert_eq!(below.outcome, Outcome::Converged {});
    assert!(range.contains(&below.min_pivot.unwrap()));
    assert_eq!(below.min_pivot, Some(pivot));
    let above = at(0.026096758116298517);
    assert_eq!(above.outcome, unidentified(IdentifiabilityCheck::Pivot));
    assert!(range.contains(&above.min_pivot.unwrap()));
    assert_eq!(above.min_pivot, Some(pivot));
}

#[test]
fn a_declared_cohort_with_no_rows_is_reported_and_the_others_are_fitted() {
    let x = spread(12, 1.0, 9.0);
    let y: Vec<f64> = x.iter().map(|x| 5.0 + x).collect();
    let data = table(vec![
        strings("rating", &vec!["A"; x.len()]),
        floats("x", &x),
        floats("y", &y),
        floats("w", &vec![1.0; x.len()]),
    ]);
    let by_rating = with(
        pooled(&[1.0, 4.0, 8.0], 1.0),
        "/cohort",
        json!({ "mode": "independent", "column": "rating", "levels": ["AA", "A", "BBB"] }),
    );
    let model = fit(&spec(by_rating), &data).expect("fit");
    let cohorts = &model.get_diagnostics().cohorts;
    assert_eq!(cohorts.len(), 3);
    for (cohort, label) in cohorts.iter().zip(["AA", "A", "BBB"]) {
        assert_eq!(cohort.cohort, label);
    }
    for empty in [&cohorts[0], &cohorts[2]] {
        assert_eq!(empty.outcome, Outcome::NoData {});
        assert_eq!(empty.observations, 0);
        assert_eq!(empty.weight_sum, 0.0);
        assert_eq!(empty.effective_sample_size, 0.0);
        assert_eq!(empty.min_pivot, None);
    }
    assert_eq!(cohorts[1].outcome, Outcome::Converged {});

    let grid = |rating: &str| table(vec![strings("rating", &[rating]), floats("x", &[3.0])]);
    assert!(model.predict(&grid("A")).is_ok());
    let error = model.predict(&grid("BBB")).expect_err("no fit");
    assert!(error.to_string().contains("no_data"), "{error}");
}

#[test]
fn a_fit_in_which_no_cohort_converges_still_returns() {
    let model = fit(
        &spec(pooled(&[1.0, 4.0, 8.0], 1.0)),
        &xyw(&[2.0, 2.0], &[1.0, 2.0], &[1.0, 1.0]),
    )
    .expect("fit");
    assert_eq!(
        model.get_diagnostics().cohorts[0].outcome,
        unidentified(IdentifiabilityCheck::DistinctX)
    );
}
