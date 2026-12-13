//! Constraints: orders, bounds and pins held at grid points.

use std::collections::BTreeMap;

use finstack_quant_core::ErrorKind;
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{
    ConstraintOutcome, ConstraintSummary, CurveQuery, FittedModel, Outcome, PublishedCurve,
    SkipReason, SolveFailure, fit,
};
use serde_json::{Value, json};

use crate::common::{floats, pooled, spec, spread, strings, table, xyw};

/// One training row: cohort, `x`, response, weight and level.
type Row = (&'static str, f64, f64, f64, &'static str);

const RATINGS: [&str; 3] = ["A", "BBB", "BB"];
const KNOTS: [f64; 4] = [1.0, 3.0, 6.0, 10.0];
/// The range of `x` each of [`RATINGS`] covers in [`rows`].
const RANGES: [(f64, f64); 3] = [(0.5, 12.0), (0.5, 9.0), (0.5, 6.0)];
/// The feasibility tolerance of every spec here.
const FEASIBILITY: f64 = 1e-9;

/// Forty rows of each rating, interleaved, each over its own range of `x`.
///
/// Level for level `BBB` lies above `A` everywhere, by five at `x = 0` and
/// widening, and `BB` lies far above both. `EUR` is twenty wider than
/// `USD` in every rating. Four in five rows of `A` are `EUR` and one in
/// five of `BBB`, so at each rating's own average mix the base curve of
/// `BBB` starts about five below that of `A` and crosses it near
/// `x = 4.7`.
fn rows() -> Vec<Row> {
    (0..120)
        .map(|index| {
            let (cohort, step) = (index % 3, index / 3);
            let (low, high) = RANGES[cohort];
            let x = match step {
                0 => low,
                1 => high,
                _ => low + (high - low) * ((step as f64 * 0.618_033_988_75) % 1.0),
            };
            let euro = match cohort {
                0 => step % 5 != 0,
                1 => step % 5 == 0,
                _ => step % 2 == 0,
            };
            let curve = [100.0, 105.0, 180.0][cohort] + [12.0, 16.0, 20.0][cohort] * x.ln_1p();
            let effect = if euro { 20.0 } else { 0.0 };
            let noise = 0.8 * (1.3 * index as f64).sin();
            let weight = 0.5 + ((index * 5) % 7) as f64 / 3.0;
            (
                RATINGS[cohort],
                x,
                curve + effect + noise,
                weight,
                if euro { "EUR" } else { "USD" },
            )
        })
        .collect()
}

/// [`rows`] with one gross outlier in every tenth row.
fn contaminated() -> Vec<Row> {
    let mut rows = rows();
    for (index, row) in rows.iter_mut().enumerate() {
        if index % 10 == 4 {
            row.2 += [60.0, -80.0, 150.0][index % 3];
        }
    }
    rows
}

/// A table with the columns `rating`, `x`, `y`, `w` and `level`.
fn table_of(rows: &[Row]) -> TableEnvelope {
    let column = |pick: fn(&Row) -> f64| -> Vec<f64> { rows.iter().map(pick).collect() };
    table(vec![
        strings("rating", &rows.iter().map(|row| row.0).collect::<Vec<_>>()),
        floats("x", &column(|row| row.1)),
        floats("y", &column(|row| row.2)),
        floats("w", &column(|row| row.3)),
        strings("level", &rows.iter().map(|row| row.4).collect::<Vec<_>>()),
    ])
}

/// A spec over [`RATINGS`] in the given cohort mode: a spline in `x` and a
/// level effect `ccy`, both per cohort, with the given constraints.
fn rated(mode: &str, loss: Value, constraints: Value) -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": mode, "column": "rating", "levels": RATINGS },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "w" },
        "terms": [
            {
                "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                "knots": { "kind": "fixed", "values": KNOTS },
                "scope": "per_cohort",
                "penalties": [{ "kind": "curvature", "weight": "lambda" }]
            },
            {
                "kind": "categorical", "name": "ccy", "column": "level", "unseen": "error",
                "scope": "per_cohort",
                "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            }
        ],
        "loss": loss,
        "search": { "kind": "fixed", "values": {
            "lambda": { "scalar": 1.0 },
            "ridge": { "scalar": 0.01 }
        } },
        "control": {
            "tolerance": 1e-9, "max_iterations": 200, "min_pivot": 1e-10,
            "feasibility_tolerance": FEASIBILITY
        },
        "constraints": constraints
    })
}

fn squared() -> Value {
    json!({ "kind": "squared" })
}

fn huber() -> Value {
    json!({ "kind": "huber", "multiple": 1.345, "floor": 0.5, "burn_in": 4 })
}

fn average() -> Value {
    json!([{ "kind": "average", "term": "ccy" }])
}

fn level(level: &str) -> Value {
    json!([{ "kind": "level", "term": "ccy", "level": level }])
}

/// A hypothetical observation of `cohort` with `effects`.
fn row(cohort: &str, effects: Value) -> Value {
    json!({ "kind": "row", "cohort": cohort, "effects": effects })
}

fn constant(value: f64) -> Value {
    json!({ "kind": "constant", "value": value })
}

/// A grid every `step` over the union of the two sides' ranges.
fn union(step: f64) -> Value {
    json!({
        "column": "x",
        "points": { "kind": "stepped", "over": "union", "step": step },
        "pairing": "same"
    })
}

/// A grid of fixed points, both sides at the same point.
fn fixed(values: &[f64]) -> Value {
    json!({ "column": "x", "points": { "kind": "fixed", "values": values }, "pairing": "same" })
}

/// `high - low >= 0` over `grid`.
fn compare(name: &str, high: Value, low: Value, grid: Value) -> Value {
    json!({
        "kind": "compare", "name": name, "high": high, "low": low,
        "grid": grid, "relation": "ge", "gap": 0.0
    })
}

/// An order across `across` with every side at `others`.
fn ladder(across: &[&str], others: Value, grid: Value) -> Value {
    json!({
        "kind": "ordered_ladder", "name": "rating_order", "across": across,
        "within": null, "others": others, "grid": grid, "gap": 0.0
    })
}

