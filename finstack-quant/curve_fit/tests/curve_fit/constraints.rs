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

// Each row in orders.json is (x, high contribution, low contribution,
// slack after the specified gap, binding). A constant side is folded into
// the gap. Values come from independent NumPy active-set solutions of the
// weighted normal equations on a SciPy natural spline basis. The Huber
// reference uses the unconstrained weighted MAD after four reweightings.
// Ties in the weighted median use binary64 sums in observation order.
#[derive(serde::Deserialize)]
struct ExpectedRow(f64, f64, f64, f64, bool);
fn reference(name: &str) -> Vec<Vec<ExpectedRow>> {
    let mut checks: BTreeMap<String, Vec<Vec<ExpectedRow>>> =
        serde_json::from_str(include_str!("../data/checks/orders.json")).unwrap();
    checks.remove(name).expect("an independent order fixture")
}

fn close(value: f64, expected: f64, tolerance: f64) {
    assert!(
        (value - expected).abs() <= tolerance,
        "{value} vs {expected} with tolerance {tolerance}"
    );
}
fn check_counts(model: &FittedModel, counts: [usize; 3]) {
    let cohorts = &model.get_diagnostics().cohorts;
    assert_eq!(cohorts.len(), 3);
    for (cohort, count) in cohorts.iter().zip(counts) {
        assert_eq!(cohort.outcome, Outcome::Converged {});
        assert_eq!(cohort.binding_rows, Some(count));
    }
}

fn check_rows(summary: &ConstraintSummary, reference: &[ExpectedRow], tolerance: f64) {
    assert!(enforced(summary));
    assert_eq!(summary.rows.len(), reference.len());
    for (row, ExpectedRow(x, _, _, slack, binding)) in summary.rows.iter().zip(reference) {
        close(row.high_x, *x, 1e-12);
        close(row.low_x, *x, 1e-12);
        close(row.slack, *slack, tolerance);
        assert_eq!(row.binding, *binding, "x={x}, slack={}", row.slack);
        assert!(row.multiplier >= 0.0);
        if !binding {
            assert_eq!(row.multiplier, 0.0);
        }
    }
}

fn check_order(
    curve: &PublishedCurve,
    summary: &ConstraintSummary,
    reference: &[ExpectedRow],
    high: (&str, Option<&str>),
    low: (&str, Option<&str>),
    tolerance: f64,
) {
    check_rows(summary, reference, tolerance);
    for ExpectedRow(x, h, l, _, _) in reference {
        close(served(curve, high.0, *x, high.1), *h, tolerance);
        close(served(curve, low.0, *x, low.1), *l, tolerance);
    }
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

    // Endpoint values of the free model, plus every constrained grid
    // level and slack in the independent reference.
    for (rating, short, long) in [
        ("A", 122.5439034019094, 147.02857486697346),
        ("BBB", 117.85635634410406, 146.69845512351662),
    ] {
        close(served(&free_curve, rating, 0.5, None), short, 1e-10);
        close(served(&free_curve, rating, 12.0, None), long, 1e-10);
    }
    let diagnostics = held.get_diagnostics();
    assert_eq!(diagnostics.constraints.len(), 2);
    let rows_by_pair = reference("order");
    for (j, (high, low)) in [("BBB", "A"), ("BB", "BBB")].into_iter().enumerate() {
        let summary = &diagnostics.constraints[j];
        assert_eq!(summary.comparison.name, "rating_order");
        check_order(
            &curve,
            summary,
            &rows_by_pair[j],
            (high, None),
            (low, None),
            FEASIBILITY,
        );
    }
    check_counts(&held, [7; 3]);
    check_counts(&free, [0; 3]);
    for fit in [&held, &free] {
        // Smoother traces use the unconstrained Hessian in both cases.
        for (c, df) in fit.get_diagnostics().cohorts.iter().zip([
            4.91940728196833,
            4.911600367970399,
            4.227930669299786,
        ]) {
            close(c.degrees_of_freedom.unwrap(), df, 1e-11);
        }
    }
    assert!(free.get_diagnostics().constraints.is_empty());

    // The same inputs give the same fit.
    let again = fitted(rated("joint", squared(), order), &rows);
    assert_eq!(again.get_diagnostics(), diagnostics);
    assert_eq!(predictions(&again, &rows), predictions(&held, &rows));
}

