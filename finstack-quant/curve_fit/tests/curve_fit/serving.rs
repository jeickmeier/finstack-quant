//! Serving a published curve: its nodes, its values, its check-grid
//! diagnostics and the errors of `value`.

use std::collections::BTreeMap;

use finstack_quant_core::ErrorKind;
use finstack_quant_core::dates::{Date, parse_iso_date};
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{CohortCurve, CurveQuery, FittedModel, PublishedCurve, fit};

use crate::common::{
    by_rating_with_levels, floats, pooled, pooled_with_levels, spec, spread, strings, table,
    x_only, xyw,
};

const KNOTS: [f64; 4] = [2.0, 4.0, 7.0, 9.0];
const LEVELS: [&str; 3] = ["EUR", "GBP", "USD"];
/// Size of the synthetic curve's values, for relative bounds.
const SCALE: f64 = 100.0;

fn as_of() -> Date {
    parse_iso_date("2026-12-12").expect("a date")
}

fn curve(x: f64) -> f64 {
    60.0 + 25.0 * x.ln_1p() + 3.0 * (0.9 * x).sin()
}

fn level_of(index: usize) -> &'static str {
    ["USD", "EUR", "USD", "GBP", "USD", "EUR"][index % 6]
}

fn offset(level: &str) -> f64 {
    match level {
        "EUR" => -6.0,
        "GBP" => 11.0,
        _ => 1.5,
    }
}

/// Training rows over `x`: the curve, a level offset and small noise.
fn rows(x: &[f64]) -> TableEnvelope {
    let levels: Vec<&str> = (0..x.len()).map(level_of).collect();
    let y: Vec<f64> = x
        .iter()
        .zip(&levels)
        .enumerate()
        .map(|(index, (x, level))| curve(*x) + offset(level) + (2.3 * index as f64).sin())
        .collect();
    let w: Vec<f64> = (0..x.len()).map(|index| 0.5 + (index % 3) as f64).collect();
    table(vec![
        floats("x", x),
        floats("y", &y),
        floats("w", &w),
        strings("level", &levels),
    ])
}

fn fitted(x: &[f64], unseen: &str) -> FittedModel {
    fit(
        &spec(pooled_with_levels(&KNOTS, 0.5, unseen, 0.5)),
        &rows(x),
    )
    .expect("fit")
}

fn query(cohort: &str, x: f64, levels: &[(&str, &str)]) -> CurveQuery {
    CurveQuery {
        cohort: cohort.to_string(),
        x,
        levels: levels
            .iter()
            .map(|(term, level)| ((*term).to_string(), (*level).to_string()))
            .collect(),
    }
}

/// The pooled cohort's curve.
fn only_curve(published: &PublishedCurve) -> &CohortCurve {
    published.cohorts[0].curve.as_ref().expect("a curve")
}

fn node_positions(published: &PublishedCurve) -> Vec<f64> {
    only_curve(published)
        .nodes
        .iter()
        .map(|node| node.x)
        .collect()
}

/// `count` evenly spaced points on `[low, high]`, ends included.
fn grid(low: f64, high: f64, count: usize) -> Vec<f64> {
    (0..count)
        .map(|index| low + (high - low) * index as f64 / (count - 1) as f64)
        .collect()
}

// Fixed values from an independent SciPy cardinal basis and full
// design solve with an explicit weighted-centering equation. Compare
// the prediction and published APIs separately at every point.
fn check_grid(model: &FittedModel, points: &[f64], levels: &[&str], case: &str, tolerance: f64) {
    let grids: BTreeMap<String, Vec<Vec<f64>>> =
        serde_json::from_str(include_str!("../data/checks/serving.json")).unwrap();
    let published = model.publish(as_of());
    assert!(grids[case].len() >= levels.len());
    for (level, expected) in levels.iter().zip(&grids[case]) {
        let data = table(vec![
            floats("x", points),
            strings("level", &vec![*level; points.len()]),
        ]);
        let predicted = model.predict(&data).expect("predict");
        assert_eq!(predicted.len(), points.len());
        assert_eq!(expected.len(), points.len());
        for ((x, y), reference) in points.iter().zip(predicted).zip(expected) {
            let served = published
                .value(&query("ALL", *x, &[("ccy", level)]))
                .expect("value");
            assert!(
                (served - reference).abs() < tolerance,
                "{case} {x} {level}: {served} vs {reference}"
            );
            assert!((y - reference).abs() < 1e-9);
        }
    }
}