fn fitted(value: Value, rows: &[Row]) -> FittedModel {
    fit(&spec(value), &table_of(rows)).expect("a fit")
}

fn published(model: &FittedModel) -> PublishedCurve {
    model.publish(parse_iso_date("2026-06-30").expect("a date"))
}

/// The served value of `cohort` at `x` with `ccy` at `level`, or at the
/// cohort's average mix when `level` is `None`.
fn served(curve: &PublishedCurve, cohort: &str, x: f64, level: Option<&str>) -> f64 {
    let levels: BTreeMap<String, String> = level
        .map(|level| ("ccy".to_string(), level.to_string()))
        .into_iter()
        .collect();
    curve
        .value(&CurveQuery {
            cohort: cohort.to_string(),
            x,
            levels,
        })
        .expect("a served value")
}

fn enforced(summary: &ConstraintSummary) -> bool {
    summary.outcome == ConstraintOutcome::Enforced {}
}

fn skipped(summary: &ConstraintSummary, reason: SkipReason) -> bool {
    summary.outcome == ConstraintOutcome::Skipped { reason }
        && summary.rows.is_empty()
        && summary.max_violation.is_none()
}

/// The number of rows that bind over every constraint of a model.
fn binding(model: &FittedModel) -> usize {
    model
        .get_diagnostics()
        .constraints
        .iter()
        .flat_map(|summary| &summary.rows)
        .filter(|row| row.binding)
        .count()
}

fn predictions(model: &FittedModel, rows: &[Row]) -> Vec<u64> {
    model
        .predict(&table_of(rows))
        .expect("predictions")
        .iter()
        .map(|value| value.to_bits())
        .collect()
}

#[test]
fn an_order_across_cohorts_holds_at_every_grid_point_of_the_served_curves() {
    let rows = rows();
    let order = json!([ladder(&RATINGS, average(), union(0.7))]);
    let free = fitted(rated("joint", squared(), json!([])), &rows);
    let held = fitted(rated("joint", squared(), order.clone()), &rows);
    let (free_curve, curve) = (published(&free), published(&held));

    // Without the order the base curve of BBB starts below that of A.
    assert!(served(&free_curve, "BBB", 0.5, None) < served(&free_curve, "A", 0.5, None) - 1.0);

    let diagnostics = held.get_diagnostics();
    assert_eq!(diagnostics.constraints.len(), 2);
    // Each pair with the union of its two ranges and the end of the shorter
    // one, where that cohort's served curve turns flat.
    let pairs = [
        ("BBB", "A", (0.5, 12.0), 9.0),
        ("BB", "BBB", (0.5, 9.0), 6.0),
    ];
    for (summary, (high, low, span, inner)) in diagnostics.constraints.iter().zip(pairs) {
        assert!(enforced(summary));
        assert_eq!(summary.comparison.name, "rating_order");
        // The grid runs over the union of the two ranges, past the end of
        // the shorter one, where that cohort is served flat.
        let first = summary.rows.first().expect("rows");
        let last = summary.rows.last().expect("rows");
        assert_eq!((first.high_x, last.high_x), span);
        for row in &summary.rows {
            assert_eq!(row.high_x, row.low_x);
            let direct =
                served(&curve, high, row.high_x, None) - served(&curve, low, row.low_x, None);
            assert!(
                direct >= -FEASIBILITY,
                "{high} over {low} at {}",
                row.high_x
            );
            assert!(
                (row.slack - direct).abs() < 1e-9,
                "{} against {direct}",
                row.slack
            );
            assert_eq!(row.binding, row.slack.abs() <= FEASIBILITY);
            assert!(row.binding || row.multiplier == 0.0);
            assert!(row.multiplier >= 0.0);
        }
        // Every knot inside the span is a grid point, though no step of
        // 0.7 from 0.5 lands on one, and so is the end of the shorter range.
        for point in KNOTS.iter().filter(|knot| **knot < span.1).chain([&inner]) {
            assert!(summary.rows.iter().any(|row| row.high_x == *point));
        }
    }

    // BBB is held up to A at the short end, is clear of it in the middle,
    // and is held up to it again past the end of its own range, where it
    // is served flat and A goes on rising. BB never touches BBB.
    let (lower, upper) = (&diagnostics.constraints[0], &diagnostics.constraints[1]);
    assert!(lower.rows.first().expect("rows").binding);
    assert!(lower.rows.iter().any(|row| !row.binding && row.slack > 0.5));
    assert!(lower.rows.last().expect("rows").binding);
    assert!(served(&free_curve, "BBB", 12.0, None) < served(&free_curve, "A", 12.0, None));
    assert!(upper.rows.iter().all(|row| !row.binding));

    // The count of binding rows is the problem's, on every cohort, and the
    // degrees of freedom are the unconstrained formula's.
    let count = binding(&held);
    assert!(count > 0);
    for (with, without) in diagnostics
        .cohorts
        .iter()
        .zip(&free.get_diagnostics().cohorts)
    {
        assert_eq!(with.outcome, Outcome::Converged {});
        assert_eq!(with.binding_rows, Some(count));
        assert_eq!(without.binding_rows, Some(0));
        assert_eq!(with.degrees_of_freedom, without.degrees_of_freedom);
    }
    assert!(free.get_diagnostics().constraints.is_empty());

    // The same inputs give the same fit.
    let again = fitted(rated("joint", squared(), order), &rows);
    assert_eq!(again.get_diagnostics(), diagnostics);
    assert_eq!(predictions(&again, &rows), predictions(&held, &rows));
}