#[test]
fn the_reported_fine_grid_violation_matches_the_constrained_reference() {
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

    // Independent evaluation at the two grid points, the union ends,
    // and eight equal subdivisions of each intervening interval.
    check_order(
        &curve,
        summary,
        &reference("coarse")[0],
        ("BBB", None),
        ("A", None),
        FEASIBILITY,
    );
    check_counts(&model, [1; 3]);
    close(
        summary.max_violation.unwrap(),
        5.445032202473527,
        FEASIBILITY,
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
    let summary = &model.get_diagnostics().constraints[0];
    check_order(
        &published(&model),
        summary,
        &reference("dense")[0],
        ("BBB", None),
        ("A", None),
        FEASIBILITY,
    );
    check_counts(&model, [22; 3]);
    close(summary.max_violation.unwrap(), 0.0, FEASIBILITY);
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
    check_counts(&by_level, [0; 3]);
    check_counts(&by_mix, [0; 3]);
    check_counts(&by_average, [7; 3]);
    check_order(
        &published(&by_average),
        &by_average.get_diagnostics().constraints[0],
        &reference("average")[0],
        ("BBB", None),
        ("A", None),
        FEASIBILITY,
    );
    check_order(
        &published(&by_level),
        &by_level.get_diagnostics().constraints[0],
        &reference("usd")[0],
        ("BBB", Some("USD")),
        ("A", Some("USD")),
        FEASIBILITY,
    );
    check_rows(
        &by_mix.get_diagnostics().constraints[0],
        &reference("mixed")[0],
        FEASIBILITY,
    );
    assert_eq!(predictions(&by_level, &rows), predictions(&free, &rows));
    assert_eq!(predictions(&by_mix, &rows), predictions(&free, &rows));
    assert_ne!(predictions(&by_average, &rows), predictions(&free, &rows));

    let (moved, unmoved) = (published(&by_average), published(&by_level));
    for (rating, held, base, eur, usd) in [
        (
            "A",
            121.4792553597109,
            123.76230197527862,
            126.3269440375719,
            106.26536490905863,
        ),
        (
            "BBB",
            121.4792553597109,
            119.26562330424362,
            133.49727876220638,
            113.64107228816161,
        ),
    ] {
        close(served(&moved, rating, 0.75, None), held, FEASIBILITY);
        close(served(&unmoved, rating, 0.75, None), base, FEASIBILITY);
        let curve = published(&by_mix);
        close(served(&curve, rating, 0.5, Some("EUR")), eur, FEASIBILITY);
        close(served(&curve, rating, 0.5, Some("USD")), usd, FEASIBILITY);
    }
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
    check_counts(&model, [4; 3]);
    let references = reference("notches");
    for (j, (summary, (high, low))) in constraints.iter().zip(expected).enumerate() {
        assert!(enforced(summary));
        let comparison = serde_json::to_value(&summary.comparison).expect("JSON");
        assert_eq!(comparison["name"], "notches");
        assert_eq!(comparison["relation"], "ge");
        assert_eq!(comparison["gap"], 2.0);
        assert_eq!(comparison["high"], row(high.0, level(high.1)));
        assert_eq!(comparison["low"], row(low.0, level(low.1)));
        check_order(
            &curve,
            summary,
            &references[j],
            (high.0, Some(high.1)),
            (low.0, Some(low.1)),
            FEASIBILITY,
        );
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
    for model in [&by_average, &by_level] {
        check_counts(model, [6; 3]);
        check_order(
            &published(model),
            &model.get_diagnostics().constraints[0],
            &reference("shared")[0],
            ("BBB", None),
            ("A", None),
            FEASIBILITY,
        );
    }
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
    let wider = shared(json!([{
        "kind": "compare", "name": "eur_over_usd",
        "high": row("A", level("EUR")), "low": row("A", level("USD")),
        "grid": fixed(&[4.0]), "relation": "ge", "gap": 25.0
    }]));
    let (before, after) = (published(&free), published(&wider));
    check_counts(&wider, [1; 3]);
    check_order(
        &after,
        &wider.get_diagnostics().constraints[0],
        &reference("wider")[0],
        ("A", Some("EUR")),
        ("A", Some("USD")),
        FEASIBILITY,
    );
    for (cohort, uneur, unusd, eur, usd) in [
        (
            "A",
            140.16822907339656,
            120.18949868419291,
            142.0972854616067,
            117.09728546160672,
        ),
        (
            "BBB",
            150.53205567985904,
            130.55332529065538,
            154.10909036869742,
            129.1090903686974,
        ),
        (
            "BB",
            232.64387529725045,
            212.66514490804678,
            235.02554436305786,
            210.02554436305786,
        ),
    ] {
        close(served(&before, cohort, 4., Some("EUR")), uneur, FEASIBILITY);
        close(served(&before, cohort, 4., Some("USD")), unusd, FEASIBILITY);
        close(served(&after, cohort, 4., Some("EUR")), eur, FEASIBILITY);
        close(served(&after, cohort, 4., Some("USD")), usd, FEASIBILITY);
    }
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
    for (x, expected) in [
        (0.5, -9.560127110387405),
        (4.5, 7.8394218000359945),
        (6.0, 5.263744258769469),
        (10.0, 61.17548802411697),
    ] {
        close(at(&free, x), expected, FEASIBILITY);
    }

    let [rising, positive, pinned] = held.get_diagnostics().constraints.as_slice() else {
        panic!("three constraints")
    };
    assert!(enforced(rising) && enforced(positive) && enforced(pinned));
    // Independent weighted KKT solutions on the natural spline basis.
    // Each point gives x, pinned monotone value, floor-only value and
    // floor-only binding flag. Each pair gives both ends, slack and flag.
    #[derive(serde::Deserialize)]
    struct Ref {
        points: Vec<(f64, f64, f64, bool)>,
        pairs: Vec<(f64, f64, f64, bool)>,
    }
    let reference: Ref =
        serde_json::from_str(include_str!("../data/checks/monotone.json")).unwrap();
    assert_eq!(rising.rows.len(), 38);
    assert_eq!(positive.rows.len(), 39);
    assert_eq!(rising.rows.len(), reference.pairs.len());
    assert_eq!(positive.rows.len(), reference.points.len());
    for (row, (low, high, slack, binding)) in rising.rows.iter().zip(reference.pairs) {
        assert_eq!((row.low_x, row.high_x), (low, high));
        close(row.slack, slack, FEASIBILITY);
        assert_eq!(row.binding, binding);
    }
    for (row, &(x, level, _, _)) in positive.rows.iter().zip(&reference.points) {
        assert_eq!(row.high_x, x);
        close(at(&held, x), level, FEASIBILITY);
        close(row.slack, level, FEASIBILITY);
        assert!(!row.binding);
    }
    assert_eq!(pinned.rows.len(), 1);
    assert!(pinned.rows[0].binding);
    assert!(pinned.rows[0].multiplier != 0.);
    close(pinned.rows[0].slack, 0., FEASIBILITY);
    // Eight subdivisions per quarter-year interval. The minimum is at
    // the first point, and the largest fall is on the interior grid.
    close(
        rising.max_violation.unwrap(),
        0.0004060437711341791,
        FEASIBILITY,
    );
    close(positive.max_violation.unwrap(), 0., FEASIBILITY);
    close(pinned.max_violation.unwrap(), 0., FEASIBILITY);
    let summary = &held.get_diagnostics().cohorts[0];
    assert_eq!(summary.binding_rows, Some(3));
    close(
        summary.min_curve_value.unwrap(),
        1.346978908117916,
        FEASIBILITY,
    );

    let floor = json!([compare("not_negative", all, constant(0.0), union(0.25))]);
    let held = fit(&spec(pooled_under(squared(), floor)), &data).expect("fit");
    let positive = &held.get_diagnostics().constraints[0];
    assert_eq!(held.get_diagnostics().cohorts[0].binding_rows, Some(1));
    assert_eq!(positive.rows.len(), reference.points.len());
    for (row, (x, _, level, binding)) in positive.rows.iter().zip(reference.points) {
        assert_eq!(row.high_x, x);
        close(at(&held, x), level, FEASIBILITY);
        close(row.slack, level, FEASIBILITY);
        assert_eq!(row.binding, binding);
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
fn an_active_floor_keeps_the_unconstrained_mad_and_clipped_score() {
    // Three independent knot means, each with residuals -1, 0, 1 bp.
    // The unconstrained MAD is 1. Re-estimating it after the floor
    // moves the first knot to 10 would give 2. All three residuals
    // there clip, so stationarity requires a multiplier of 3 thresholds.
    let mut model = pooled(&[0., 1., 2.], 0.);
    model["loss"] = huber();
    model["constraints"] = json!([{
        "kind":"compare", "name":"floor", "relation":"ge", "gap":0.,
        "high":{"kind":"row","cohort":"ALL","effects":[]},
        "low":{"kind":"constant","value":10.},
        "grid":{"column":"x","points":{"kind":"fixed","values":[0.]},"pairing":"same"}
    }]);
    let data = xyw(
        &[0., 0., 0., 1., 1., 1., 2., 2., 2.],
        &[-1., 0., 1., -1., 0., 1., -1., 0., 1.],
        &[1.; 9],
    );
    let result = fit(&spec(model), &data).expect("Huber fit with an active floor");
    let diagnostics = result.get_diagnostics();
    let cohort = &diagnostics.cohorts[0];
    assert_eq!(cohort.outcome, Outcome::Converged {});
    // Roundoff in the exact symmetric means, absolute feasibility
    // in bp, and ten relative stop budgets on a score below 6.
    assert!((cohort.scale.unwrap() - 1.4826).abs() < 1e-13);
    assert!((cohort.threshold.unwrap() - 1.994097).abs() < 1e-13);
    let row = &diagnostics.constraints[0].rows[0];
    assert!(row.binding);
    assert!(row.slack.abs() <= 1e-9);
    assert!((row.multiplier - 5.982291).abs() < 6e-9);
}

#[test]
fn a_robust_fit_under_binding_constraints_converges_inside_the_budget() {
    let rows = contaminated();
    let order = json!([ladder(&RATINGS, average(), union(0.5))]);
    let free = fitted(rated("joint", huber(), json!([])), &rows);
    let held = fitted(rated("joint", huber(), order), &rows);
    let curve = published(&held);

    check_counts(&held, [7; 3]);
    check_counts(&free, [0; 3]);
    let expected = [
        (0.18749226156958348, 0.5),
        (2.2140194303717036, 2.9778561338499414),
        (0.2701130544445977, 0.5),
    ];
    for (i, with) in held.get_diagnostics().cohorts.iter().enumerate() {
        let without = &free.get_diagnostics().cohorts[i];
        for c in [with, without] {
            close(c.scale.unwrap(), expected[i].0, 1e-10);
            close(c.threshold.unwrap(), expected[i].1, 1e-10);
        }
        assert!(with.iterations > without.iterations);
        assert!(with.iterations < 200);
    }
    // Huber convergence is relative to coefficients near 250 bp.
    // Allow four final IRLS steps, keeping feasibility at 1e-9 bp.
    let checks = reference("robust");
    let summaries = &held.get_diagnostics().constraints;
    assert_eq!(summaries.len(), 2);
    for (i, (high, low)) in [("BBB", "A"), ("BB", "BBB")].into_iter().enumerate() {
        check_order(
            &curve,
            &summaries[i],
            &checks[i],
            (high, None),
            (low, None),
            1e-6,
        );
        for row in &summaries[i].rows {
            assert!(row.slack >= -FEASIBILITY);
        }
    }
}

/// The solver's answer is taken when rounding stops it just short of its own
/// target. On these rows it cannot reach the target at most of the weights
/// below, and every one of the fits exists.
#[test]
fn a_fit_rounding_stops_just_short_of_the_solver_target_converges() {
    let rows: [(f64, f64, f64); 30] = [
        (1.501, 77.6, 1.0),
        (1.607, 67.5, 3.0),
        (1.682, 80.7, 3.0),
        (1.932, 83.8, 0.5),
        (2.101, 91.7, 1.5),
        (2.107, 72.2, 0.75),
        (2.163, 86.5, 3.0),
        (2.615, 92.0, 0.3),
        (3.355, 80.4, 1.5),
        (3.509, 85.4, 3.0),
        (5.315, 91.1, 0.5),
        (6.216, 87.1, 1.5),
        (7.303, 93.8, 1.5),
        (7.472, 96.4, 1.5),
        (7.644, 103.9, 0.3),
        (8.043, 107.2, 0.3),
        (8.608, 103.0, 1.5),
        (8.614, 103.0, 0.75),
        (9.263, 96.8, 2.5),
        (10.588, 95.2, 3.0),
        (10.650, 105.3, 0.5),
        (10.748, 90.9, 0.75),
        (11.058, 88.1, 0.75),
        (11.236, 100.7, 0.75),
        (11.246, 82.6, 1.0),
        (11.611, 97.8, 0.5),
        (12.124, 81.5, 3.0),
        (13.589, 87.5, 0.5),
        (13.808, 91.4, 0.3),
        (13.862, 102.7, 1.0),
    ];
    let x: Vec<f64> = rows.iter().map(|row| row.0).collect();
    let y: Vec<f64> = rows.iter().map(|row| row.1).collect();
    let all = row("ALL", json!([]));
    let mut grid = union(0.5);
    grid["pairing"] = json!("consecutive");
    for multiple in 1..=20 {
        let multiple = f64::from(multiple);
        let w: Vec<f64> = rows.iter().map(|row| multiple * row.2).collect();
        let mut value = pooled(&[1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 14.0], multiple);
        value["loss"] = huber();
        value["constraints"] = json!([compare(
            "not_falling",
            all.clone(),
            all.clone(),
            grid.clone()
        )]);
        let model = fit(&spec(value), &xyw(&x, &y, &w)).unwrap();
        let diagnostics = model.get_diagnostics();
        assert!(
            matches!(diagnostics.cohorts[0].outcome, Outcome::Converged { .. }),
            "weights times {multiple}: {:?}",
            diagnostics.cohorts[0].outcome
        );
        let slacks = diagnostics.constraints[0].rows.iter().map(|row| row.slack);
        assert!(slacks.fold(f64::INFINITY, f64::min) >= -FEASIBILITY);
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
    let cap = reference("cap");
    let floor = reference("positive");
    check_rows(capped, &cap[0], FEASIBILITY);
    check_rows(positive, &floor[0], FEASIBILITY);
    for ExpectedRow(x, _, value, _, _) in &cap[0] {
        close(served(&curve, "A", *x, None), *value, FEASIBILITY);
    }
    for ExpectedRow(x, value, _, _, _) in &floor[0] {
        close(served(&curve, "BB", *x, None), *value, FEASIBILITY);
    }
    close(
        served(&published(&free), "A", 12., None),
        147.02857486697346,
        FEASIBILITY,
    );
    check_counts(&held, [3, 0, 0]);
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

    // A level one side's cohort never saw: there is no estimate of it to
    // compare, whatever the policy for predicting it.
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
    for unseen in ["error", "zero"] {
        let mut value = rated("joint", squared(), euros.clone());
        value["terms"][1]["unseen"] = json!(unseen);
        let held = fitted(value, &rows);
        let constraints = &held.get_diagnostics().constraints;
        assert!(skipped(&constraints[0], SkipReason::UnseenLevel));
        assert!(enforced(&constraints[1]));
    }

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
fn a_level_a_cohort_does_not_hold_leaves_the_effects_of_the_levels_it_holds_alone() {
    let rows = rows();
    let with = |mode: &str, constraints: Value| {
        let mut value = rated(mode, squared(), constraints);
        value["terms"][1]["unseen"] = json!("zero");
        fitted(value, &rows)
    };
    // No cohort holds GBP. Its effect is not known to lie above that of EUR,
    // so the steps that name it ask for nothing; read at zero, the average
    // of the levels held, they would push the effects of USD and EUR to
    // zero, and with a gap no fit would meet them.
    let ladder = |name: &str, across: Value, gap: f64| {
        json!({
            "kind": "ordered_ladder", "name": name, "across": across,
            "within": { "term": "ccy", "levels": ["USD", "EUR", "GBP"] },
            "others": [], "grid": union(1.0), "gap": gap
        })
    };
    for gap in [0.0, 2.0] {
        for (mode, constraints) in [
            ("joint", json!([ladder("both", json!(["A", "BBB"]), gap)])),
            (
                "independent",
                json!([
                    ladder("first", json!(["A"]), gap),
                    ladder("second", json!(["BBB"]), gap)
                ]),
            ),
        ] {
            let free = with(mode, json!([]));
            let held = with(mode, constraints);
            for summary in &held.get_diagnostics().constraints {
                let comparison = serde_json::to_string(&summary.comparison).expect("JSON");
                if comparison.contains("GBP") {
                    assert!(skipped(summary, SkipReason::UnseenLevel), "{comparison}");
                } else {
                    assert!(enforced(summary), "{comparison}");
                }
            }
            assert_eq!(predictions(&held, &rows), predictions(&free, &rows));
        }
    }

    // A mix that holds a share of such a level is no more known than it is.
    let mix = json!([{
        "kind": "mix", "term": "ccy", "shares": { "USD": 0.5, "GBP": 0.5 }
    }]);
    let held = with(
        "independent",
        json!([compare(
            "capped_mix",
            constant(50.0),
            row("A", mix),
            union(1.0)
        )]),
    );
    assert!(skipped(
        &held.get_diagnostics().constraints[0],
        SkipReason::UnseenLevel
    ));
}

#[test]
fn a_shared_effect_is_served_but_cannot_supply_missing_local_support() {
    let rows = [
        ("A", 1., 80., 1., "USD"),
        ("A", 3., 80., 1., "USD"),
        ("A", 6., 80., 1., "USD"),
        ("A", 10., 80., 1., "USD"),
        ("BBB", 1., 100., 1., "USD"),
        ("BBB", 3., 100., 1., "USD"),
        ("BBB", 6., 100., 1., "USD"),
        ("BBB", 10., 100., 1., "USD"),
        ("BBB", 1., 120., 1., "EUR"),
        ("BBB", 3., 120., 1., "EUR"),
        ("BBB", 6., 120., 1., "EUR"),
        ("BBB", 10., 120., 1., "EUR"),
    ];
    let mixed = json!([{"kind":"mix","term":"ccy","shares":{"EUR":0.0,"USD":1.0}}]);
    let mut value = rated(
        "joint",
        squared(),
        json!([
            ladder(&["A", "BBB"], level("EUR"), fixed(&[3.])),
            compare("mix", row("A", mixed), constant(0.), fixed(&[3.])),
            compare(
                "supported",
                row("BBB", level("EUR")),
                constant(0.),
                fixed(&[3.])
            )
        ]),
    );
    value["terms"][1]["scope"] = json!("shared");
    value["search"]["values"]["ridge"]["scalar"] = json!(0.0);
    for policy in ["zero", "error"] {
        value["terms"][1]["unseen"] = json!(policy);
        let model = fitted(value.clone(), &rows);
        let summaries = &model.get_diagnostics().constraints;
        assert_eq!(summaries.len(), 3);
        assert!(skipped(&summaries[0], SkipReason::UnseenLevel));
        assert!(skipped(&summaries[1], SkipReason::UnseenLevel));
        assert!(enforced(&summaries[2]));
        // BBB identifies a 20 bp EUR premium. Constant splines with this
        // premium have zero loss and zero penalty. Allow 1e-10 bp for the
        // well-conditioned solve and off-knot interpolation.
        let curve = published(&model);
        close(served(&curve, "A", 4.0, Some("EUR")), 100.0, 1e-10);
        assert_eq!(curve.constraints[0].outcome, summaries[0].outcome);
        let probe = table(vec![
            strings("rating", &["A"]),
            floats("x", &[4.]),
            strings("level", &["EUR"]),
        ]);
        close(
            model.predict(&probe).expect("pooled effect")[0],
            100.,
            1e-10,
        );
    }
}

#[test]
fn two_sides_that_are_alike_ask_nothing_of_the_curve_and_cannot_hold_a_gap() {
    // The levels' shares of the weight of `BBB`. The effects average to zero
    // over them, so this mix is the average, and what rounding leaves of
    // the difference is not a coefficient a fit can use.
    let own_mix = json!([{
        "kind": "mix", "term": "ccy",
        "shares": { "EUR": 0.2122905027932961, "USD": 0.7877094972067038 }
    }]);
    let alike = |gap: f64| {
        let mut constraint = compare(
            "alike",
            row("BBB", own_mix.clone()),
            row("BBB", average()),
            fixed(&[4.0]),
        );
        constraint["gap"] = json!(gap);
        json!([constraint])
    };
    let rows = rows();
    let free = fitted(rated("independent", squared(), json!([])), &rows);
    let held = fitted(rated("independent", squared(), alike(0.0)), &rows);
    assert_eq!(predictions(&held, &rows), predictions(&free, &rows));
    let summary = &held.get_diagnostics().constraints[0];
    assert!(enforced(summary) && !summary.rows[0].binding);

    let error = fit(
        &spec(rated("independent", squared(), alike(1.0))),
        &table_of(&rows),
    )
    .expect_err("no fit parts a curve from itself");
    let message = error.to_string();
    assert!(message.contains("constraint 'alike'"), "{message}");
    assert!(message.contains("cannot all hold"), "{message}");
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
fn unresolved_distinct_pins_fail_the_solve_without_rejecting_the_constraints() {
    let (x, y, w) = dipping();
    let data = xyw(&x, &y, &w);
    let decimal: Vec<_> = y.iter().map(|value| value * 1e-4).collect();
    let decimal_data = xyw(&x, &decimal, &w);
    let pinned = |at: f64, targets: [f64; 2], others: Vec<Value>, data, tolerance| {
        let pin = |name: &str, at: f64, value: f64| {
            json!({
                "kind": "compare", "name": name,
                "high": row("ALL", json!([])), "low": constant(value),
                "grid": fixed(&[at]), "relation": "eq", "gap": 0.0
            })
        };
        let mut constraints = others;
        constraints.extend([pin("first", 4.0, targets[0]), pin("second", at, targets[1])]);
        let mut declared = pooled_under(squared(), json!(constraints));
        declared["control"]["feasibility_tolerance"] = json!(tolerance);
        fit(&spec(declared), data)
    };

    // A constant meets the equal targets, and a straight line meets both
    // distinct targets, even with the rising constraint.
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
    for (targets, others, data, tolerance) in [
        ([50.0, 50.0], vec![], &data, FEASIBILITY),
        ([50.0, 51.0], vec![rising], &data, FEASIBILITY),
        ([0.005, 0.005], vec![], &decimal_data, 1e-13),
    ] {
        let comparisons = others.len() + 2;
        let model = pinned(4.0000001, targets, others, data, tolerance)
            .expect("distinct pins are not contradictory");
        let diagnostics = model.get_diagnostics();
        assert_eq!(
            diagnostics.cohorts[0].outcome,
            Outcome::SolveFailed {
                failure: SolveFailure::Stopped
            }
        );
        assert_eq!(diagnostics.constraints.len(), comparisons);
        assert!(diagnostics.constraints.iter().all(|summary| {
            skipped(summary, SkipReason::CohortNotFitted) && summary.rows.is_empty()
        }));
    }

    let model = pinned(4.001, [50.0, 51.0], vec![], &data, FEASIBILITY).expect("a fit");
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
        ("same", constant(10.0), 10.0),
        // With unit weights the least-squares constant is the sample mean.
        ("consecutive", row("ALL", json!([])), 19.909943829964018),
    ];
    for step in [2.0, 0.5, 0.05, 0.01] {
        for (pairing, low, level) in &cases {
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
            assert_eq!(values.len(), 7);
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
    assert_eq!(summary.rows.len(), 2);
    for (row, x) in summary.rows.iter().zip([2., 8.]) {
        assert_eq!(row.high_x, x);
        assert!(row.binding);
        close(row.slack, 0., FEASIBILITY);
    }
    close(summary.max_violation.unwrap(), 0., FEASIBILITY);
    let at = model
        .predict(&table(vec![floats("x", &[2.0, 5.0, 8.0])]))
        .expect("predictions");
    assert!((at[0] - 12.0).abs() <= FEASIBILITY && (at[2] - 12.0).abs() <= FEASIBILITY);
    close(at[1], 8.947308304205665, FEASIBILITY);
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
    check_counts(&held, [7; 3]);
    assert!(
        curve
            .cohorts
            .iter()
            .all(|cohort| cohort.summary.binding_rows == Some(7))
    );
    // The spec the curve carries states the constraints it was fitted
    // under.
    assert_eq!(curve.spec, *held.get_spec());
    assert_eq!(curve.spec.constraints.len(), 1);
}

#[test]
fn the_diagnostic_table_views_agree_with_the_struct() {
    use finstack_quant_core::table::TableColumnData;

    // BB never saw EUR, so its comparison is skipped; BBB over A is enforced.
    let rows: Vec<Row> = rows()
        .into_iter()
        .filter(|row| !(row.0 == "BB" && row.4 == "EUR"))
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
    let diagnostics = fitted(rated("joint", squared(), euros), &rows)
        .get_diagnostics()
        .clone();

    let text = |table: &TableEnvelope, name: &str| -> Vec<Option<String>> {
        match &table.column(name).expect(name).data {
            TableColumnData::String(values) => values.iter().cloned().map(Some).collect(),
            TableColumnData::NullableString(values) => values.clone(),
            other => panic!("{name} is {other:?}"),
        }
    };
    let some = |values: &[&str]| -> Vec<Option<String>> {
        values
            .iter()
            .map(|value| Some((*value).to_owned()))
            .collect()
    };

    let cohorts = diagnostics.get_cohort_rows().expect("cohort rows");
    assert_eq!(cohorts.get_row_count(), diagnostics.cohorts.len());
    assert_eq!(text(&cohorts, "cohort"), some(&RATINGS));
    assert_eq!(text(&cohorts, "status"), some(&["converged"; 3]));
    assert_eq!(text(&cohorts, "check"), vec![None; 3]);
    let Some(TableColumnData::Int64(observations)) =
        cohorts.column("observations").map(|column| &column.data)
    else {
        panic!("observations");
    };
    let expected: Vec<i64> = diagnostics
        .cohorts
        .iter()
        .map(|c| c.observations as i64)
        .collect();
    assert_eq!(observations, &expected);
    // Fixed knots 1, 3, 6, 10 for every cohort.
    assert_eq!(text(&cohorts, "knots"), some(&["1, 3, 6, 10"; 3]));

    let comparisons = diagnostics.get_constraint_rows().expect("constraint rows");
    assert_eq!(
        text(&comparisons, "name"),
        some(&["bb_over_bbb_eur", "bbb_over_a_eur"])
    );
    assert_eq!(text(&comparisons, "high"), some(&["BB", "BBB"]));
    assert_eq!(text(&comparisons, "low"), some(&["BBB", "A"]));
    assert_eq!(text(&comparisons, "status"), some(&["skipped", "enforced"]));
    assert_eq!(
        text(&comparisons, "reason"),
        vec![Some("unseen_level".to_owned()), None]
    );
    let Some(TableColumnData::Int64(points)) =
        comparisons.column("grid_points").map(|column| &column.data)
    else {
        panic!("grid_points");
    };
    assert_eq!(points, &[0, diagnostics.constraints[1].rows.len() as i64]);

    let number = |table: &TableEnvelope, name: &str| -> Vec<f64> {
        match &table.column(name).expect(name).data {
            TableColumnData::Float64(values) => values.clone(),
            other => panic!("{name} is {other:?}"),
        }
    };
    let grid = diagnostics.get_constraint_grid_rows().expect("grid rows");
    let enforced_rows = &diagnostics.constraints[1].rows;
    assert_eq!(grid.get_row_count(), enforced_rows.len());
    assert_eq!(
        number(&grid, "slack"),
        enforced_rows.iter().map(|r| r.slack).collect::<Vec<_>>()
    );
    assert_eq!(
        number(&grid, "high_x"),
        enforced_rows.iter().map(|r| r.high_x).collect::<Vec<_>>()
    );
}

#[test]
fn stepped_grid_limit_counts_distinct_points_after_merging() {
    // CURVE-FIT-009 §4. A steady response keeps the order slack over the
    // whole span. Exactly 10,000 points fit if the interior knot merges.
    let data = xyw(&[0.0, 5000.0, 9999.0], &[5.0; 3], &[1.0; 3]);
    let ordered = |middle: f64| {
        let mut value = pooled(&[0.0, middle, 9999.0], 1.0);
        value["constraints"] = json!([compare(
            "floor",
            row("ALL", json!([])),
            constant(0.0),
            union(1.0)
        )]);
        fit(&spec(value), &data)
    };
    let at_limit = ordered(5000.001).expect("knot replaces a step");
    let diagnostics = at_limit.get_diagnostics();
    assert_eq!(diagnostics.constraints[0].rows.len(), 10_000);
    assert_eq!(diagnostics.constraints[0].rows[5000].high_x, 5000.001);
    let error = ordered(5000.5).expect_err("an additional knot would give 10,001 points");
    assert_eq!(error.kind(), ErrorKind::Validation);
    let message = error.to_string();
    assert!(message.contains("constraint 'floor'"), "{message}");
    assert!(message.contains("more than 10000 points"), "{message}");
}

#[test]
fn a_fine_step_at_large_offsets_keeps_every_distinct_coordinate() {
    // Binary64 spacing is 2 throughout this interval. The cap in §4
    // concerns the five representable points even for subnormal steps.
    let x = [1e16, 10_000_000_000_000_004.0, 10_000_000_000_000_008.0];
    let data = xyw(&x, &[5.0; 3], &[1.0; 3]);
    for step in [0.0005, 5e-324] {
        let mut value = pooled(&x, 1.0);
        value["constraints"] = json!([compare(
            "floor",
            row("ALL", json!([])),
            constant(0.0),
            union(step)
        )]);
        let model = fit(&spec(value), &data).expect("only five distinct grid coordinates");
        let rows = &model.get_diagnostics().constraints[0].rows;
        assert_eq!(
            rows.iter().map(|row| row.high_x).collect::<Vec<_>>(),
            [
                1e16,
                10_000_000_000_000_002.0,
                10_000_000_000_000_004.0,
                10_000_000_000_000_006.0,
                10_000_000_000_000_008.0
            ]
        );
    }
}
