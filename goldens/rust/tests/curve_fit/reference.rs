//! Fits compared with an independent implementation.
//!
//! The fixtures under `goldens/data/curve_fit/` are written by `generate.R` there;
//! its `README.md` records what each is evidence of. The inputs
//! are read from the fixture, so the test and the reference fit one data
//! set, and each tolerance is the one the fixture states.

use std::collections::BTreeMap;

use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{
    ConstraintOutcome, ConstraintSummary, CurvePoint, CurveQuery, Effect, FittedModel, Outcome,
    PublishedCurve, fit,
};
use serde_json::{Value, json};

use crate::builders::{floats, pooled, spec, strings, table, with, x_only, xyw};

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
    assert!(!reference.is_empty(), "{what}");
    assert!(reference.iter().all(|value| value.is_finite()), "{what}");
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
    let fixture = fixture(include_str!("../../../data/curve_fit/spline_fit.json"));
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
    assert!(model.get_diagnostics().constraints.is_empty());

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
    let fixture = fixture(include_str!("../../../data/curve_fit/categorical_fit.json"));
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
        "scope": "per_cohort",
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

    // Raw published effects and complete x=5 reference values obtained
    // offline from the R fixture's natural cubic and level coefficients.
    let published = model.publish(parse_iso_date("2026-06-30").unwrap());
    let effects = &published.cohorts[0].curve.as_ref().unwrap().effects;
    let reference = numbers(&expected["effects"]);
    assert_eq!(effects.len(), 3);
    for ((effect, offset), (level, amount)) in effects.iter().zip(reference).zip([
        ("EUR", 74.08621456263722),
        ("GBP", 86.82624366795486),
        ("USD", 78.96249140462963),
    ]) {
        assert_eq!(effect.level, level);
        assert!((effect.value - offset).abs() <= relative * 78.69266263024969);
        assert!((probe(&[5.], level)[0] - amount).abs() <= relative * 78.69266263024969);
    }
}

#[test]
fn a_huber_fit_equals_the_reference_loop_and_an_independent_minimizer() {
    let fixture = fixture(include_str!("../../../data/curve_fit/huber_fit.json"));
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
            "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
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
    let fixture = fixture(include_str!("../../../data/curve_fit/serving_curve.json"));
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
        "scope": "per_cohort",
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

/// The spec of `joint_fit.json`: two cohorts fitted jointly, a spline per
/// cohort with its own curvature weight and one level effect for both.
fn joint_spec(inputs: &Value, loss: Value) -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": "joint", "column": "rating", "levels": inputs["cohorts"] },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "w" },
        "terms": [
            {
                "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                "knots": { "kind": "fixed", "values": inputs["knots"] },
                "scope": "per_cohort",
                "penalties": [{ "kind": "curvature", "weight": "lambda" }]
            },
            {
                "kind": "categorical", "name": "ccy", "column": "level", "unseen": "error",
                "scope": "shared",
                "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            }
        ],
        "loss": loss,
        "search": { "kind": "fixed", "values": {
            "lambda": { "per_cohort": inputs["lambda_spline"] },
            "ridge": { "scalar": inputs["lambda_ridge"] }
        } },
        "control": {
            "tolerance": inputs["tolerance"],
            "max_iterations": inputs["max_iterations"],
            "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": []
    })
}

fn names(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .map(|entry| entry.as_str().expect("a string").to_string())
        .collect()
}

/// The rows of `joint_fit.json`, with the response read from `response`.
fn joint_table(inputs: &Value, response: &str) -> TableEnvelope {
    table(vec![
        strings("rating", &names(&inputs["cohort"])),
        floats("x", &numbers(&inputs["x"])),
        floats("y", &numbers(&inputs[response])),
        floats("w", &numbers(&inputs["weight"])),
        strings("level", &names(&inputs["level"])),
    ])
}