#[test]
fn value_equals_predict_past_the_range_on_both_sides() {
    let x = spread(60, 1.0, 10.0);
    let model = fitted(&x, "zero");
    let low = x.iter().copied().fold(f64::INFINITY, f64::min);
    let high = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // The grid runs two units past each end of the data, and holds the ends.
    let mut points = grid(low - 2.0, high + 2.0, 121);
    points.extend([low, high]);
    // `JPY` was not seen in training and contributes zero under `zero`.
    check_grid(
        &model,
        &points,
        &["EUR", "GBP", "USD", "JPY"],
        "range",
        1e-9,
    );
}

#[test]
fn the_curve_is_served_flat_outside_the_supported_range() {
    let x = spread(60, 1.0, 10.0);
    let published = fitted(&x, "zero").publish(as_of());
    let curve = only_curve(&published);
    let at = |x: f64| published.value(&query("ALL", x, &[])).expect("value");
    assert_eq!(at(curve.x_min - 5.0), at(curve.x_min));
    assert_eq!(at(curve.x_max + 5.0), at(curve.x_max));
    assert!((at(curve.x_min + 0.25) - at(curve.x_min)).abs() > 1e-3);
}

#[test]
fn a_named_level_adds_its_effect_and_an_empty_query_reads_the_base_curve() {
    let x = spread(60, 1.0, 10.0);
    let published = fitted(&x, "zero").publish(as_of());
    let curve = only_curve(&published);
    assert_eq!(
        curve
            .effects
            .iter()
            .map(|effect| (effect.term.as_str(), effect.level.as_str()))
            .collect::<Vec<_>>(),
        LEVELS.map(|level| ("ccy", level)).to_vec()
    );
    let base = published.value(&query("ALL", 5.5, &[])).expect("base");
    assert!((base - 103.97415909007668).abs() < 1e-10);
    for (effect, (offset, value)) in curve.effects.iter().zip([
        (-4.537734796715873, 99.43642429336082),
        (11.083900381532306, 115.05805947160898),
        (2.8019975546882976, 106.77615664476498),
    ]) {
        let served = published
            .value(&query("ALL", 5.5, &[("ccy", &effect.level)]))
            .unwrap();
        assert!((served - value).abs() < 1e-10);
        assert!((effect.value - offset).abs() < 1e-10);
    }
    // Under the zero policy, an unseen level contributes no spread.
    assert_eq!(
        published
            .value(&query("ALL", 5.0, &[("ccy", "JPY")]))
            .expect("value"),
        published.value(&query("ALL", 5.0, &[])).expect("base")
    );
}

#[test]
fn range_ends_beyond_the_knots_become_the_outermost_nodes() {
    let x = spread(60, 1.0, 10.0);
    let model = fitted(&x, "zero");
    let published = model.publish(as_of());
    let curve = only_curve(&published);
    assert!(curve.x_min < KNOTS[0] && curve.x_max > KNOTS[3]);
    assert_eq!(
        node_positions(&published),
        vec![curve.x_min, 2.0, 4.0, 7.0, 9.0, curve.x_max]
    );
    let summary = &published.cohorts[0].summary;
    assert!(summary.tabulation_error.expect("converged") < 1e-11 * SCALE);
}

#[test]
fn range_ends_at_the_boundary_knots_add_no_node() {
    let mut x = spread(40, 2.0, 9.0);
    x.extend([2.0, 9.0]);
    let model = fitted(&x, "zero");
    let published = model.publish(as_of());
    let curve = only_curve(&published);
    assert_eq!((curve.x_min, curve.x_max), (2.0, 9.0));
    assert_eq!(node_positions(&published), KNOTS.to_vec());
    check_grid(&model, &grid(0.0, 11.0, 89), &LEVELS, "knots", 1e-9);
}