#[test]
fn the_reported_fine_grid_violation_matches_a_direct_evaluation() {
    let rows = rows();
    // Two points: the order is held at each of them and fails before the
    // first, where no point of the grid looks.
    let grid = [3.0, 9.0];
    let coarse = json!([compare(
        "bbb_over_a",
        row("BBB", average()),
        row("A", average()),
        fixed(&grid)
    )]);
    let model = fitted(rated("joint", squared(), coarse), &rows);
    let curve = published(&model);
    let summary = &model.get_diagnostics().constraints[0];
    assert!(enforced(summary));
    assert_eq!(summary.rows.len(), 2);

    // The finer grid: the two points and the ends of the union of the two
    // ranges, every interval in eight equal steps.
    let nodes = [0.5, 3.0, 9.0, 12.0];
    let mut direct = 0.0_f64;
    for pair in nodes.windows(2) {
        for step in 0..=8 {
            let x = pair[0] + (pair[1] - pair[0]) * f64::from(step) / 8.0;
            let difference = served(&curve, "BBB", x, None) - served(&curve, "A", x, None);
            direct = direct.max(-difference);
        }
    }
    let reported = summary.max_violation.expect("an enforced comparison");
    assert!(direct > 1.0, "{direct}");
    assert!(
        (reported - direct).abs() < 1e-9,
        "{reported} against {direct}"
    );

    // On a grid dense enough to hold the order everywhere it is zero to the
    // tolerance.
    let dense = json!([compare(
        "bbb_over_a",
        row("BBB", average()),
        row("A", average()),
        union(0.125)
    )]);
    let model = fitted(rated("joint", squared(), dense), &rows);
    let reported = model.get_diagnostics().constraints[0]
        .max_violation
        .expect("an enforced comparison");
    assert!(reported < 1e-3, "{reported}");
}

#[test]
fn an_average_template_and_a_like_for_like_template_differ_when_the_mixes_differ() {
    let rows = rows();
    let free = fitted(rated("joint", squared(), json!([])), &rows);
    let across = ["A", "BBB"];
    let at = |others: Value| {
        fitted(
            rated(
                "joint",
                squared(),
                json!([ladder(&across, others, union(0.5))]),
            ),
            &rows,
        )
    };
    let by_average = at(average());
    let by_level = at(level("USD"));
    let by_mix = at(json!([{
        "kind": "mix", "term": "ccy", "shares": { "EUR": 0.5, "USD": 0.5 }
    }]));

    // Level for level the two ratings are in order already, so those
    // ladders change nothing; at each rating's own mix they are not, and
    // that ladder moves both curves.
    assert_eq!(binding(&by_level), 0);
    assert_eq!(binding(&by_mix), 0);
    assert!(binding(&by_average) > 0);
    assert_eq!(predictions(&by_level, &rows), predictions(&free, &rows));
    assert_eq!(predictions(&by_mix, &rows), predictions(&free, &rows));
    assert_ne!(predictions(&by_average, &rows), predictions(&free, &rows));

    let (moved, unmoved) = (published(&by_average), published(&by_level));
    for cohort in across {
        let shift = served(&moved, cohort, 0.75, None) - served(&unmoved, cohort, 0.75, None);
        assert!(shift.abs() > 0.5, "{cohort} moved by {shift}");
    }

    // The mix is read as declared: the slack of its first row is the
    // difference of the two bases, each with half of both effects.
    let summary = &by_mix.get_diagnostics().constraints[0];
    let x = summary.rows[0].high_x;
    let curve = published(&by_mix);
    let mixed = |cohort: &str| {
        0.5 * served(&curve, cohort, x, Some("EUR")) + 0.5 * served(&curve, cohort, x, Some("USD"))
    };
    assert!((summary.rows[0].slack - (mixed("BBB") - mixed("A"))).abs() < 1e-9);
}

#[test]
fn a_ladder_orders_the_levels_inside_each_cohort_and_the_cohorts_end_to_end() {
    let rows = rows();
    let notches = json!([{
        "kind": "ordered_ladder", "name": "notches", "across": ["A", "BBB"],
        "within": { "term": "ccy", "levels": ["USD", "EUR"] },
        "others": [], "grid": union(1.0), "gap": 2.0
    }]);
    let model = fitted(rated("joint", squared(), notches), &rows);
    let curve = published(&model);

    // (cohort, level) of the high side and of the low side, in the order
    // the ladder stands for.
    let expected = [
        (("A", "EUR"), ("A", "USD")),
        (("BBB", "USD"), ("A", "EUR")),
        (("BBB", "EUR"), ("BBB", "USD")),
    ];
    let constraints = &model.get_diagnostics().constraints;
    assert_eq!(constraints.len(), expected.len());
    for (summary, (high, low)) in constraints.iter().zip(expected) {
        assert!(enforced(summary));
        let comparison = serde_json::to_value(&summary.comparison).expect("JSON");
        assert_eq!(comparison["name"], "notches");
        assert_eq!(comparison["relation"], "ge");
        assert_eq!(comparison["gap"], 2.0);
        assert_eq!(comparison["high"], row(high.0, level(high.1)));
        assert_eq!(comparison["low"], row(low.0, level(low.1)));
        for row in &summary.rows {
            let direct = served(&curve, high.0, row.high_x, Some(high.1))
                - served(&curve, low.0, row.low_x, Some(low.1));
            assert!(direct >= 2.0 - FEASIBILITY, "{high:?} over {low:?}");
            assert!((row.slack - (direct - 2.0)).abs() < 1e-9);
        }
    }
    // The tightest level of the wider rating is held above the widest level
    // of the tighter one; inside a rating the levels are far apart already.
    assert!(constraints[1].rows.iter().any(|row| row.binding));
    assert!(constraints[0].rows.iter().all(|row| !row.binding));
    assert!(constraints[2].rows.iter().all(|row| !row.binding));
}