/// Compare a joint fit of `joint_fit.json` with the reference values in
/// `part`: the fitted values, the shared effects and each cohort's base
/// curve.
fn assert_joint_fit(
    gbp_value: f64,
    model: &FittedModel,
    data: &TableEnvelope,
    fixture: &Value,
    part: &Value,
    relative: f64,
) {
    let (inputs, expected) = (&fixture["inputs"], &fixture["expected"]);
    let cohorts = names(&inputs["cohorts"]);
    let diagnostics = model.get_diagnostics();
    for cohort in &diagnostics.cohorts {
        assert_eq!(cohort.outcome, Outcome::Converged {});
    }
    let fitted = numbers(&part["fitted"]);
    assert_close(
        &model.predict(data).expect("predict"),
        &fitted,
        relative,
        "fitted value",
    );
    // Effects are small numbers found beside curves near `size`, so the
    // tolerance is relative to the curves.
    let size = fitted.iter().fold(0.0_f64, |size, v| size.max(v.abs()));

    let published = model.publish(parse_iso_date("2026-06-30").expect("a date"));
    let levels = names(&expected["levels"]);
    let reference = numbers(&part["effects"]);
    let first = &published.cohorts[0]
        .curve
        .as_ref()
        .expect("a curve")
        .effects;
    for cohort in &published.cohorts {
        let effects = &cohort.curve.as_ref().expect("a curve").effects;
        // One set of effects, the same in every cohort.
        assert_eq!(effects, first);
        assert_eq!(effects.len(), levels.len());
        for ((effect, level), reference) in effects.iter().zip(&levels).zip(&reference) {
            assert_eq!((effect.term.as_str(), &effect.level), ("ccy", level));
            assert!(
                (effect.value - reference).abs() <= relative * size,
                "effect of {level}: {} against {reference}",
                effect.value
            );
        }
    }
    // Each cohort's own base curve, read with no level named. The grid
    // lies inside both cohorts' ranges.
    let grid = numbers(&expected["grid"]);
    for cohort in &cohorts {
        let base: Vec<f64> = grid
            .iter()
            .map(|x| {
                let query = CurveQuery {
                    cohort: cohort.clone(),
                    x: *x,
                    levels: BTreeMap::new(),
                };
                published.value(&query).expect("a served value")
            })
            .collect();
        assert_close(
            &base,
            &numbers(&part["base_grid_values"][cohort]),
            relative,
            "base grid value",
        );
    }

    // `GBP` occurs in cohort `B` only, and cohort `A` is still predicted
    // with it: its base curve plus the one effect.
    let seen_by_a = names(&inputs["cohort"])
        .iter()
        .zip(names(&inputs["level"]))
        .any(|(cohort, level)| cohort == "A" && level == "GBP");
    assert!(!seen_by_a);
    let at = grid[0];
    let predicted = model
        .predict(&table(vec![
            strings("rating", &["A"]),
            floats("x", &[at]),
            strings("level", &["GBP"]),
        ]))
        .expect("predict")[0];
    // Complete A/GBP probe prepared offline from the R joint fit.
    let reference = gbp_value;
    assert!(
        (predicted - reference).abs() <= relative * size,
        "{predicted} against {reference}"
    );
}

#[test]
fn a_joint_fit_with_a_shared_effect_equals_a_direct_constrained_solve() {
    let fixture = fixture(include_str!("../../../data/curve_fit/joint_fit.json"));
    let (inputs, expected) = (&fixture["inputs"], &fixture["expected"]);
    let relative = number(&fixture["tolerance"]["relative"]);
    let data = joint_table(inputs, "y");
    let model = fit(
        &spec(joint_spec(inputs, json!({ "kind": "squared" }))),
        &data,
    )
    .expect("fit");
    assert_joint_fit(
        75.60103556633231,
        &model,
        &data,
        &fixture,
        expected,
        relative,
    );

    // The degrees of freedom by owner: each cohort's own coefficients, and
    // the shared effects counted once.
    let diagnostics = model.get_diagnostics();
    let reference = &expected["degrees_of_freedom"];
    let total = 9.519272797244536;
    for cohort in &diagnostics.cohorts {
        let ours = cohort.degrees_of_freedom.expect("converged");
        let theirs = number(&reference[cohort.cohort.as_str()]);
        assert!((ours - theirs).abs() <= relative * total, "{ours} {theirs}");
    }
    let ours = diagnostics.shared_degrees_of_freedom.expect("joint");
    let theirs = number(&reference["shared"]);
    assert!((ours - theirs).abs() <= relative * total, "{ours} {theirs}");
}