#[test]
fn knots_beyond_the_range_are_interpolation_nodes_only() {
    let x = spread(50, 3.0, 8.0);
    let model = fitted(&x, "zero");
    let published = model.publish(as_of());
    let curve = only_curve(&published);
    assert!(curve.x_min > KNOTS[0] && curve.x_max < KNOTS[3]);
    assert_eq!(
        node_positions(&published),
        vec![2.0, curve.x_min, 4.0, 7.0, curve.x_max, 9.0]
    );
    // The node at the knot 2 carries the spline's own value there, which the
    // curve never serves: below the range it is flat at the range end.
    let at = |x: f64| published.value(&query("ALL", x, &[])).expect("value");
    assert_eq!(at(2.0), at(curve.x_min));
    assert!((curve.nodes[0].value - at(2.0)).abs() > 1e-3);
    assert_eq!(at(9.0), at(curve.x_max));
    assert!((curve.nodes[5].value - at(9.0)).abs() > 1e-3);
    check_grid(&model, &grid(0.0, 11.0, 89), &LEVELS, "short", 1e-9);
}

/// A fit whose range starts at the first knot and ends `gap` beyond the
/// last one.
fn ending_past_the_last_knot(gap: f64) -> FittedModel {
    let mut x = spread(40, 2.0, 9.0);
    x.extend([2.0, 9.0 + gap]);
    fitted(&x, "zero")
}

#[test]
fn a_range_end_inside_the_merge_tolerance_of_a_knot_is_not_a_node() {
    // The node span is 7 and the tolerance is 1e-6 of it.
    let gap = 0.5e-6 * 7.0;
    let model = ending_past_the_last_knot(gap);
    let published = model.publish(as_of());
    let curve = only_curve(&published);
    assert_eq!(node_positions(&published), KNOTS.to_vec());
    // The exact end is kept as the range, and the curve is flat beyond it.
    assert_eq!(curve.x_max, 9.0 + gap);
    check_grid(&model, &grid(0.0, 11.0, 89), &LEVELS, "within", 1e-9);
}

#[test]
fn a_range_end_just_outside_the_merge_tolerance_is_a_node_and_costs_digits() {
    let gap = 2e-6 * 7.0;
    let model = ending_past_the_last_knot(gap);
    let published = model.publish(as_of());
    assert_eq!(
        node_positions(&published),
        vec![2.0, 4.0, 7.0, 9.0, 9.0 + gap]
    );
    // Two nodes this close put entries of order 1e6 into the node basis, so
    // the interpolation loses about six of its sixteen digits. The error is
    // near 1e-11 of the curve's size: far above rounding, and far below
    // anything a served value is read to. The reported tabulation error
    // says so, and `value` stays that close to `predict`.
    let reported = published.cohorts[0]
        .summary
        .tabulation_error
        .expect("converged");
    assert!(
        reported > 1e-13 * SCALE && reported < 1e-10 * SCALE,
        "{reported:e}"
    );
    check_grid(&model, &grid(0.0, 11.0, 89), &LEVELS, "outside", 1e-8);
}

