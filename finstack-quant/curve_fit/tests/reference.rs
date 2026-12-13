//! Fits compared with an independent implementation.
//!
//! The fixtures under `data/reference/` are written by `generate.R` there;
//! `data/reference/README.md` records what each is evidence of. The inputs
//! are read from the fixture, so the test and the reference fit one data
//! set, and each tolerance is the one the fixture states.

use std::collections::BTreeMap;

use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{
    CurvePoint, CurveQuery, Effect, FittedModel, Outcome, PublishedCurve, fit,
};
use serde_json::{Value, json};

use crate::common::{floats, pooled, spec, strings, table, with, x_only, xyw};

fn numbers(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .map(|entry| entry.as_f64().expect("a number"))
        .collect()
}

fn number(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn fixture(text: &str) -> Value {
    serde_json::from_str(text).expect("the fixture is JSON")
}

/// Each of `ours` within `relative` of its reference, relative to the
/// largest reference magnitude.
fn assert_close(ours: &[f64], reference: &[f64], relative: f64, what: &str) {
    assert_eq!(ours.len(), reference.len(), "{what}");
    let size = reference
        .iter()
        .fold(0.0_f64, |size, value| size.max(value.abs()));
    for (index, (ours, reference)) in ours.iter().zip(reference).enumerate() {
        assert!(
            (ours - reference).abs() <= relative * size,
            "{what}[{index}]: {ours} against {reference}"
        );
    }
}

/// The knots that lie inside the range of `x`, with their reference values.
///
/// A coefficient is the curve's value at its knot, but `predict` clamps to
/// the range the cohort was fitted on, so only a knot inside that range can
/// be read back through it. The grid values cover the rest of the curve.
fn knots_inside(knots: &[f64], x: &[f64], values: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let low = x.iter().copied().fold(f64::INFINITY, f64::min);
    let high = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    knots
        .iter()
        .zip(values)
        .filter(|(knot, _)| **knot >= low && **knot <= high)
        .map(|(knot, value)| (*knot, *value))
        .unzip()
}

fn converged(model: &FittedModel) {
    assert_eq!(
        model.get_diagnostics().cohorts[0].outcome,
        Outcome::Converged {}
    );
}

#[test]
fn a_penalized_weighted_fit_equals_mgcv() {
    let fixture = fixture(include_str!("data/reference/spline_fit.json"));
    let (inputs, expected) = (&fixture["inputs"], &fixture["expected"]);
    let relative = number(&fixture["tolerance"]["relative"]);
    let knots = numbers(&inputs["knots"]);
    let model = fit(
        &spec(pooled(&knots, number(&inputs["lambda"]))),
        &xyw(
            &numbers(&inputs["x"]),
            &numbers(&inputs["y"]),
            &numbers(&inputs["weight"]),
        ),
    )
    .expect("fit");
    converged(&model);

    let grid = numbers(&expected["grid"]);
    assert_close(
        &model.predict(&x_only(&grid)).expect("predict"),
        &numbers(&expected["grid_values"]),
        relative,
        "grid value",
    );
    let (at_knots, reference) = knots_inside(&knots, &grid, &numbers(&expected["knot_values"]));
    assert_eq!(
        at_knots.len(),
        knots.len(),
        "every knot of this fixture is inside the data"
    );
    assert_close(
        &model.predict(&x_only(&at_knots)).expect("predict"),
        &reference,
        relative,
        "knot value",
    );
    let edf = model.get_diagnostics().cohorts[0]
        .degrees_of_freedom
        .expect("converged");
    assert_close(
        &[edf],
        &[number(&expected["degrees_of_freedom"])],
        relative,
        "degrees of freedom",
    );
}

#[test]
fn a_categorical_fit_equals_a_direct_constrained_solve() {
    let fixture = fixture(include_str!("data/reference/categorical_fit.json"));
    let (inputs, expected) = (&fixture["inputs"], &fixture["expected"]);
    let relative = number(&fixture["tolerance"]["relative"]);
    let knots = numbers(&inputs["knots"]);
    let levels: Vec<String> = inputs["level"]
        .as_array()
        .expect("levels")
        .iter()
        .map(|level| level.as_str().expect("a level").to_string())
        .collect();
    let mut value = pooled(&knots, number(&inputs["lambda_spline"]));
    value["terms"].as_array_mut().expect("terms").push(json!({
        "kind": "categorical", "name": "ccy", "column": "level", "unseen": "zero",
        "penalties": [{ "kind": "ridge", "weight": "ridge" }]
    }));
    value["search"]["values"]["ridge"] = json!({ "scalar": number(&inputs["lambda_ridge"]) });
    let x = numbers(&inputs["x"]);
    let data = table(vec![
        floats("x", &x),
        floats("y", &numbers(&inputs["y"])),
        floats("w", &numbers(&inputs["weight"])),
        strings("level", &levels),
    ]);
    let model = fit(&spec(value), &data).expect("fit");
    converged(&model);

    assert_close(
        &model.predict(&data).expect("predict"),
        &numbers(&expected["fitted"]),
        relative,
        "fitted value",
    );

    // The base curve is the prediction for a level the cohort did not see,
    // and each effect is a level's prediction less the base.
    let probe = |x: &[f64], level: &str| -> Vec<f64> {
        let data: TableEnvelope = table(vec![
            floats("x", x),
            strings("level", &vec![level; x.len()]),
        ]);
        model.predict(&data).expect("predict")
    };
    let (at_knots, reference) = knots_inside(&knots, &x, &numbers(&expected["knot_values"]));
    assert!(at_knots.len() >= 3);
    assert_close(
        &probe(&at_knots, "unseen"),
        &reference,
        relative,
        "knot value",
    );
    assert_close(
        &probe(&numbers(&expected["grid"]), "unseen"),
        &numbers(&expected["base_grid_values"]),
        relative,
        "base grid value",
    );

    let base = probe(&[5.0], "unseen")[0];
    let names: Vec<&str> = expected["levels"]
        .as_array()
        .expect("levels")
        .iter()
        .map(|level| level.as_str().expect("a level"))
        .collect();
    let effects: Vec<f64> = names
        .iter()
        .map(|level| probe(&[5.0], level)[0] - base)
        .collect();
    // Effects are differences of numbers near the curve's level, so the
    // tolerance is relative to that level, not to the effects.
    let level_size = base.abs();
    for (ours, reference) in effects.iter().zip(numbers(&expected["effects"])) {
        assert!(
            (ours - reference).abs() <= relative * level_size,
            "{ours} {reference}"
        );
    }
}

#[test]
fn a_huber_fit_equals_the_reference_loop_and_an_independent_minimizer() {
    let fixture = fixture(include_str!("data/reference/huber_fit.json"));
    let (inputs, expected) = (&fixture["inputs"], &fixture["expected"]);
    let relative = number(&fixture["tolerance"]["relative"]);
    let minimizer_relative = number(&fixture["tolerance"]["minimizer_relative"]);
    let knots = numbers(&inputs["knots"]);
    let value = with(
        with(
            pooled(&knots, number(&inputs["lambda"])),
            "/loss",
            json!({
                "kind": "huber",
                "multiple": inputs["multiple"],
                "floor": inputs["floor"],
                "burn_in": inputs["burn_in"]
            }),
        ),
        "/control",
        json!({
            "tolerance": inputs["tolerance"],
            "max_iterations": inputs["max_iterations"],
            "min_pivot": 1e-10
        }),
    );
    let x = numbers(&inputs["x"]);
    let model = fit(
        &spec(value),
        &xyw(&x, &numbers(&inputs["y"]), &numbers(&inputs["weight"])),
    )
    .expect("fit");
    converged(&model);

    let cohort = &model.get_diagnostics().cohorts[0];
    assert_close(
        &[cohort.scale.expect("huber")],
        &[number(&expected["scale"])],
        relative,
        "scale",
    );
    assert_close(
        &[cohort.threshold.expect("huber")],
        &[number(&expected["threshold"])],
        relative,
        "threshold",
    );

    let ours = model
        .predict(&x_only(&numbers(&expected["grid"])))
        .expect("predict");
    assert_close(
        &ours,
        &numbers(&expected["grid_values"]),
        relative,
        "grid value",
    );
    assert_close(
        &ours,
        &numbers(&expected["minimizer_grid_values"]),
        minimizer_relative,
        "minimizer grid value",
    );
    let (at_knots, reference) = knots_inside(&knots, &x, &numbers(&expected["knot_values"]));
    assert!(at_knots.len() >= 4);
    assert_close(
        &model.predict(&x_only(&at_knots)).expect("predict"),
        &reference,
        relative,
        "knot value",
    );
}

/// `value` at every query point of the serving fixture, for `level` or for
/// the base curve.
fn served(curve: &PublishedCurve, query_x: &[f64], level: Option<&str>) -> Vec<f64> {
    query_x
        .iter()
        .map(|x| {
            let levels: BTreeMap<String, String> = level
                .map(|level| ("ccy".to_string(), level.to_string()))
                .into_iter()
                .collect();
            curve
                .value(&CurveQuery {
                    cohort: "ALL".to_string(),
                    x: *x,
                    levels,
                })
                .expect("value")
        })
        .collect()
}

#[test]
fn a_published_curve_is_served_as_an_independent_interpolation_serves_it() {
    let fixture = fixture(include_str!("data/reference/serving_curve.json"));
    let (inputs, expected) = (&fixture["inputs"], &fixture["expected"]);
    let fit_relative = number(&fixture["tolerance"]["fit_relative"]);
    let interpolation_relative = number(&fixture["tolerance"]["interpolation_relative"]);
    let knots = numbers(&inputs["knots"]);
    let levels: Vec<&str> = inputs["level"]
        .as_array()
        .expect("levels")
        .iter()
        .map(|level| level.as_str().expect("a level"))
        .collect();
    let mut value = pooled(&knots, number(&inputs["lambda_spline"]));
    value["terms"].as_array_mut().expect("terms").push(json!({
        "kind": "categorical", "name": "ccy", "column": "level", "unseen": "zero",
        "penalties": [{ "kind": "ridge", "weight": "ridge" }]
    }));
    value["search"]["values"]["ridge"] = json!({ "scalar": number(&inputs["lambda_ridge"]) });
    let data = table(vec![
        floats("x", &numbers(&inputs["x"])),
        floats("y", &numbers(&inputs["y"])),
        floats("w", &numbers(&inputs["weight"])),
        strings("level", &levels),
    ]);
    let model = fit(&spec(value), &data).expect("fit");
    converged(&model);
    let published = model.publish(parse_iso_date("2026-12-12").expect("a date"));
    let curve = published.cohorts[0].curve.as_ref().expect("a curve");

    // The crate's own fit, tabulated: the reference's range, nodes and
    // effects, at the tolerance of the fit.
    let node_x = numbers(&expected["node_x"]);
    let node_values = numbers(&expected["node_values"]);
    assert_eq!(curve.x_min, number(&expected["x_min"]));
    assert_eq!(curve.x_max, number(&expected["x_max"]));
    assert_eq!(
        curve.nodes.iter().map(|node| node.x).collect::<Vec<_>>(),
        node_x
    );
    assert_close(
        &curve
            .nodes
            .iter()
            .map(|node| node.value)
            .collect::<Vec<_>>(),
        &node_values,
        fit_relative,
        "node value",
    );
    let names: Vec<&str> = expected["levels"]
        .as_array()
        .expect("levels")
        .iter()
        .map(|level| level.as_str().expect("a level"))
        .collect();
    let effects = numbers(&expected["effects"]);
    assert_eq!(
        curve
            .effects
            .iter()
            .map(|effect| effect.level.as_str())
            .collect::<Vec<_>>(),
        names
    );
    let level_size = node_values
        .iter()
        .fold(0.0_f64, |size, v| size.max(v.abs()));
    for (ours, reference) in curve.effects.iter().zip(&effects) {
        assert!(
            (ours.value - reference).abs() <= fit_relative * level_size,
            "{} against {reference}",
            ours.value
        );
    }

    // Served from the crate's own fit, against the reference fit served by
    // base R's natural interpolation, two units past the range on both
    // sides.
    let query_x = numbers(&inputs["query_x"]);
    assert!(query_x[0] < curve.x_min - 1.0 && query_x[query_x.len() - 1] > curve.x_max + 1.0);
    assert_close(
        &served(&published, &query_x, None),
        &numbers(&expected["base_values"]),
        fit_relative,
        "base value",
    );
    for name in &names {
        assert_close(
            &served(&published, &query_x, Some(name)),
            &numbers(&expected["level_values"][name]),
            fit_relative,
            "level value",
        );
    }

    // The interpolation alone: a stored curve that holds the reference's
    // node values and effects, loaded through the strict loader, against
    // base R's interpolation of the same numbers.
    let mut stored = published.clone();
    let stored_curve = stored.cohorts[0].curve.as_mut().expect("a curve");
    stored_curve.nodes = node_x
        .iter()
        .zip(&node_values)
        .map(|(x, value)| CurvePoint {
            x: *x,
            value: *value,
        })
        .collect();
    stored_curve.effects = names
        .iter()
        .zip(&effects)
        .map(|(level, value)| Effect {
            term: "ccy".to_string(),
            level: (*level).to_string(),
            value: *value,
        })
        .collect();
    let loaded = PublishedCurve::from_slice_strict(
        &serde_json::to_vec(&stored).expect("serialize"),
        &LoadLimits::default(),
    )
    .expect("loads");
    assert_close(
        &served(&loaded, &query_x, None),
        &numbers(&expected["base_values"]),
        interpolation_relative,
        "interpolated base value",
    );
    for name in &names {
        assert_close(
            &served(&loaded, &query_x, Some(name)),
            &numbers(&expected["level_values"][name]),
            interpolation_relative,
            "interpolated level value",
        );
    }

    // The reference's own check of exact tabulation, and the crate's.
    assert!(number(&expected["tabulation_error"]) < 1e-11 * level_size);
    let reported = published.cohorts[0]
        .summary
        .tabulation_error
        .expect("converged");
    assert!(reported < 1e-11 * level_size, "{reported:e}");
}