#[test]
fn a_joint_huber_fit_keeps_one_scale_per_cohort_as_the_reference_loop_does() {
    let fixture = fixture(include_str!("../../../data/curve_fit/joint_fit.json"));
    let inputs = &fixture["inputs"];
    let expected = &fixture["expected"]["huber"];
    let relative = number(&fixture["tolerance"]["huber_relative"]);
    let data = joint_table(inputs, "y_huber");
    let loss = json!({
        "kind": "huber",
        "multiple": inputs["multiple"],
        "floor": inputs["floor"],
        "burn_in": inputs["burn_in"]
    });
    let model = fit(&spec(joint_spec(inputs, loss)), &data).expect("fit");
    assert_joint_fit(
        77.46810995699919,
        &model,
        &data,
        &fixture,
        expected,
        relative,
    );

    let cohorts = &model.get_diagnostics().cohorts;
    for cohort in cohorts {
        let name = cohort.cohort.as_str();
        let (scale, threshold) = (
            number(&expected["scale"][name]),
            number(&expected["threshold"][name]),
        );
        let ours = cohort.scale.expect("huber");
        assert!((ours - scale).abs() <= relative * scale, "{ours} {scale}");
        let ours = cohort.threshold.expect("huber");
        assert!((ours - threshold).abs() <= relative * threshold);
    }
    assert_eq!(cohorts.len(), 2);
    assert_eq!(cohorts[0].cohort, "A");
    assert_eq!(cohorts[1].cohort, "B");
}

/// A hypothetical observation of `cohort`, in a spec with no categorical
/// term.
fn row_of(cohort: &Value) -> Value {
    json!({ "kind": "row", "cohort": cohort, "effects": [] })
}

/// `high - low` at least `gap`, or equal to it, at the fixed `points`.
fn held(name: &str, sides: (Value, Value), points: &Value, pairing: &str, relation: &str) -> Value {
    json!({
        "kind": "compare", "name": name, "high": sides.0, "low": sides.1,
        "grid": {
            "column": "x",
            "points": { "kind": "fixed", "values": points },
            "pairing": pairing
        },
        "relation": relation, "gap": 0.0
    })
}

/// Compare what a fit reports for one comparison with the reference rows
/// in `expected`: every slack within `relative` of `size`, the same rows
/// binding. Full-rank cases also call assert_duals.
fn assert_rows(summary: &ConstraintSummary, expected: &Value, tolerance: &Value, size: f64) {
    let name = summary.comparison.name.as_str();
    assert_eq!(summary.outcome, ConstraintOutcome::Enforced {}, "{name}");
    let slack = numbers(&expected["slack"]);
    assert_eq!(summary.rows.len(), slack.len(), "{name}");
    let relative = number(&tolerance["relative"]);
    let binding = expected["binding"].as_array().expect("an array");
    assert_eq!(binding.len(), slack.len());
    for (index, row) in summary.rows.iter().enumerate() {
        assert!(
            (row.slack - slack[index]).abs() <= relative * size,
            "{name}[{index}]: slack {} against {}",
            row.slack,
            slack[index]
        );
        assert_eq!(
            row.binding,
            binding[index].as_bool().expect("a flag"),
            "{name}[{index}]: slack {}",
            row.slack
        );
    }
}

fn assert_duals(summary: &ConstraintSummary, expected: &[f64], tolerance: &Value) {
    let ours: Vec<f64> = summary.rows.iter().map(|row| row.multiplier).collect();
    assert_close(
        &ours,
        expected,
        number(&tolerance["multiplier_relative"]),
        &summary.comparison.name,
    );
}

fn largest(values: &[f64]) -> f64 {
    assert!(!values.is_empty() && values.iter().all(|value| value.is_finite()));
    values
        .iter()
        .fold(0.0_f64, |size, value| size.max(value.abs()))
}

