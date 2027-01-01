//! Knots chosen for each cohort from candidates, by where its rows lie.

use std::collections::BTreeMap;

use finstack_quant_core::ErrorKind;
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{
    ConstraintOutcome, CurveQuery, FittedModel, IdentifiabilityCheck, ModelSpec, Outcome,
    PublishedCurve, fit,
};
use serde_json::{Value, json};

use crate::common::{floats, spec, strings, table, with};

#[test]
fn adjacent_candidates_keep_their_own_rows_and_rounded_midpoints_still_go_up() {
    use crate::common::{max_abs_diff, pooled, x_only, xyw};

    let adjacent = [1e16, 10_000_000_000_000_002., 10_000_000_000_000_004.];
    // Both sets span three knots on an exact straight line. At 1e16
    // each row sits on a candidate. In the second set 1.4 supplies the
    // second observation needed at 1.6 under the rounded midpoint rule.
    // Allow 1e-12 bp for the three-column solve on levels up to 20 bp.
    for (knots, count, data, expected) in [
        (
            adjacent,
            1,
            xyw(&adjacent, &[1., 2., 3.], &[1.; 3]),
            [1., 2., 3.],
        ),
        (
            [1.2, 1.6, 2.],
            2,
            xyw(
                &[1.2, 1.2, 1.4, 1.6, 2., 2.],
                &[12., 12., 14., 16., 20., 20.],
                &[1.; 6],
            ),
            [12., 16., 20.],
        ),
    ] {
        let model = spec(with(
            pooled(&knots, 0.),
            "/terms/0/knots",
            json!({"kind":"support", "candidates":knots, "min_count":count}),
        ));
        let fitted = fit(&model, &data).expect("supported curve");
        let cohort = &fitted.get_diagnostics().cohorts[0];
        assert_eq!(cohort.knots, knots);
        assert_eq!(cohort.outcome, Outcome::Converged {});
        let predictions = fitted.predict(&x_only(&knots)).expect("knot levels");
        assert!(max_abs_diff(&predictions, &expected) < 1e-12);
    }
}

/// One training row: cohort, `x`, response and level.
type Row = (&'static str, f64, f64, &'static str);

const RATINGS: [&str; 3] = ["A", "BBB", "BB"];
/// Cells: below 1.5, [1.5, 2.5), [2.5, 4), [4, 6), [6, 8.5), [8.5, 12.5)
/// and from 12.5.
const CANDIDATES: [f64; 7] = [1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0];
/// What `A` keeps at a count of five: its forty rows run from 0.6 to 5.8.
const KEPT_A: [f64; 4] = [1.0, 2.0, 3.0, 5.0];
/// What `BBB` keeps at a count of five: its forty rows run from 2.6 to 12.
const KEPT_BBB: [f64; 4] = [3.0, 5.0, 7.0, 10.0];

/// `count` rows of `rating` evenly spaced over `[low, high]`, on a curve at
/// `level` with a currency effect and a small deterministic wobble.
fn cohort(rating: &'static str, low: f64, high: f64, count: usize, level: f64) -> Vec<Row> {
    (0..count)
        .map(|index| {
            // Exact at both ends, so a cohort's range is `[low, high]`.
            let along = index as f64 / (count - 1) as f64;
            let x = low * (1.0 - along) + high * along;
            let ccy = ["USD", "EUR", "USD"][index % 3];
            let effect = if ccy == "USD" { 2.0 } else { -4.0 };
            let wobble = 1.5 * (2.3 * index as f64).sin();
            (rating, x, level + 25.0 * x.ln_1p() + effect + wobble, ccy)
        })
        .collect()
}

/// `A` and `BBB` over different ranges of `x`, and four rows of `BB`.
fn rows() -> Vec<Row> {
    let mut rows = cohort("A", 0.6, 5.8, 40, 70.0);
    rows.extend(cohort("BBB", 2.6, 12.0, 40, 130.0));
    rows.extend([
        ("BB", 3.0, 300.0, "USD"),
        ("BB", 4.5, 310.0, "EUR"),
        ("BB", 5.5, 318.0, "USD"),
        ("BB", 7.0, 322.0, "EUR"),
    ]);
    rows
}

/// A table with the columns `rating`, `x`, `y`, `w` and `level`.
fn table_of(rows: &[Row]) -> TableEnvelope {
    table(vec![
        strings("rating", &rows.iter().map(|row| row.0).collect::<Vec<_>>()),
        floats("x", &rows.iter().map(|row| row.1).collect::<Vec<_>>()),
        floats("y", &rows.iter().map(|row| row.2).collect::<Vec<_>>()),
        floats("w", &vec![1.0; rows.len()]),
        strings("level", &rows.iter().map(|row| row.3).collect::<Vec<_>>()),
    ])
}