// Sweep both sides of the documented one-part-per-million node
// merge threshold. Keep the output untouched even when the end is merged.
// The closest distinct nodes lose digits to interpolation conditioning.
#[test]
fn publication_obeys_the_merge_boundary_over_twelve_decades() {
    for (gap, nodes, case, tolerance) in [
        (
            0.7000000000000001,
            &[2.0, 4.0, 7.0, 9.0, 9.7][..],
            "gap_1",
            1e-9,
        ),
        (0.07, &[2.0, 4.0, 7.0, 9.0, 9.07][..], "gap_2", 1e-9),
        (0.007, &[2.0, 4.0, 7.0, 9.0, 9.007][..], "gap_3", 1e-9),
        (0.0007, &[2.0, 4.0, 7.0, 9.0, 9.0007][..], "gap_4", 1e-9),
        (
            7.000000000000001e-05,
            &[2.0, 4.0, 7.0, 9.0, 9.00007][..],
            "gap_5",
            1e-8,
        ),
        (7e-06, &[2.0, 4.0, 7.0, 9.0][..], "gap_6", 1e-9),
        (7e-07, &[2.0, 4.0, 7.0, 9.0][..], "gap_7", 1e-9),
        (7e-08, &[2.0, 4.0, 7.0, 9.0][..], "gap_8", 1e-9),
        (
            7.000000000000001e-09,
            &[2.0, 4.0, 7.0, 9.0][..],
            "gap_9",
            1e-9,
        ),
        (
            7.000000000000001e-10,
            &[2.0, 4.0, 7.0, 9.0][..],
            "gap_10",
            1e-9,
        ),
        (
            6.999999999999999e-11,
            &[2.0, 4.0, 7.0, 9.0][..],
            "gap_11",
            1e-9,
        ),
        (7e-12, &[2.0, 4.0, 7.0, 9.0][..], "gap_12", 1e-9),
    ] {
        let model = ending_past_the_last_knot(gap);
        assert_eq!(node_positions(&model.publish(as_of())), nodes);
        check_grid(&model, &grid(0., 11., 89), &LEVELS, case, tolerance);
    }
}
#[test]
fn the_check_grid_reports_the_smallest_served_value() {
    // A response that crosses zero: the smallest value flags it.
    let x = spread(50, 1.0, 10.0);
    let y: Vec<f64> = x.iter().map(|x| 4.0 - (x - 6.0).powi(2)).collect();
    let model = fit(
        &spec(pooled(&KNOTS, 0.01)),
        &xyw(&x, &y, &vec![1.0; x.len()]),
    )
    .expect("fit");
    let published = model.publish(as_of());
    let summary = &published.cohorts[0].summary;
    let reported = summary.min_curve_value.expect("converged");
    assert!(reported < 0.0, "{reported}");

    // Independent minimum on the published eight-way grid at the left endpoint.
    assert!((reported - (-18.62042082648698)).abs() < 1e-10);
    assert!(
        (published
            .value(&query("ALL", 1.1184005575000064, &[]))
            .unwrap()
            - (-18.62042082648698))
            .abs()
            < 1e-10
    );
    assert!(summary.tabulation_error.expect("converged") < 1e-11 * SCALE);
    assert_eq!(model.get_diagnostics().cohorts[0], *summary);
}

#[test]
fn a_cohort_that_did_not_converge_has_no_check_grid_numbers() {
    let ratings = ["A", "B"];
    let x = spread(30, 1.0, 10.0);
    let data = {
        let (mut columns, _) = rows(&x).into_parts();
        columns.push(strings("rating", &vec!["A"; x.len()]));
        table(columns)
    };
    let model = fit(
        &spec(by_rating_with_levels(&ratings, &KNOTS, "zero")),
        &data,
    )
    .expect("fit");
    let summary = &model.get_diagnostics().cohorts[1];
    assert_eq!(summary.min_curve_value, None);
    assert_eq!(summary.tabulation_error, None);
}

#[test]
fn value_reports_what_the_curve_does_not_hold_as_not_found() {
    let x = spread(60, 1.0, 10.0);
    let published = fitted(&x, "error").publish(as_of());
    let cases = [
        ("a cohort", query("OTHER", 5.0, &[]), "cohort 'OTHER'"),
        (
            "a term",
            query("ALL", 5.0, &[("sector", "TECH")]),
            "categorical term 'sector'",
        ),
        (
            "the spline's own name",
            query("ALL", 5.0, &[("base", "x")]),
            "categorical term 'base'",
        ),
        (
            "an unseen level under the error policy",
            query("ALL", 5.0, &[("ccy", "JPY")]),
            "level 'JPY' of term 'ccy' in cohort 'ALL'",
        ),
    ];
    for (what, query, named) in cases {
        let error = published.value(&query).expect_err(what);
        assert_eq!(error.kind(), ErrorKind::NotFound, "{what}: {error}");
        assert!(error.to_string().contains(named), "{what}: {error}");
    }
}