#[test]
fn cohorts_held_in_order_equal_an_independent_quadratic_program() {
    let fixture = fixture(include_str!("../../../data/curve_fit/constrained_fit.json"));
    let tolerance = &fixture["tolerance"];
    let relative = number(&tolerance["relative"]);
    let (inputs, expected) = (&fixture["order"]["inputs"], &fixture["order"]["expected"]);
    let comparisons = inputs["comparisons"].as_array().expect("an array");
    let constraints: Vec<Value> = comparisons
        .iter()
        .map(|comparison| {
            let mut constraint = held(
                comparison["name"].as_str().expect("a name"),
                (row_of(&comparison["high"]), row_of(&comparison["low"])),
                &inputs["grid"],
                "same",
                "ge",
            );
            constraint["gap"] = comparison["gap"].clone();
            constraint
        })
        .collect();
    let spec_json = json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": "joint", "column": "rating", "levels": inputs["cohorts"] },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "w" },
        "terms": [{
            "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
            "knots": { "kind": "fixed", "values": inputs["knots"] },
            "scope": "per_cohort",
            "penalties": [{ "kind": "curvature", "weight": "lambda" }]
        }],
        "loss": { "kind": "squared" },
        "search": { "kind": "fixed", "values": {
            "lambda": { "per_cohort": inputs["lambda"] }
        } },
        "control": {
            "tolerance": 1e-10, "max_iterations": 200, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": constraints
    });
    let data = table(vec![
        strings("rating", &names(&inputs["cohort"])),
        floats("x", &numbers(&inputs["x"])),
        floats("y", &numbers(&inputs["y"])),
        floats("w", &numbers(&inputs["weight"])),
    ]);
    let model = fit(&spec(spec_json), &data).expect("fit");
    let diagnostics = model.get_diagnostics();

    let fitted = numbers(&expected["fitted"]);
    assert_close(
        &model.predict(&data).expect("predict"),
        &fitted,
        relative,
        "fitted value",
    );
    // Each cohort's served curve, past both ends of its range, where the
    // reference holds `x` to the range of the cohort's rows.
    let published = model.publish(parse_iso_date("2026-06-30").expect("a date"));
    let curve_grid = numbers(&expected["curve_grid"]);
    for cohort in names(&inputs["cohorts"]) {
        let served: Vec<f64> = curve_grid
            .iter()
            .map(|x| {
                let query = CurveQuery {
                    cohort: cohort.clone(),
                    x: *x,
                    levels: BTreeMap::new(),
                };
                published.value(&query).expect("a served value")
            })
            .collect();
        assert_close(
            &served,
            &numbers(&expected["served"][cohort.as_str()]),
            relative,
            "served value",
        );
    }

    let reports = expected["comparisons"].as_array().expect("an array");
    assert_eq!(diagnostics.constraints.len(), reports.len());
    let grid = numbers(&inputs["grid"]);
    let binding = expected["rows_at_bound"].as_u64().expect("binding count") as usize;
    for (summary, report) in diagnostics.constraints.iter().zip(reports) {
        let read_at: Vec<f64> = summary.rows.iter().map(|row| row.high_x).collect();
        assert_eq!(read_at, grid);
        assert_duals(summary, &numbers(&report["multiplier"]), tolerance);
        assert_rows(summary, report, tolerance, largest(&fitted));
    }
    // The reference found the rows at their bound independent, which is
    // what makes its multipliers the only ones.
    assert_eq!(expected["rows_at_bound"], expected["rank_of_rows_at_bound"]);
    for cohort in &diagnostics.cohorts {
        assert_eq!(cohort.outcome, Outcome::Converged {});
        assert_eq!(cohort.binding_rows, Some(binding));
    }
}

/// The constraints of the `shape` and `dense` cases: the curve not falling
/// from one point of `rising` to the next, at most the cap at one point
/// and equal to the pin at another.
fn shape_constraints(inputs: &Value) -> Value {
    let all = row_of(&json!("ALL"));
    let constant = |value: &Value| json!({ "kind": "constant", "value": value });
    json!([
        held(
            "rising",
            (all.clone(), all.clone()),
            &inputs["rising"],
            "consecutive",
            "ge"
        ),
        held(
            "cap",
            (constant(&inputs["cap"]["value"]), all.clone()),
            &json!([inputs["cap"]["x"]]),
            "same",
            "ge",
        ),
        held(
            "pinned",
            (all, constant(&inputs["pin"]["value"])),
            &json!([inputs["pin"]["x"]]),
            "same",
            "eq",
        ),
    ])
}