fn support(min_count: u32) -> Value {
    json!({ "kind": "support", "candidates": CANDIDATES, "min_count": min_count })
}

fn fixed(values: &[f64]) -> Value {
    json!({ "kind": "fixed", "values": values })
}

/// A spec over [`RATINGS`] with a spline per cohort on `knots` and a level
/// effect of scope `levels`, under squared loss.
fn rated(mode: &str, knots: Value, levels: &str) -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": mode, "column": "rating", "levels": RATINGS },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "w" },
        "terms": [
            {
                "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                "knots": knots,
                "scope": "per_cohort",
                "penalties": [{ "kind": "curvature", "weight": "lambda" }]
            },
            {
                "kind": "categorical", "name": "ccy", "column": "level", "unseen": "error",
                "scope": levels,
                "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            }
        ],
        "loss": { "kind": "squared" },
        "search": { "kind": "fixed", "values": {
            "lambda": { "scalar": 1.0 },
            "ridge": { "scalar": 0.5 }
        } },
        "control": {
            "tolerance": 1e-10, "max_iterations": 400, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": []
    })
}

fn fitted(value: Value, rows: &[Row]) -> FittedModel {
    fit(&spec(value), &table_of(rows)).expect("a fit")
}

fn published(model: &FittedModel) -> PublishedCurve {
    model.publish(parse_iso_date("2026-06-30").expect("a date"))
}

/// The node positions of a cohort's published curve.
fn nodes(curve: &PublishedCurve, cohort: &str) -> Vec<f64> {
    let entry = curve
        .cohorts
        .iter()
        .find(|entry| entry.summary.cohort == cohort)
        .expect("a declared cohort");
    let fitted = entry.curve.as_ref().expect("a curve");
    fitted.nodes.iter().map(|node| node.x).collect()
}

fn outcome(model: &FittedModel, cohort: &str) -> Outcome {
    model
        .get_diagnostics()
        .cohorts
        .iter()
        .find(|summary| summary.cohort == cohort)
        .expect("a declared cohort")
        .outcome
}

fn bits(model: &FittedModel, rows: &[Row]) -> Vec<u64> {
    model
        .predict(&table_of(rows))
        .expect("predictions")
        .iter()
        .map(|value| value.to_bits())
        .collect()
}

fn of(rows: &[Row], ratings: &[&str]) -> Vec<Row> {
    rows.iter()
        .filter(|row| ratings.contains(&row.0))
        .copied()
        .collect()
}

#[test]
fn each_cohort_keeps_the_candidates_its_own_rows_support() {
    let model = fitted(rated("independent", support(5), "per_cohort"), &rows());
    assert_eq!(outcome(&model, "A"), Outcome::Converged {});
    assert_eq!(outcome(&model, "BBB"), Outcome::Converged {});

    // The nodes are the kept knots and the two ends of the cohort's rows.
    // `A` holds seven rows below 1.5 but none past 5.8, so it keeps the
    // candidates from 1 to 5; `BBB` starts at 2.6, past the candidate 2.
    let curve = published(&model);
    assert_eq!(nodes(&curve, "A"), [0.6, 1.0, 2.0, 3.0, 5.0, 5.8]);
    assert_eq!(nodes(&curve, "BBB"), [2.6, 3.0, 5.0, 7.0, 10.0, 12.0]);
    // The diagnostics list the kept knots themselves, and the published
    // curve carries them.
    let kept =
        |model: &FittedModel, cohort: usize| model.get_diagnostics().cohorts[cohort].knots.clone();
    assert_eq!(kept(&model, 0), [1.0, 2.0, 3.0, 5.0]);
    assert_eq!(kept(&model, 1), [3.0, 5.0, 7.0, 10.0]);
    assert_eq!(curve.cohorts[0].summary.knots, [1.0, 2.0, 3.0, 5.0]);

    // A stricter count thins the knots: the cell of 3 holds six rows of
    // `BBB`, and without it `BBB` still keeps three.
    let stricter = fitted(rated("independent", support(8), "per_cohort"), &rows());
    let curve = published(&stricter);
    assert_eq!(nodes(&curve, "A"), [0.6, 2.0, 3.0, 5.0, 5.8]);
    assert_eq!(nodes(&curve, "BBB"), [2.6, 5.0, 7.0, 10.0, 12.0]);
}