#[test]
fn a_shared_term_cancels_when_both_sides_state_it_alike_and_binds_every_cohort_when_they_do_not() {
    let rows = rows();
    let shared = |constraints: Value| {
        let mut value = rated("joint", squared(), constraints);
        value["terms"][1]["scope"] = json!("shared");
        fitted(value, &rows)
    };
    // With one effect per level for every rating, the base curves are in
    // order already; a gap of twelve is not there at the short end.
    let apart = |others: Value| {
        json!([{
            "kind": "ordered_ladder", "name": "rating_order", "across": ["A", "BBB"],
            "within": null, "others": others, "grid": union(0.5), "gap": 12.0
        }])
    };
    let free = shared(json!([]));
    let by_average = shared(apart(average()));
    let by_level = shared(apart(level("EUR")));

    // The same level of a shared term adds one number to both sides, so the
    // two ladders ask for the same thing and give the same fit to the bit.
    assert!(binding(&by_average) > 0);
    assert_ne!(predictions(&by_average, &rows), predictions(&free, &rows));
    assert_eq!(
        predictions(&by_level, &rows),
        predictions(&by_average, &rows)
    );
    assert_eq!(
        by_level.get_diagnostics().constraints[0].rows,
        by_average.get_diagnostics().constraints[0].rows
    );

    // Two levels of the shared term compared inside one rating: the row
    // holds coefficients every rating reads, so the gap it forces shows in
    // all of them.
    let spread = |curve: &PublishedCurve, cohort: &str| {
        served(curve, cohort, 4.0, Some("EUR")) - served(curve, cohort, 4.0, Some("USD"))
    };
    let wider = shared(json!([{
        "kind": "compare", "name": "eur_over_usd",
        "high": row("A", level("EUR")), "low": row("A", level("USD")),
        "grid": fixed(&[4.0]), "relation": "ge", "gap": 25.0
    }]));
    let (before, after) = (published(&free), published(&wider));
    for cohort in RATINGS {
        assert!((spread(&before, cohort) - 20.0).abs() < 1.0);
        assert!((spread(&after, cohort) - 25.0).abs() < 1e-8, "{cohort}");
    }
    assert!(wider.get_diagnostics().constraints[0].rows[0].binding);
}

/// Sixty rows on `[0.5, 10]` that start below zero, rise, dip below zero
/// again near `x = 6` and rise to about 52 at the long end, where the
/// fitted spline, carried on in a straight line from its last knot, reads
/// about 61.
fn dipping() -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut x = spread(58, 0.5, 10.0);
    x.extend([0.5, 10.0]);
    let y = x
        .iter()
        .enumerate()
        .map(|(index, x)| {
            30.0 * x.ln_1p() - 45.0 * (-(x - 6.0) * (x - 6.0) / 2.0).exp() - 20.0
                + 0.5 * (1.7 * index as f64).sin()
        })
        .collect();
    let w = vec![1.0; x.len()];
    (x, y, w)
}

/// The pooled spline of [`dipping`] under `constraints`.
fn pooled_under(loss: Value, constraints: Value) -> Value {
    let mut value = pooled(&[1.0, 3.0, 5.0, 7.0, 9.0], 0.5);
    value["loss"] = loss;
    value["constraints"] = constraints;
    value
}

#[test]
fn a_curve_is_held_monotone_not_negative_and_pinned() {
    let (x, y, w) = dipping();
    let data = xyw(&x, &y, &w);
    let all = row("ALL", json!([]));
    let constraints = json!([
        {
            "kind": "compare", "name": "not_falling", "high": all, "low": all,
            "grid": {
                "column": "x",
                "points": { "kind": "stepped", "over": "overlap", "step": 0.25 },
                "pairing": "consecutive"
            },
            "relation": "ge", "gap": 0.0
        },
        compare("not_negative", all.clone(), constant(0.0), union(0.25)),
        {
            "kind": "compare", "name": "pinned", "high": all, "low": constant(70.0),
            "grid": fixed(&[10.0]), "relation": "eq", "gap": 0.0
        }
    ]);
    let free = fit(&spec(pooled_under(squared(), json!([]))), &data).expect("fit");
    let held = fit(&spec(pooled_under(squared(), constraints)), &data).expect("fit");
    let at = |model: &FittedModel, x: f64| -> f64 {
        model
            .predict(&table(vec![floats("x", &[x])]))
            .expect("a prediction")[0]
    };

    // Unheld, the curve is negative at the short end, falls into the dip
    // and ends well short of the pin.
    assert!(at(&free, 0.5) < -1.0);
    assert!(at(&free, 6.0) < at(&free, 4.5) - 1.0);
    assert!(at(&free, 10.0) < 65.0);

    let [rising, positive, pinned] = held.get_diagnostics().constraints.as_slice() else {
        panic!("three constraints")
    };
    assert!(enforced(rising) && enforced(positive) && enforced(pinned));
    for row in &rising.rows {
        assert!(row.low_x < row.high_x);
        let direct = at(&held, row.high_x) - at(&held, row.low_x);
        assert!(
            direct >= -FEASIBILITY,
            "falls from {} to {}",
            row.low_x,
            row.high_x
        );
        assert!((row.slack - direct).abs() < 1e-9);
    }
    for row in &positive.rows {
        let direct = at(&held, row.high_x);
        assert!(direct >= -FEASIBILITY, "{direct} at {}", row.high_x);
        assert!((row.slack - direct).abs() < 1e-9);
    }
    assert_eq!(pinned.rows.len(), 1);
    assert!((at(&held, 10.0) - 70.0).abs() <= FEASIBILITY);
    assert!(pinned.rows[0].binding);
    assert!(pinned.rows[0].multiplier != 0.0);
    assert!(rising.rows.iter().any(|row| row.binding));
    // Rising to the pin, the curve clears zero without being held to it.
    assert!(positive.rows.iter().all(|row| !row.binding));

    // A curve that does not fall on the grid falls nowhere on the finer
    // one by more than a hair. The pin is an equality and is measured at
    // its own point, where it is met, however far the curve is from 70
    // elsewhere.
    assert!(rising.max_violation.expect("enforced") < 1e-2);
    assert!(positive.max_violation.expect("enforced") < 1e-2);
    assert!(70.0 - at(&held, 0.5) > 50.0);
    assert!(pinned.max_violation.expect("enforced") <= FEASIBILITY);

    let summary = &held.get_diagnostics().cohorts[0];
    assert_eq!(summary.binding_rows, Some(binding(&held)));
    assert!(summary.min_curve_value.expect("converged") >= -FEASIBILITY);

    // Held to zero alone, the curve rests on it at the short end and
    // clears it further out.
    let floor = json!([compare("not_negative", all, constant(0.0), union(0.25))]);
    let held = fit(&spec(pooled_under(squared(), floor)), &data).expect("fit");
    let positive = &held.get_diagnostics().constraints[0];
    assert!(positive.rows[0].binding);
    assert!(
        positive
            .rows
            .iter()
            .any(|row| !row.binding && row.slack > 5.0)
    );
    for row in &positive.rows {
        assert!(at(&held, row.high_x) >= -FEASIBILITY);
    }
}