/// Fit one case of `constrained_fit.json` on a single curve under
/// `constraints` and compare the curve with the reference.
fn fit_shaped(case: &Value, loss: Value, constraints: Value, relative: f64) -> FittedModel {
    let (inputs, expected) = (&case["inputs"], &case["expected"]);
    let mut spec_json = pooled(&numbers(&inputs["knots"]), number(&inputs["lambda"]));
    spec_json["loss"] = loss;
    spec_json["constraints"] = constraints;
    let data = xyw(
        &numbers(&inputs["x"]),
        &numbers(&inputs["y"]),
        &numbers(&inputs["weight"]),
    );
    let model = fit(&spec(spec_json), &data).expect("fit");
    converged(&model);
    // Past both ends of the range, where the reference holds `x` to it.
    assert_close(
        &model
            .predict(&x_only(&numbers(&expected["curve_grid"])))
            .expect("predict"),
        &numbers(&expected["served"]),
        relative,
        "served value",
    );
    model
}

#[test]
fn a_curve_held_rising_capped_and_pinned_equals_an_independent_quadratic_program() {
    let fixture = fixture(include_str!("../../../data/curve_fit/constrained_fit.json"));
    let tolerance = &fixture["tolerance"];
    let relative = number(&tolerance["relative"]);
    // `shape` has rows at their bound that are independent, so its
    // multipliers are compared. `dense` has a grid twice as fine on a spline
    // of nine knots, where they depend on one another: the curve and the
    // slacks are unique and the multipliers are not, so the reference has
    // none.
    for (name, multipliers) in [("shape", true), ("dense", false)] {
        let case = &fixture[name];
        let (inputs, expected) = (&case["inputs"], &case["expected"]);
        let model = fit_shaped(
            case,
            json!({ "kind": "squared" }),
            shape_constraints(inputs),
            relative,
        );
        let fitted = numbers(&expected["fitted"]);
        let data = xyw(
            &numbers(&inputs["x"]),
            &numbers(&inputs["y"]),
            &numbers(&inputs["weight"]),
        );
        assert_close(
            &model.predict(&data).expect("predict"),
            &fitted,
            relative,
            "fitted value",
        );
        let diagnostics = model.get_diagnostics();
        let [rising, cap, pinned] = diagnostics.constraints.as_slice() else {
            panic!("three constraints")
        };
        for (summary, report) in [(rising, "rising"), (cap, "cap"), (pinned, "pinned")] {
            let report = &expected[report];
            if multipliers {
                assert_duals(summary, &numbers(&report["multiplier"]), tolerance);
            } else {
                assert!(
                    report.get("multiplier").is_none(),
                    "dependent rows have no unique dual"
                );
            }
            assert_rows(summary, report, tolerance, largest(&fitted));
        }
        let independent = expected["rows_at_bound"] == expected["rank_of_rows_at_bound"];
        assert_eq!(independent, multipliers, "{name}");
    }
}

