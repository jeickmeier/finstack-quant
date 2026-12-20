//! Cost of `fit`, `predict` and `PublishedCurve::value` in
//! `finstack-quant-curve_fit`.
//!
//! Three sweeps, one headline case and one joint group for the fit, and two
//! groups for serving. The sweeps hold everything fixed but one size, so a
//! super-linear term shows as rising ns-per-element; the headline case is
//! the serial 20-cohort fit that decides whether parallel cohort fitting is
//! worth proposing. The joint group fits the same rows as one dense system
//! of `8 * cohorts + 3` coefficients, against the independent fits, which
//! is what decides whether a joint fit needs a sparse factorization. The
//! constrained group holds those joint fits to an order across their
//! cohorts, which adds one constrained solve under squared loss and one per
//! reweighting under the Huber loss. The
//! serving groups time one `value` call, which rebuilds the
//! node basis every time, against the node count and against a 20-cohort
//! curve with a level to look up. Before timing, the run prints the
//! number of reweighted solves small Huber cohorts need, which is what the
//! iteration budget of the crate README's example is set from, and what
//! the constrained fits come to: their rows, how many bind and how many
//! solves they take. Pass `--filter report` to print those tables alone.
//!
//! ```sh
//! mise run rust-bench-crate -- finstack-quant-curve_fit curve_fit_fit
//! ```

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group};
use std::collections::BTreeMap;

use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_curve_fit::{
    ConstraintOutcome, CurveQuery, FittedModel, ModelSpec, Outcome, fit,
};
use indexmap::IndexMap;
use serde_json::{Value, json};

const CURRENCIES: [&str; 4] = ["USD", "EUR", "GBP", "JPY"];

/// `count` points over `[low, high]` by the golden-ratio sequence: distinct,
/// unevenly spaced and reproducible without a random generator.
fn spread(count: usize, low: f64, high: f64) -> Vec<f64> {
    (1..=count)
        .map(|index| low + (high - low) * ((index as f64 * 0.618_033_988_75) % 1.0))
        .collect()
}

/// `count` knots evenly spaced over `[1, 20]`.
fn knots(count: usize) -> Vec<f64> {
    (0..count)
        .map(|index| 1.0 + 19.0 * index as f64 / (count - 1) as f64)
        .collect()
}

/// A smooth curve plus bounded, reproducible noise; every `outlier_every`th
/// row is moved far off the curve (zero for none).
fn response(x: &[f64], outlier_every: usize) -> Vec<f64> {
    x.iter()
        .enumerate()
        .map(|(index, x)| {
            let noise = 4.0 * (index as f64 * 12.9898).sin();
            let outlier = if outlier_every > 0 && index % outlier_every == outlier_every - 1 {
                150.0
            } else {
                0.0
            };
            40.0 + 60.0 * (1.0 - (-x / 6.0).exp()) + noise + outlier
        })
        .collect()
}

fn floats(name: &str, values: Vec<f64>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Float64(values))
}

fn strings(name: &str, values: Vec<String>) -> TableColumn {
    TableColumn::new(name, TableColumnData::String(values))
}

fn table(columns: Vec<TableColumn>) -> TableEnvelope {
    TableEnvelope::new(columns, IndexMap::new()).expect("a consistent table")
}

fn spec(value: Value) -> ModelSpec {
    let spec: ModelSpec = serde_json::from_value(value).expect("the wire shape of a spec");
    spec.validate().expect("a valid spec");
    spec
}

fn loss(huber: bool) -> Value {
    if huber {
        json!({ "kind": "huber", "multiple": 1.345, "floor": 0.5, "burn_in": 5 })
    } else {
        json!({ "kind": "squared" })
    }
}

/// The iteration budget of the timed fits: the crate README's example.
const BUDGET: u32 = 400;

/// A pooled spec with one spline on `knot_count` knots, under squared loss.
fn pooled(knot_count: usize) -> ModelSpec {
    pooled_with(knot_count, json!({ "kind": "squared" }), 1e-8, BUDGET)
}