#[test]
fn constraints_that_do_not_bind_leave_the_fit_unchanged_to_the_bit() {
    for (loss, rows) in [(squared(), rows()), (huber(), contaminated())] {
        // Level for level the ratings are in order without help.
        let order = json!([ladder(&RATINGS, level("USD"), union(0.5))]);
        let free = fitted(rated("joint", loss.clone(), json!([])), &rows);
        let held = fitted(rated("joint", loss, order), &rows);
        assert_eq!(predictions(&held, &rows), predictions(&free, &rows));
        assert_eq!(
            held.get_diagnostics().cohorts,
            free.get_diagnostics().cohorts
        );
        assert_eq!(
            held.get_diagnostics().shared_degrees_of_freedom,
            free.get_diagnostics().shared_degrees_of_freedom
        );
        let constraints = &held.get_diagnostics().constraints;
        assert_eq!(constraints.len(), 2);
        for summary in constraints {
            assert!(enforced(summary));
            assert!(
                summary
                    .rows
                    .iter()
                    .all(|row| !row.binding && row.slack > 1.0 && row.multiplier == 0.0)
            );
            assert_eq!(summary.max_violation, Some(0.0));
        }
    }
}

#[test]
fn a_robust_fit_under_binding_constraints_converges_inside_the_budget() {
    let rows = contaminated();
    let order = json!([ladder(&RATINGS, average(), union(0.5))]);
    let free = fitted(rated("joint", huber(), json!([])), &rows);
    let held = fitted(rated("joint", huber(), order), &rows);
    let curve = published(&held);

    assert!(binding(&held) > 0);
    for (with, without) in held
        .get_diagnostics()
        .cohorts
        .iter()
        .zip(&free.get_diagnostics().cohorts)
    {
        assert_eq!(with.outcome, Outcome::Converged {});
        assert_eq!(without.outcome, Outcome::Converged {});
        // The scale and the threshold are the ones the fit without the
        // constraints froze, and its solves are counted with the rest.
        assert_eq!(
            (with.scale, with.threshold),
            (without.scale, without.threshold)
        );
        assert!(with.scale.is_some());
        assert!(with.iterations > without.iterations);
        assert!(with.iterations < 200);
        assert_eq!(with.binding_rows, Some(binding(&held)));
    }
    for summary in &held.get_diagnostics().constraints {
        assert!(enforced(summary));
        let comparison = serde_json::to_value(&summary.comparison).expect("JSON");
        let (high, low) = (
            comparison["high"]["cohort"].as_str().expect("a cohort"),
            comparison["low"]["cohort"].as_str().expect("a cohort"),
        );
        for row in &summary.rows {
            let direct =
                served(&curve, high, row.high_x, None) - served(&curve, low, row.low_x, None);
            assert!(
                direct >= -FEASIBILITY,
                "{high} over {low} at {}",
                row.high_x
            );
        }
    }
}

#[test]
fn independent_cohorts_are_each_held_to_their_own_constraints() {
    let rows = rows();
    // A stays at or below 130, which its long end exceeds; BB stays at or
    // above zero, which it does anyway.
    let constraints = json!([
        compare("a_capped", constant(130.0), row("A", average()), union(0.5)),
        compare(
            "bb_not_negative",
            row("BB", average()),
            constant(0.0),
            union(0.5)
        ),
    ]);
    let free = fitted(rated("independent", squared(), json!([])), &rows);
    let held = fitted(rated("independent", squared(), constraints), &rows);
    let curve = published(&held);

    let diagnostics = held.get_diagnostics();
    let [capped, positive] = diagnostics.constraints.as_slice() else {
        panic!("two constraints")
    };
    assert!(enforced(capped) && enforced(positive));
    let bound: usize = capped.rows.iter().filter(|row| row.binding).count();
    assert!(bound > 0);
    for row in &capped.rows {
        assert!(served(&curve, "A", row.low_x, None) <= 130.0 + FEASIBILITY);
    }
    assert!(served(&published(&free), "A", 12.0, None) > 135.0);

    // Each cohort counts the rows of its own problem, and a cohort no
    // binding row belongs to is the fit it was.
    let counts: Vec<Option<usize>> = diagnostics
        .cohorts
        .iter()
        .map(|cohort| cohort.binding_rows)
        .collect();
    assert_eq!(counts, [Some(bound), Some(0), Some(0)]);
    let cohort = |rows: &[Row], rating: &str| -> Vec<Row> {
        rows.iter().filter(|row| row.0 == rating).copied().collect()
    };
    for rating in ["BBB", "BB"] {
        let part = cohort(&rows, rating);
        assert_eq!(predictions(&held, &part), predictions(&free, &part));
    }
    let part = cohort(&rows, "A");
    assert_ne!(predictions(&held, &part), predictions(&free, &part));
}