#[test]
fn a_cohort_that_keeps_fewer_than_three_knots_is_unidentified_and_the_others_fit() {
    // The four rows of `BB` have four distinct `x` and no cell with five.
    let model = fitted(rated("independent", support(5), "per_cohort"), &rows());
    let check = IdentifiabilityCheck::Knots;
    assert_eq!(outcome(&model, "BB"), Outcome::Unidentified { check });
    let summary = &model.get_diagnostics().cohorts[2];
    assert_eq!(summary.observations, 4);
    assert_eq!(summary.iterations, 0);
    assert_eq!(summary.degrees_of_freedom, None);
    assert_eq!(summary.min_pivot, None);
    // It has no curve to read its knots from, and the summary says which
    // candidates it kept: none.
    assert!(summary.knots.is_empty(), "{:?}", summary.knots);
    let curve = published(&model);
    assert!(curve.cohorts[2].curve.is_none());
    assert_eq!(curve.cohorts[2].summary.knots, summary.knots);
    curve.validate().expect("a curve the loader accepts");

    let error = model
        .predict(&table_of(&of(&rows(), &["BB"])))
        .expect_err("no fit to predict from");
    assert_eq!(error.kind(), ErrorKind::Validation);
    assert!(error.to_string().contains("unidentified"), "{error}");

    // A row in each of three cells is enough at a count of one, and the
    // rows run from the candidate 3 to the candidate 7.
    let lenient = fitted(rated("independent", support(1), "per_cohort"), &rows());
    assert_eq!(outcome(&lenient, "BB"), Outcome::Converged {});
    assert_eq!(nodes(&published(&lenient), "BB"), [3.0, 5.0, 7.0]);
}

#[test]
fn a_fit_on_supported_knots_is_the_fit_on_those_knots_fixed() {
    let rows = rows();
    let chosen = fitted(rated("independent", support(5), "per_cohort"), &rows);
    for (rating, kept) in [("A", KEPT_A), ("BBB", KEPT_BBB)] {
        let own = of(&rows, &[rating]);
        let given = fitted(rated("independent", fixed(&kept), "per_cohort"), &own);
        assert_eq!(bits(&chosen, &own), bits(&given, &own), "{rating}");
        let summary = |model: &FittedModel| {
            model
                .get_diagnostics()
                .cohorts
                .iter()
                .find(|summary| summary.cohort == rating)
                .cloned()
        };
        assert_eq!(summary(&chosen), summary(&given), "{rating}");
    }
}

#[test]
fn every_kept_knot_lies_inside_the_range_the_curve_is_served_on() {
    let rows = rows();
    let model = fitted(rated("independent", support(5), "per_cohort"), &rows);
    let curve = published(&model);
    for entry in &curve.cohorts {
        let Some(fitted) = &entry.curve else {
            continue;
        };
        // No node outside the range, and each end of the range is a node:
        // the tabulated rows are the whole interpolant.
        let first = fitted.nodes.first().expect("nodes").x;
        let last = fitted.nodes.last().expect("nodes").x;
        assert_eq!((first, last), (fitted.x_min, fitted.x_max));
    }

    // Serving agrees with prediction on a grid that runs past both ends.
    for rating in ["A", "BBB"] {
        let grid: Vec<f64> = (0..=60).map(|step| 0.25 * f64::from(step)).collect();
        let points: Vec<Row> = grid.iter().map(|x| (rating, *x, 0.0, "EUR")).collect();
        let predicted = model.predict(&table_of(&points)).expect("predictions");
        for (x, expected) in grid.iter().zip(predicted) {
            let served = curve
                .value(&CurveQuery {
                    cohort: rating.to_string(),
                    x: *x,
                    levels: BTreeMap::from([("ccy".to_string(), "EUR".to_string())]),
                })
                .expect("a served value");
            assert!((served - expected).abs() < 1e-9, "{rating} at {x}");
        }
    }
}

#[test]
fn a_cohort_without_three_knots_takes_no_part_in_a_joint_fit() {
    let rows = rows();
    let all = fitted(rated("joint", support(5), "shared"), &rows);
    let check = IdentifiabilityCheck::Knots;
    assert_eq!(outcome(&all, "BB"), Outcome::Unidentified { check });
    assert_eq!(outcome(&all, "A"), Outcome::Converged {});

    // Its rows do not reach the shared term either: the fit is the fit of
    // the table without them.
    let kept = of(&rows, &["A", "BBB"]);
    let without = fitted(rated("joint", support(5), "shared"), &kept);
    assert_eq!(bits(&all, &kept), bits(&without, &kept));
    let curve = published(&all);
    assert_eq!(nodes(&curve, "A"), [0.6, 1.0, 2.0, 3.0, 5.0, 5.8]);
    assert_eq!(nodes(&curve, "BBB"), [2.6, 3.0, 5.0, 7.0, 10.0, 12.0]);
}