/// A pooled spec with one spline on `knot_count` knots.
fn pooled_with(knot_count: usize, loss: Value, tolerance: f64, max_iterations: u32) -> ModelSpec {
    spec(json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": "pooled", "label": "ALL" },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "effective_sample_size", "column": "w" },
        "terms": [{
            "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
            "knots": { "kind": "fixed", "values": knots(knot_count) },
            "scope": "per_cohort",
            "penalties": [{ "kind": "curvature", "weight": "lambda" }]
        }],
        "loss": loss,
        "search": { "kind": "fixed", "values": { "lambda": { "scalar": 2.0 } } },
        "control": {
            "tolerance": tolerance, "max_iterations": max_iterations, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": []
    }))
}

/// Rows for [`pooled`]: `x` over the knot range, weights cycling over 1 to 3.
fn pooled_rows(rows: usize, outlier_every: usize) -> TableEnvelope {
    let x = spread(rows, 1.0, 20.0);
    let y = response(&x, outlier_every);
    let w = (0..rows).map(|index| 1.0 + (index % 3) as f64).collect();
    table(vec![floats("x", x), floats("y", y), floats("w", w)])
}

fn cohort_labels(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("C{index:02}")).collect()
}

/// One independent fit per cohort: an eight-knot spline plus a currency
/// effect with four levels, eleven coefficients a cohort.
fn by_cohort(cohorts: usize, huber: bool) -> ModelSpec {
    by_cohort_in("independent", "per_cohort", cohorts, huber)
}

/// [`by_cohort`] under the cohort mode `mode`, with the currency effect of
/// scope `currency_scope`.
fn by_cohort_in(mode: &str, currency_scope: &str, cohorts: usize, huber: bool) -> ModelSpec {
    spec(by_cohort_value(mode, currency_scope, cohorts, huber))
}

/// The joint fit of [`bench_joint`] with its cohorts held in order: each
/// cohort's curve, at its own average currency mix, at or above the curve of
/// the cohort before it, at every knot and every whole `x` of the range.
/// The cohorts are drawn from one curve, so the order is not in the data and
/// rows bind along the whole range.
fn ordered(cohorts: usize, huber: bool) -> ModelSpec {
    let mut value = by_cohort_value("joint", "shared", cohorts, huber);
    value["constraints"] = json!([{
        "kind": "ordered_ladder", "name": "cohort_order",
        "across": cohort_labels(cohorts), "within": null,
        "others": [{ "kind": "average", "term": "currency" }],
        "grid": {
            "column": "x",
            "points": { "kind": "stepped", "over": "union", "step": 1.0 },
            "pairing": "same"
        },
        "gap": 0.0
    }]);
    spec(value)
}

fn by_cohort_value(mode: &str, currency_scope: &str, cohorts: usize, huber: bool) -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": mode, "column": "cohort", "levels": cohort_labels(cohorts) },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "effective_sample_size", "column": "w" },
        "terms": [
            {
                "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                "knots": { "kind": "fixed", "values": knots(8) },
                "scope": "per_cohort",
                "penalties": [{ "kind": "curvature", "weight": "lambda" }]
            },
            {
                "kind": "categorical", "name": "currency", "column": "currency",
                "unseen": "zero",
                "scope": currency_scope,
                "penalties": [{ "kind": "ridge", "weight": "ridge" }]
            }
        ],
        "loss": loss(huber),
        "search": { "kind": "fixed", "values": {
            "lambda": { "scalar": 2.0 }, "ridge": { "scalar": 1.0 }
        } },
        "control": {
            "tolerance": 1e-8, "max_iterations": BUDGET, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": []
    })
}