#[test]
fn a_comparison_that_cannot_be_made_is_skipped_and_reported() {
    let all = rows();
    let without =
        |rating: &str| -> Vec<Row> { all.iter().filter(|row| row.0 != rating).copied().collect() };

    // A cohort with no rows: both steps of the ladder that name it are
    // skipped, and its neighbors are not compared in its place.
    let rows = without("BBB");
    let order = json!([ladder(&RATINGS, average(), union(0.5))]);
    let free = fitted(rated("joint", squared(), json!([])), &rows);
    let held = fitted(rated("joint", squared(), order), &rows);
    let constraints = &held.get_diagnostics().constraints;
    assert_eq!(constraints.len(), 2);
    assert!(
        constraints
            .iter()
            .all(|summary| skipped(summary, SkipReason::CohortNotFitted))
    );
    assert_eq!(predictions(&held, &rows), predictions(&free, &rows));
    assert_eq!(held.get_diagnostics().cohorts[0].binding_rows, Some(0));
    assert_eq!(held.get_diagnostics().cohorts[1].binding_rows, None);

    // The same when cohorts are fitted apart.
    let positive = json!([compare(
        "bbb_not_negative",
        row("BBB", average()),
        constant(0.0),
        union(0.5)
    )]);
    let held = fitted(rated("independent", squared(), positive), &rows);
    assert!(skipped(
        &held.get_diagnostics().constraints[0],
        SkipReason::CohortNotFitted
    ));

    // A level one side's cohort never saw. Under `unseen: error` it cannot
    // be served, and the comparison is skipped; under `unseen: zero` it is
    // served at an effect of zero, and compared there.
    let rows: Vec<Row> = all
        .iter()
        .filter(|row| !(row.0 == "BB" && row.4 == "EUR"))
        .copied()
        .collect();
    let euros = json!([
        compare(
            "bb_over_bbb_eur",
            row("BB", level("EUR")),
            row("BBB", level("EUR")),
            union(0.5)
        ),
        compare(
            "bbb_over_a_eur",
            row("BBB", level("EUR")),
            row("A", level("EUR")),
            union(0.5)
        ),
    ]);
    let held = fitted(rated("joint", squared(), euros.clone()), &rows);
    let constraints = &held.get_diagnostics().constraints;
    assert!(skipped(&constraints[0], SkipReason::UnseenLevel));
    assert!(enforced(&constraints[1]));

    let mut lenient = rated("joint", squared(), euros);
    lenient["terms"][1]["unseen"] = json!("zero");
    let held = fitted(lenient, &rows);
    let constraints = &held.get_diagnostics().constraints;
    assert!(enforced(&constraints[0]) && enforced(&constraints[1]));
    let curve = published(&held);
    let first = &constraints[0].rows[0];
    let direct =
        served(&curve, "BB", first.high_x, None) - served(&curve, "BBB", first.low_x, Some("EUR"));
    assert!((first.slack - direct).abs() < 1e-9);

    // Ranges that do not meet: the overlap grid is empty.
    let rows: Vec<Row> = all
        .iter()
        .filter(|row| match row.0 {
            "A" => row.1 <= 3.0,
            "BBB" => row.1 >= 5.0,
            _ => true,
        })
        .copied()
        .collect();
    let overlap = json!([compare(
        "bbb_over_a",
        row("BBB", average()),
        row("A", average()),
        json!({
            "column": "x",
            "points": { "kind": "stepped", "over": "overlap", "step": 0.5 },
            "pairing": "same"
        })
    )]);
    let held = fitted(rated("joint", squared(), overlap), &rows);
    assert!(skipped(
        &held.get_diagnostics().constraints[0],
        SkipReason::EmptyGrid
    ));
}

#[test]
fn constraints_no_fit_satisfies_are_an_error_naming_the_constraint_and_the_point() {
    let rows = rows();
    let data = table_of(&rows);
    let message = |constraints: Value| -> String {
        let error = fit(&spec(rated("joint", squared(), constraints)), &data)
            .expect_err("no fit satisfies them");
        assert_eq!(error.kind(), ErrorKind::Validation);
        error.to_string()
    };

    // A at least ten above BBB and BBB at least ten above A at one point.
    let apart = |name: &str, high: &str, low: &str| {
        json!({
            "kind": "compare", "name": name,
            "high": row(high, average()), "low": row(low, average()),
            "grid": fixed(&[4.0]), "relation": "ge", "gap": 10.0
        })
    };
    let infeasible = message(json!([
        apart("a_over_bbb", "A", "BBB"),
        apart("bbb_over_a", "BBB", "A")
    ]));
    assert!(infeasible.contains("cannot all hold"), "{infeasible}");
    assert!(
        infeasible.contains("constraint 'a_over_bbb'")
            || infeasible.contains("constraint 'bbb_over_a'"),
        "{infeasible}"
    );
    assert!(infeasible.contains("at x 4"), "{infeasible}");
    assert!(
        infeasible.contains("with ccy at its average"),
        "{infeasible}"
    );

    // The same point pinned to two values: the second pin is the one named.
    let pin = |name: &str, value: f64| {
        json!({
            "kind": "compare", "name": name,
            "high": row("A", level("USD")), "low": constant(value),
            "grid": fixed(&[4.0]), "relation": "eq", "gap": 0.0
        })
    };
    let inconsistent = message(json!([pin("pin_low", 100.0), pin("pin_high", 120.0)]));
    assert!(
        inconsistent.contains(
            "constraint 'pin_high' (cohort 'A' with ccy 'USD' against the constant 120) at x 4"
        ),
        "{inconsistent}"
    );
    assert!(
        inconsistent.contains("contradicts the other equalities"),
        "{inconsistent}"
    );

    // A rise of one asked between two points past the end of the range,
    // where the curve is served flat.
    let flat = message(json!([{
        "kind": "compare", "name": "rising",
        "high": row("BB", average()), "low": row("BB", average()),
        "grid": {
            "column": "x", "points": { "kind": "fixed", "values": [5.0, 7.0, 8.0] },
            "pairing": "consecutive"
        },
        "relation": "ge", "gap": 1.0
    }]));
    assert!(flat.contains("constraint 'rising'"), "{flat}");
    assert!(flat.contains("at x 8 against 7"), "{flat}");

    // A step that would give more than ten thousand points.
    let fine = message(json!([compare(
        "too_fine",
        row("A", average()),
        constant(0.0),
        union(1e-4)
    )]));
    assert!(fine.contains("constraint 'too_fine'"), "{fine}");
    assert!(fine.contains("more than 10000 points"), "{fine}");
}