#[test]
fn a_stepped_grid_holds_the_knots_of_both_sides() {
    // A step wider than the span adds no point of its own, so the grid is
    // the span's ends, the range ends inside it and the knots. `A` alone
    // has knots at 1 and 2, and `BBB` alone at 7 and 10.
    let effects = json!([{ "kind": "level", "term": "ccy", "level": "EUR" }]);
    let order = json!([{
        "kind": "compare",
        "name": "bbb_over_a",
        "high": { "kind": "row", "cohort": "BBB", "effects": effects },
        "low": { "kind": "row", "cohort": "A", "effects": effects },
        "grid": {
            "column": "x",
            "points": { "kind": "stepped", "over": "union", "step": 50.0 },
            "pairing": "same"
        },
        "relation": "ge",
        "gap": 0.0
    }]);
    let value = with(rated("joint", support(5), "shared"), "/constraints", order);
    let model = fitted(value, &rows());
    let summary = &model.get_diagnostics().constraints[0];
    assert_eq!(summary.outcome, ConstraintOutcome::Enforced {});
    let grid: Vec<f64> = summary.rows.iter().map(|row| row.high_x).collect();
    assert_eq!(grid, [0.6, 1.0, 2.0, 2.6, 3.0, 5.0, 5.8, 7.0, 10.0, 12.0]);
}

#[test]
fn support_knots_are_stated_in_full_and_checked() {
    let valid = rated("independent", support(5), "per_cohort");
    spec(valid.clone()).validate().expect("a valid spec");

    let rejected = |pointer: &str, replacement: Value, expected: &str| {
        let error = spec(with(valid.clone(), pointer, replacement))
            .validate()
            .expect_err("an invalid spec");
        assert_eq!(error.kind(), ErrorKind::Validation);
        let message = error.to_string();
        assert!(message.contains(expected), "{message}");
    };
    rejected(
        "/terms/0/knots/min_count",
        json!(0),
        "min_count must be at least 1",
    );
    rejected(
        "/terms/0/knots/candidates",
        json!([1.0, 2.0]),
        "candidate knots need at least three values, found 2",
    );
    rejected(
        "/terms/0/knots/candidates",
        json!([1.0, 3.0, 3.0]),
        "candidate knots must be strictly increasing",
    );

    // One set of knots for every cohort cannot be chosen cohort by cohort.
    let shared = with(
        rated("joint", support(5), "per_cohort"),
        "/terms/0/scope",
        json!("shared"),
    );
    let error = spec(shared).validate().expect_err("an invalid spec");
    assert!(
        error.to_string().contains("need the scope 'per_cohort'"),
        "{error}"
    );

    // Neither field has a default, and no other field is read.
    let wire = |knots: Value| {
        serde_json::from_value::<ModelSpec>(with(valid.clone(), "/terms/0/knots", knots))
    };
    assert!(wire(json!({ "kind": "support", "candidates": CANDIDATES })).is_err());
    assert!(wire(json!({ "kind": "support", "min_count": 5 })).is_err());
    assert!(
        wire(json!({
            "kind": "support", "candidates": CANDIDATES, "min_count": 5, "values": [1.0]
        }))
        .is_err()
    );
    assert!(wire(json!({ "kind": "support", "candidates": CANDIDATES, "min_count": -1 })).is_err());
    assert!(
        wire(json!({ "kind": "support", "candidates": CANDIDATES, "min_count": 2.5 })).is_err()
    );
}

#[test]
fn a_spec_with_support_knots_stores_and_reloads() {
    let stated = spec(rated("independent", support(5), "per_cohort"));
    let text = serde_json::to_vec(&stated).expect("serializes");
    let reloaded =
        ModelSpec::from_slice_strict(&text, &LoadLimits::default()).expect("the strict loader");
    assert_eq!(reloaded, stated);

    // A curve fitted on chosen knots is served from its stored form alone.
    let model = fitted(rated("independent", support(5), "per_cohort"), &rows());
    let curve = published(&model);
    let stored = serde_json::to_vec(&curve).expect("serializes");
    let again = PublishedCurve::from_slice_strict(&stored, &LoadLimits::default())
        .expect("the strict loader");
    assert_eq!(again, curve);
}