/// Rows for [`by_cohort`], `rows_each` per cohort, interleaved so that the
/// fit has to gather each cohort's rows from across the table.
fn cohort_rows(cohorts: usize, rows_each: usize) -> TableEnvelope {
    let rows = cohorts * rows_each;
    let x = spread(rows, 1.0, 20.0);
    let y = response(&x, 25);
    let labels = cohort_labels(cohorts);
    table(vec![
        strings(
            "cohort",
            (0..rows).map(|row| labels[row % cohorts].clone()).collect(),
        ),
        strings(
            "currency",
            (0..rows)
                .map(|row| CURRENCIES[(row / cohorts) % CURRENCIES.len()].to_string())
                .collect(),
        ),
        floats("w", (0..rows).map(|row| 1.0 + (row % 3) as f64).collect()),
        floats("x", x),
        floats("y", y),
    ])
}

// Independent SciPy natural splines and NumPy penalized normal equations
// with Kish weights, full currency ridge and the five-step burn-in MAD.
// Ordered solutions use nonnegative least squares on the dual problem.
// The Huber stopping criterion is relative at 1e-8 on ~100 bp coefficients.
// Allow 20 micro-bp for the remaining steps to the independent fixed point.
#[derive(serde::Deserialize)]
struct Reference {
    first: f64,
    last: f64,
    base: f64,
    jpy: Option<f64>,
    cohorts: usize,
    order: Option<Order>,
}
#[derive(serde::Deserialize)]
struct Order {
    slacks: Vec<Vec<f64>>,
    first_binding: bool,
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 2e-5, "{actual} vs {expected}");
}
fn checked_fit(spec: &ModelSpec, data: &TableEnvelope, case: &str) -> FittedModel {
    let references: BTreeMap<String, Reference> =
        serde_json::from_str(include_str!("data/fit.json")).unwrap();
    let r = &references[case];
    let model = fit(spec, data).expect("fit");
    let diagnostics = model.get_diagnostics();
    assert_eq!(diagnostics.cohorts.len(), r.cohorts, "{case}");
    for cohort in &diagnostics.cohorts {
        assert_eq!(
            cohort.outcome,
            Outcome::Converged {},
            "{case} {}",
            cohort.cohort
        );
    }
    let values = model.predict(data).expect("fit predictions");
    close(values[0], r.first);
    close(*values.last().unwrap(), r.last);
    if case.starts_with("ordered_") {
        let order = r.order.as_ref().expect("ordered fixture");
        assert_eq!(order.slacks.len(), r.cohorts - 1);
        assert_eq!(diagnostics.constraints.len(), order.slacks.len());
        for (summary, expected) in diagnostics.constraints.iter().zip(&order.slacks) {
            assert_eq!(summary.outcome, ConstraintOutcome::Enforced {});
            assert_eq!(summary.rows.len(), expected.len());
            for (row, slack) in summary.rows.iter().zip(expected) {
                assert!(row.slack >= -1e-9);
                close(row.slack, *slack);
            }
        }
        // Binding classifies the computed slack at 1e-9 bp. In a large
        // rank-deficient system a feasible numerical solution can sit
        // slightly inside an ideal active bound. Compare the first grid
        // point's flag and every continuous slack to the independent QP.
        assert_eq!(
            diagnostics.constraints[0].rows[0].binding,
            order.first_binding
        );
    } else {
        assert!(r.order.is_none());
        assert!(diagnostics.constraints.is_empty());
    }
    let curve = model.publish(parse_iso_date("2026-12-12").unwrap());
    let mut query = CurveQuery {
        cohort: if r.cohorts == 1 {
            "ALL".into()
        } else {
            format!("C{:02}", r.cohorts - 1)
        },
        x: 7.3,
        levels: BTreeMap::new(),
    };
    close(curve.value(&query).expect("base"), r.base);
    if r.cohorts > 1 {
        let jpy = r.jpy.expect("cohort fixture includes currency");
        query
            .levels
            .insert("currency".to_string(), "JPY".to_string());
        close(curve.value(&query).expect("JPY"), jpy);
    } else {
        assert!(r.jpy.is_none());
    }
    model
}