#[test]
fn pins_too_close_to_hold_together_are_an_error_naming_the_second() {
    let (x, y, w) = dipping();
    let data = xyw(&x, &y, &w);
    // The curve pinned to 50 at one point and to 51 at a point `apart`
    // from it, with `others` beside the two pins.
    let pinned = |apart: f64, others: Vec<Value>| {
        let pin = |name: &str, at: f64, value: f64| {
            json!({
                "kind": "compare", "name": name,
                "high": row("ALL", json!([])), "low": constant(value),
                "grid": fixed(&[at]), "relation": "eq", "gap": 0.0
            })
        };
        let mut constraints = others;
        constraints.extend([pin("first", 4.0, 50.0), pin("second", 4.0 + apart, 51.0)]);
        fit(&spec(pooled_under(squared(), json!(constraints))), &data)
    };

    // A billionth apart the two rows read as one equality stated twice
    // with two values.
    let repeated = pinned(1e-9, Vec::new()).expect_err("one point, two values");
    assert_eq!(repeated.kind(), ErrorKind::Validation, "{repeated}");
    assert!(
        repeated.to_string().contains(
            "constraint 'second' (cohort 'ALL' against the constant 51) at x 4.000000001 \
             is an equality that contradicts the other equalities"
        ),
        "{repeated}"
    );

    // A ten-millionth apart they are two rows, and a curve through both
    // exists, but the solver finds none. The pin that all but repeats the
    // other is named, with or without a constraint that has nothing to do
    // with the two.
    let rising = json!({
        "kind": "compare", "name": "rising",
        "high": row("ALL", json!([])), "low": row("ALL", json!([])),
        "grid": {
            "column": "x",
            "points": { "kind": "stepped", "over": "union", "step": 0.5 },
            "pairing": "consecutive"
        },
        "relation": "ge", "gap": 0.0
    });
    for others in [Vec::new(), vec![rising]] {
        let unresolved = pinned(1e-7, others).expect_err("the solver finds no curve");
        assert_eq!(unresolved.kind(), ErrorKind::Validation, "{unresolved}");
        assert!(
            unresolved.to_string().contains(
                "constraint 'second' (cohort 'ALL' against the constant 51) at x 4.0000001 \
                 is an equality that contradicts the other equalities"
            ),
            "{unresolved}"
        );
    }

    // A thousandth apart the curve climbs one between them.
    let model = pinned(1e-3, Vec::new()).expect("a fit");
    let at = model
        .predict(&table(vec![floats("x", &[4.0, 4.001])]))
        .expect("predictions");
    assert!((at[0] - 50.0).abs() <= FEASIBILITY && (at[1] - 51.0).abs() <= FEASIBILITY);
}

#[test]
fn an_equality_on_a_grid_denser_than_the_spline_is_held_when_a_curve_meets_it() {
    let (x, y, w) = dipping();
    let data = xyw(&x, &y, &w);
    let at = [0.5, 1.7, 3.0, 4.4, 6.0, 8.3, 10.0];
    let queries = table(vec![floats("x", &at)]);
    // The curve equal to 10 on the grid, and the curve equal to itself one
    // grid point back. A constant curve meets either, and a grid with more
    // points than the spline has coefficients repeats it many times over.
    let cases = [
        ("same", constant(10.0)),
        ("consecutive", row("ALL", json!([]))),
    ];
    for step in [2.0, 0.5, 0.05, 0.01] {
        for (pairing, low) in &cases {
            let held = json!({
                "kind": "compare", "name": "held",
                "high": row("ALL", json!([])), "low": low,
                "grid": {
                    "column": "x",
                    "points": { "kind": "stepped", "over": "union", "step": step },
                    "pairing": pairing
                },
                "relation": "eq", "gap": 0.0
            });
            let model = fit(&spec(pooled_under(squared(), json!([held]))), &data)
                .unwrap_or_else(|error| panic!("{pairing} at step {step}: {error}"));
            let summary = &model.get_diagnostics().constraints[0];
            assert!(enforced(summary), "{pairing} at step {step}");
            assert!(
                summary
                    .rows
                    .iter()
                    .all(|row| row.slack.abs() <= FEASIBILITY),
                "{pairing} at step {step}"
            );
            let values = model.predict(&queries).expect("predictions");
            let level = if *pairing == "same" { 10.0 } else { values[0] };
            for value in &values {
                assert!(
                    (value - level).abs() <= 1e-7,
                    "{pairing} at step {step}: {value} against {level}"
                );
            }
        }
    }
}