/// The `shape` case with every weight and the penalty times `weight` and
/// every number on the response's scale times `unit`, fitted and read back
/// in the reference's own units.
fn assert_shape_at_scale(weight: f64, unit: f64) {
    let fixture = fixture(include_str!("../../../data/curve_fit/constrained_fit.json"));
    let tolerance = &fixture["tolerance"];
    let relative = number(&tolerance["relative"]);
    let (inputs, expected) = (&fixture["shape"]["inputs"], &fixture["shape"]["expected"]);
    let label = format!("weights times {weight:e}, responses times {unit:e}");
    let times = |values: Vec<f64>, by: f64| -> Vec<f64> {
        values.into_iter().map(|value| by * value).collect()
    };

    let mut constraints = shape_constraints(inputs);
    for pointer in ["/1/high/value", "/2/low/value"] {
        let value = constraints.pointer_mut(pointer).expect("a constant side");
        *value = json!(unit * number(value));
    }
    let mut spec_json = pooled(
        &numbers(&inputs["knots"]),
        weight * number(&inputs["lambda"]),
    );
    spec_json["constraints"] = constraints;
    spec_json["control"]["feasibility_tolerance"] = json!(unit * 1e-9);
    let data = xyw(
        &numbers(&inputs["x"]),
        &times(numbers(&inputs["y"]), unit),
        &times(numbers(&inputs["weight"]), weight),
    );
    let model = fit(&spec(spec_json), &data).unwrap_or_else(|error| panic!("{label}: {error}"));

    let diagnostics = model.get_diagnostics();
    assert_eq!(
        diagnostics.cohorts[0].outcome,
        Outcome::Converged {},
        "{label}"
    );
    let fitted = numbers(&expected["fitted"]);
    assert_close(
        &times(model.predict(&data).expect("predict"), 1.0 / unit),
        &fitted,
        relative,
        &label,
    );
    for (summary, report) in diagnostics
        .constraints
        .iter()
        .zip(["rising", "cap", "pinned"])
    {
        let report = &expected[report];
        let mut summary = summary.clone();
        for row in &mut summary.rows {
            row.slack /= unit;
            row.multiplier /= weight * unit;
        }
        assert_rows(&summary, report, tolerance, largest(&fitted));
        assert_duals(&summary, &numbers(&report["multiplier"]), tolerance);
    }
}

#[test]
fn the_scale_of_the_weights_and_the_unit_of_the_response_leave_a_constrained_fit_unchanged() {
    // Weights that sum to one, face amounts, and the ends of what a column
    // might hold; and a spread as a decimal in place of basis points.
    for weight in [1e-12, 1e-8, 1.0 / 60.0, 1e4, 1e9, 1e12] {
        assert_shape_at_scale(weight, 1.0);
    }
    for unit in [1e-4, 1e4] {
        assert_shape_at_scale(1.0, unit);
        assert_shape_at_scale(1e9, unit);
    }
}

#[test]
fn a_huber_fit_held_rising_equals_the_reference_loop_and_an_independent_minimizer() {
    let fixture = fixture(include_str!("../../../data/curve_fit/constrained_fit.json"));
    let tolerance = &fixture["tolerance"];
    let relative = number(&tolerance["huber_relative"]);
    let case = &fixture["huber"];
    let (inputs, expected) = (&case["inputs"], &case["expected"]);
    let all = row_of(&json!("ALL"));
    let rising = held(
        "rising",
        (all.clone(), all),
        &inputs["rising"],
        "consecutive",
        "ge",
    );
    let loss = json!({
        "kind": "huber",
        "multiple": inputs["multiple"],
        "floor": inputs["floor"],
        "burn_in": inputs["burn_in"]
    });
    let model = fit_shaped(case, loss, json!([rising]), relative);

    let diagnostics = model.get_diagnostics();
    let cohort = &diagnostics.cohorts[0];
    // The scale and the threshold are those the fit froze before the rows
    // were applied.
    let scale = number(&expected["scale"]);
    assert!((cohort.scale.expect("huber") - scale).abs() <= relative * scale);
    let threshold = number(&expected["threshold"]);
    assert!((cohort.threshold.expect("huber") - threshold).abs() <= relative * threshold);

    let served = numbers(&expected["served"]);
    let [rising] = diagnostics.constraints.as_slice() else {
        panic!("one rising constraint")
    };
    assert_rows(
        rising,
        &expected["rising"],
        &json!({"relative":relative}),
        largest(&served),
    );
    // The only active increment is at row seven. SciPy root on the clipped
    // KKT score at the independent R threshold gives its unique multiplier.
    // Use the fixture's relative dual tolerance as in the squared cases.
    assert_duals(
        rising,
        &[
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            15.22650363479922,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
        ],
        tolerance,
    );
    assert_eq!(cohort.binding_rows, Some(1));

    // The independent part: a barrier method minimizing the Huber objective
    // under the rows at the frozen threshold, with no reweighting.
    assert_close(
        &model
            .predict(&x_only(&numbers(&expected["curve_grid"])))
            .expect("predict"),
        &numbers(&expected["minimizer_served"]),
        number(&tolerance["minimizer_relative"]),
        "minimizer value",
    );
}