fn bench_coefficients(c: &mut Criterion) {
    let mut group = c.benchmark_group("fit_coefficients");
    let data = pooled_rows(2_000, 0);
    for knot_count in [4_usize, 8, 16, 32, 64] {
        let spec = pooled(knot_count);
        checked_fit(&spec, &data, &format!("knots_{knot_count}"));
        group.bench_with_input(BenchmarkId::from_parameter(knot_count), &spec, |b, spec| {
            b.iter(|| black_box(fit(spec, &data).expect("fit")));
        });
    }
    group.finish();
}

fn bench_rows(c: &mut Criterion) {
    for (name, huber) in [("fit_rows_squared", false), ("fit_rows_huber", true)] {
        let mut group = c.benchmark_group(name);
        let spec = pooled_with(8, loss(huber), 1e-8, BUDGET);
        for rows in [250_usize, 1_000, 4_000, 16_000] {
            let data = pooled_rows(rows, if huber { 25 } else { 0 });
            checked_fit(&spec, &data, &format!("{name}_{rows}"));
            group.throughput(Throughput::Elements(rows as u64));
            group.bench_with_input(BenchmarkId::from_parameter(rows), &data, |b, data| {
                b.iter(|| black_box(fit(&spec, data).expect("fit")));
            });
        }
        group.finish();
    }
}

fn bench_cohorts(c: &mut Criterion) {
    let mut group = c.benchmark_group("fit_20_cohorts");
    let data = cohort_rows(20, 500);
    for (name, huber) in [("squared", false), ("huber", true)] {
        let spec = by_cohort(20, huber);
        checked_fit(&spec, &data, &format!("independent_{name}_20"));
        group.bench_function(name, |b| {
            b.iter(|| black_box(fit(&spec, &data).expect("fit")));
        });
    }
    group.finish();
}

/// A joint fit with one currency effect shared by every cohort, against
/// the independent fits of the same rows, by cohort count: one dense system
/// of `8 * cohorts + 3` coefficients against `cohorts` systems of eleven.
fn bench_joint(c: &mut Criterion) {
    let mut group = c.benchmark_group("fit_joint_cohorts");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(20);
    }
    for cohorts in [5_usize, 20, 40] {
        let data = cohort_rows(cohorts, 500);
        let cases = [
            ("independent_squared", "independent", "per_cohort", false),
            ("joint_squared", "joint", "shared", false),
            ("independent_huber", "independent", "per_cohort", true),
            ("joint_huber", "joint", "shared", true),
        ];
        for (name, mode, scope, huber) in cases {
            let spec = by_cohort_in(mode, scope, cohorts, huber);
            checked_fit(&spec, &data, &format!("{name}_{cohorts}"));
            group.bench_with_input(BenchmarkId::new(name, cohorts), &data, |b, data| {
                b.iter(|| black_box(fit(&spec, data).expect("fit")));
            });
        }
    }
    group.finish();
}

/// The joint fits of [`bench_joint`] held to an order across their cohorts.
fn bench_constrained(c: &mut Criterion) {
    let mut group = c.benchmark_group("fit_constrained_cohorts");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }
    for cohorts in [5_usize, 20] {
        let data = cohort_rows(cohorts, 500);
        for (name, huber) in [("ordered_squared", false), ("ordered_huber", true)] {
            let spec = ordered(cohorts, huber);
            checked_fit(&spec, &data, &format!("{name}_{cohorts}"));
            group.bench_with_input(BenchmarkId::new(name, cohorts), &data, |b, data| {
                b.iter(|| black_box(fit(&spec, data).expect("fit")));
            });
        }
    }
    group.finish();
}