#[test]
fn a_solve_the_constraints_defeat_is_that_cohorts_outcome_and_the_others_are_fitted() {
    let rows = rows();
    // A is pinned to zero at one point and to a billion a thousandth away.
    // A curve through both exists, with coefficients near a trillion, where
    // no slack can be shown to be within a billionth. BBB is held above
    // zero, which it is anyway.
    let pin = |name: &str, at: f64, value: f64| {
        json!({
            "kind": "compare", "name": name,
            "high": row("A", average()), "low": constant(value),
            "grid": fixed(&[at]), "relation": "eq", "gap": 0.0
        })
    };
    let constraints = json!([
        pin("low_pin", 4.0, 0.0),
        pin("high_pin", 4.001, 1e9),
        compare(
            "bbb_not_negative",
            row("BBB", average()),
            constant(0.0),
            union(0.5)
        ),
    ]);
    let free = fitted(rated("independent", squared(), json!([])), &rows);
    let held = fitted(rated("independent", squared(), constraints.clone()), &rows);

    let diagnostics = held.get_diagnostics();
    let outcomes: Vec<Outcome> = diagnostics
        .cohorts
        .iter()
        .map(|cohort| cohort.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            Outcome::SolveFailed {
                failure: SolveFailure::RowOutsideTolerance
            },
            Outcome::Converged {},
            Outcome::Converged {},
        ]
    );
    // The failed cohort keeps what its solves recorded and has no fit.
    let failed = &diagnostics.cohorts[0];
    assert!(failed.min_pivot.is_some());
    assert!(failed.degrees_of_freedom.is_none() && failed.binding_rows.is_none());
    let [low_pin, high_pin, not_negative] = diagnostics.constraints.as_slice() else {
        panic!("three constraints")
    };
    assert!(skipped(low_pin, SkipReason::CohortNotFitted));
    assert!(skipped(high_pin, SkipReason::CohortNotFitted));
    assert!(enforced(not_negative));

    // The other cohorts are the fits they would have been, and are served.
    let cohort =
        |rating: &str| -> Vec<Row> { rows.iter().filter(|row| row.0 == rating).copied().collect() };
    for rating in ["BBB", "BB"] {
        let part = cohort(rating);
        assert_eq!(predictions(&held, &part), predictions(&free, &part));
    }
    let error = held
        .predict(&table_of(&cohort("A")))
        .expect_err("no fit to predict from");
    assert!(
        error
            .to_string()
            .contains("cohort 'A', which has no converged fit (outcome: solve_failed)"),
        "{error}"
    );
    let curve = published(&held);
    curve.validate().expect("a curve the loader accepts");
    assert!(curve.cohorts[0].curve.is_none());
    assert!(curve.cohorts[1].curve.is_some() && curve.cohorts[2].curve.is_some());

    // In a joint fit the cohorts share the solve, and its failure.
    let joint = fitted(rated("joint", squared(), constraints), &rows);
    for cohort in &joint.get_diagnostics().cohorts {
        assert_eq!(
            cohort.outcome,
            Outcome::SolveFailed {
                failure: SolveFailure::RowOutsideTolerance
            }
        );
    }
    assert!(
        joint
            .get_diagnostics()
            .constraints
            .iter()
            .all(|summary| skipped(summary, SkipReason::CohortNotFitted))
    );
}

#[test]
fn an_equality_is_measured_at_its_own_points() {
    let (x, y, w) = dipping();
    // The curve pinned to 12 at two points. Between them nothing holds it
    // to 12, and it is three away.
    let pin = json!({
        "kind": "compare", "name": "pin",
        "high": row("ALL", json!([])), "low": constant(12.0),
        "grid": fixed(&[2.0, 8.0]), "relation": "eq", "gap": 0.0
    });
    let model = fit(
        &spec(pooled_under(squared(), json!([pin]))),
        &xyw(&x, &y, &w),
    )
    .expect("a fit");
    let summary = &model.get_diagnostics().constraints[0];
    assert!(enforced(summary));
    let worst = summary
        .rows
        .iter()
        .fold(0.0_f64, |held, row| held.max(row.slack.abs()));
    let reported = summary.max_violation.expect("a violation");
    assert!(reported <= FEASIBILITY, "{reported}");
    assert!(
        (reported - worst).abs() <= 1e-12,
        "{reported} against {worst}"
    );
    let at = model
        .predict(&table(vec![floats("x", &[2.0, 5.0, 8.0])]))
        .expect("predictions");
    assert!((at[0] - 12.0).abs() <= FEASIBILITY && (at[2] - 12.0).abs() <= FEASIBILITY);
    assert!((at[1] - 12.0).abs() > 1.0, "{}", at[1]);
}

#[test]
fn a_published_curve_says_what_each_comparison_came_to() {
    let rows: Vec<Row> = rows().into_iter().filter(|row| row.0 != "BB").collect();
    // BBB above A, which binds nowhere or somewhere; BB above BBB, which
    // cannot be compared because BB has no rows.
    let constraints = json!([ladder(&RATINGS, average(), union(0.5))]);
    let model = fitted(rated("joint", squared(), constraints), &rows);
    let diagnostics = model.get_diagnostics();
    let curve = published(&model);
    curve.validate().expect("a curve the loader accepts");

    assert_eq!(curve.constraints.len(), 2);
    for (held, summary) in curve.constraints.iter().zip(&diagnostics.constraints) {
        assert_eq!(held.comparison, summary.comparison);
        assert_eq!(held.outcome, summary.outcome);
        assert_eq!(held.max_violation, summary.max_violation);
    }
    assert_eq!(curve.constraints[0].outcome, ConstraintOutcome::Enforced {});
    assert!(curve.constraints[0].max_violation.is_some());
    assert_eq!(
        curve.constraints[1].outcome,
        ConstraintOutcome::Skipped {
            reason: SkipReason::CohortNotFitted
        }
    );
    assert!(curve.constraints[1].max_violation.is_none());

    // The loader holds the list to the spec's comparisons and each entry to
    // its outcome.
    let bytes = serde_json::to_vec(&curve).expect("bytes");
    let limits = finstack_quant_core::contract::LoadLimits::default();
    let reloaded = PublishedCurve::from_slice_strict(&bytes, &limits).expect("reloads");
    assert_eq!(reloaded, curve);
    let mut short = curve.clone();
    short.constraints.pop();
    assert!(short.validate().is_err());
    let mut unstated = curve.clone();
    unstated.constraints[0].max_violation = None;
    assert!(unstated.validate().is_err());
    let mut overstated = curve;
    overstated.constraints[1].max_violation = Some(0.0);
    assert!(overstated.validate().is_err());
}

#[test]
fn a_constrained_fit_publishes_and_reloads() {
    let rows = rows();
    let order = json!([ladder(&RATINGS, average(), union(0.5))]);
    let held = fitted(rated("joint", squared(), order), &rows);
    let curve = published(&held);
    curve.validate().expect("a valid curve");
    let count = binding(&held);
    assert!(
        curve
            .cohorts
            .iter()
            .all(|cohort| cohort.summary.binding_rows == Some(count))
    );
    // The spec the curve carries states the constraints it was fitted
    // under.
    assert_eq!(curve.spec, *held.get_spec());
    assert_eq!(curve.spec.constraints.len(), 1);
}