#[test]
fn value_rejects_an_unpublished_cohort_and_a_non_finite_x() {
    let ratings = ["A", "B", "C"];
    let x = spread(30, 1.0, 10.0);
    // `A` has the rows, `B` has none and `C` has two rows at one `x`.
    let (mut columns, _) = rows(&[x.clone(), vec![5.0, 5.0]].concat()).into_parts();
    let mut rating = vec!["A"; x.len()];
    rating.extend(["C", "C"]);
    columns.push(strings("rating", &rating));
    let data = table(columns);
    let model = fit(
        &spec(by_rating_with_levels(&ratings, &KNOTS, "zero")),
        &data,
    )
    .expect("fit");
    let published = model.publish(as_of());

    for (cohort, outcome) in [("B", "no_data"), ("C", "unidentified")] {
        let error = published
            .value(&query(cohort, 5.0, &[]))
            .expect_err("unpublished");
        assert_eq!(error.kind(), ErrorKind::Validation, "{error}");
        let message = error.to_string();
        assert!(
            message.contains(&format!("'{cohort}'")) && message.contains(outcome),
            "{message}"
        );
    }
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let error = published
            .value(&query("A", x, &[]))
            .expect_err("a non-finite x");
        assert_eq!(error.kind(), ErrorKind::Validation, "{error}");
    }
    // Predicting a non-finite `x` is rejected in the same kind.
    let error = model
        .predict(&table(vec![
            floats("x", &[f64::NAN]),
            strings("level", &["USD"]),
            strings("rating", &["A"]),
        ]))
        .expect_err("a non-finite x");
    assert_eq!(error.kind(), ErrorKind::Validation, "{error}");
}

#[test]
fn a_query_is_plain_data_with_an_ordered_level_map() {
    let query = CurveQuery {
        cohort: "A".to_string(),
        x: 4.0,
        levels: BTreeMap::from([
            ("sector".to_string(), "TECH".to_string()),
            ("ccy".to_string(), "EUR".to_string()),
        ]),
    };
    let text = serde_json::to_string(&query).expect("serialize");
    assert_eq!(
        text,
        r#"{"cohort":"A","x":4.0,"levels":{"ccy":"EUR","sector":"TECH"}}"#
    );
    assert_eq!(
        serde_json::from_str::<CurveQuery>(&text).expect("parse"),
        query
    );
    assert!(
        serde_json::from_str::<CurveQuery>(r#"{"cohort":"A","x":4.0,"levels":{},"y":1}"#).is_err()
    );
}

#[test]
fn a_spline_only_fit_publishes_no_effects() {
    let x = spread(30, 1.0, 10.0);
    let y: Vec<f64> = x.iter().map(|x| curve(*x)).collect();
    let model = fit(
        &spec(pooled(&KNOTS, 0.5)),
        &xyw(&x, &y, &vec![1.0; x.len()]),
    )
    .expect("fit");
    let published = model.publish(as_of());
    assert!(only_curve(&published).effects.is_empty());
    let points = grid(0.0, 11.0, 45);
    let predicted = model.predict(&x_only(&points)).expect("predict");
    let expected = [
        86.46669978934119,
        86.46669978934119,
        86.46669978934119,
        86.46669978934119,
        86.46669978934119,
        86.46669978934119,
        87.34689148211983,
        88.50489633929828,
        89.66290119647675,
        90.8206686776696,
        91.97701190294882,
        93.13050661640071,
        94.27972856211166,
        95.42325348416803,
        96.55965712665613,
        97.68751523366234,
        98.80540354927302,
        99.91229417658217,
        101.00874465471436,
        102.0957088818019,
        103.17414075597705,
        104.24499417537211,
        105.30922303811931,
        106.3677812423509,
        107.42162268619924,
        108.4717012677965,
        109.51897088527501,
        110.56438543676693,
        111.60889882040475,
        112.65330485275103,
        113.6977570240906,
        114.7422487431387,
        115.78677341861058,
        116.83132445922143,
        117.8758952736866,
        118.92047927072122,
        119.96506985904063,
        121.00966154590746,
        122.05425323277433,
        123.09884491964121,
        123.34296129097648,
        123.34296129097648,
        123.34296129097648,
        123.34296129097648,
        123.34296129097648,
    ];
    assert_eq!(predicted.len(), expected.len());
    for ((x, prediction), reference) in points.iter().zip(predicted).zip(expected) {
        let actual = published.value(&query("ALL", *x, &[])).unwrap();
        assert!((actual - reference).abs() < 1e-9);
        assert!((prediction - reference).abs() < 1e-9);
    }
}