fn bench_predict(c: &mut Criterion) {
    let mut group = c.benchmark_group("predict_rows");
    let model = checked_fit(
        &by_cohort(20, false),
        &cohort_rows(20, 500),
        "independent_squared_20",
    );
    for rows_each in [50_usize, 500, 5_000] {
        let data = cohort_rows(20, rows_each);
        let values = model.predict(&data).expect("preflight");
        assert_eq!(values.len(), 20 * rows_each);
        // Each requested table begins with the same C00 USD query.
        close(values[0], 92.6533406160606);
        group.throughput(Throughput::Elements((20 * rows_each) as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(20 * rows_each),
            &data,
            |b, data| {
                b.iter(|| black_box(model.predict(data).expect("predict")));
            },
        );
    }
    group.finish();
}

/// One `value` call against the node count, on a pooled curve whose range
/// ends lie on its boundary knots' side, so the nodes are the knots plus the
/// two range ends.
fn bench_value_nodes(c: &mut Criterion) {
    let mut group = c.benchmark_group("value_nodes");
    let as_of = parse_iso_date("2026-12-12").expect("a date");
    let data = pooled_rows(2_000, 0);
    let query = CurveQuery {
        cohort: "ALL".to_string(),
        x: 7.3,
        levels: BTreeMap::new(),
    };
    for knot_count in [4_usize, 8, 16, 32, 64] {
        let published =
            checked_fit(&pooled(knot_count), &data, &format!("knots_{knot_count}")).publish(as_of);
        let nodes = published.cohorts[0]
            .curve
            .as_ref()
            .expect("a curve")
            .nodes
            .len();
        group.bench_with_input(
            BenchmarkId::from_parameter(nodes),
            &published,
            |b, curve| {
                b.iter(|| black_box(curve.value(black_box(&query)).expect("value")));
            },
        );
    }
    group.finish();
}

/// One `value` call on the 20-cohort curve: the last cohort, so the cohort
/// search walks the whole list, with and without a level to add.
fn bench_value_cohorts(c: &mut Criterion) {
    let mut group = c.benchmark_group("value_20_cohorts");
    let as_of = parse_iso_date("2026-12-12").expect("a date");
    let published = checked_fit(
        &by_cohort(20, false),
        &cohort_rows(20, 500),
        "independent_squared_20",
    )
    .publish(as_of);
    let base = CurveQuery {
        cohort: "C19".to_string(),
        x: 7.3,
        levels: BTreeMap::new(),
    };
    let with_level = CurveQuery {
        levels: BTreeMap::from([("currency".to_string(), "JPY".to_string())]),
        ..base.clone()
    };
    for (name, query) in [("base", &base), ("with_level", &with_level)] {
        group.bench_function(name, |b| {
            b.iter(|| black_box(published.value(black_box(query)).expect("value")));
        });
    }
    group.finish();
}

/// The budget of the reported fits: large enough that the count printed is
/// the count the cohort needs, not the budget.
const REPORT_BUDGET: u32 = 100_000;

/// Reweighted solves a pooled Huber fit of `rows` rows takes to `tolerance`.
fn iterations(rows: usize, knot_count: usize, outlier_every: usize, tolerance: f64) -> u32 {
    let spec = pooled_with(knot_count, loss(true), tolerance, REPORT_BUDGET);
    let model = fit(&spec, &pooled_rows(rows, outlier_every)).expect("fit");
    let cohort = &model.get_diagnostics().cohorts[0];
    assert_eq!(cohort.outcome, Outcome::Converged {});
    // The five-step weighted MAD is unchanged by the stopping tolerance.
    let scales: BTreeMap<String, f64> =
        serde_json::from_str(include_str!("data/scale.json")).unwrap();
    let key = format!("{rows}_{knot_count}_{outlier_every}");
    close(cohort.scale.unwrap(), scales[&key]);
    cohort.iterations
}

/// Print how many reweighted solves small Huber cohorts take.
///
/// Each case is a pooled Huber fit of few rows under the loss settings of the
/// crate README's example (multiple 1.345, burn-in 5, tolerance 1e-8), clean
/// and with one row in seven or one row in four moved 150 off the curve.
/// The crate README's example budget must be at least twice the largest
/// count printed.
fn report_iterations() {
    println!("report: reweighted solves of small Huber cohorts (burn_in 5, tolerance 1e-8)");
    println!(
        "report: {:>5} {:>6} {:>9} {:>11}",
        "rows", "knots", "outliers", "iterations"
    );
    let mut largest = (0, 0, 0, 0);
    for rows in [8_usize, 12, 20, 40, 80] {
        for knot_count in [4_usize, 8] {
            for outlier_every in [0_usize, 7, 4] {
                let count = iterations(rows, knot_count, outlier_every, 1e-8);
                if count > largest.0 {
                    largest = (count, rows, knot_count, outlier_every);
                }
                println!(
                    "report: {rows:>5} {knot_count:>6} {:>9} {count:>11}",
                    if outlier_every == 0 {
                        0
                    } else {
                        rows / outlier_every
                    },
                );
            }
        }
    }
    let (count, rows, knot_count, outlier_every) = largest;
    println!("report: largest {count}; twice that is {}", 2 * count);
    println!("report: the slowest case ({rows} rows, {knot_count} knots) by tolerance");
    for tolerance in [1e-4, 1e-6, 1e-8, 1e-10, 1e-12] {
        println!(
            "report: {tolerance:>8.0e} {:>6}",
            iterations(rows, knot_count, outlier_every, tolerance)
        );
    }
}

/// Print what the constrained fits of [`bench_constrained`] come to.
fn report_constrained() {
    println!("report: joint fits held to an order across their cohorts (tolerance 1e-8)");
    println!(
        "report: {:>7} {:>8} {:>6} {:>8} {:>11} {:>16}",
        "cohorts", "loss", "rows", "binding", "iterations", "free iterations"
    );
    for cohorts in [5_usize, 20] {
        let data = cohort_rows(cohorts, 500);
        for huber in [false, true] {
            let loss = if huber { "huber" } else { "squared" };
            let free = checked_fit(
                &by_cohort_in("joint", "shared", cohorts, huber),
                &data,
                &format!("joint_{loss}_{cohorts}"),
            );
            let held = checked_fit(
                &ordered(cohorts, huber),
                &data,
                &format!("ordered_{loss}_{cohorts}"),
            );
            let diagnostics = held.get_diagnostics();
            let summary = &diagnostics.cohorts[0];
            let rows: usize = diagnostics
                .constraints
                .iter()
                .map(|constraint| constraint.rows.len())
                .sum();
            println!(
                "report: {cohorts:>7} {:>8} {rows:>6} {:>8} {:>11} {:>16}",
                if huber { "huber" } else { "squared" },
                summary.binding_rows.expect("a converged fit"),
                summary.iterations,
                free.get_diagnostics().cohorts[0].iterations,
            );
        }
    }
}

// Hold the knots, rows, clipping and stopping criteria fixed. Both independent
// scale controls come from the same five-step reference as report_iterations.
fn bench_conditioning(c: &mut Criterion) {
    let mut group = c.benchmark_group("fit_huber_conditioning");
    let spec = pooled_with(8, loss(true), 1e-8, REPORT_BUDGET);
    for (name, outlier_every) in [("clean", 0), ("outliers", 4)] {
        let data = pooled_rows(40, outlier_every);
        iterations(40, 8, outlier_every, 1e-8);
        group.bench_function(name, |b| {
            b.iter(|| fit(black_box(&spec), black_box(&data)).expect("pooled Huber fit"))
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_conditioning,
    bench_coefficients,
    bench_rows,
    bench_cohorts,
    bench_joint,
    bench_constrained,
    bench_predict,
    bench_value_nodes,
    bench_value_cohorts
);

fn main() {
    report_iterations();
    report_constrained();
    benches();
    Criterion::default().configure_from_args().final_summary();
}
