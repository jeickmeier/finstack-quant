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

#![allow(clippy::expect_used)]

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group};
use std::collections::BTreeMap;

use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{
    ConstraintOutcome, CurveQuery, FittedModel, ModelSpec, Outcome, fit,
};

#[path = "support/fixtures.rs"]
mod fixtures;

use fixtures::{
    BUDGET, by_cohort, by_cohort_in, cohort_rows, loss, ordered, pooled, pooled_rows, pooled_with,
};

/// Fit `spec` to `data` and check that the fit is the workload it stands for:
/// every cohort converged and every constraint held.
fn converged(spec: &ModelSpec, data: &TableEnvelope) -> FittedModel {
    let model = fit(spec, data).expect("fit");
    let diagnostics = model.get_diagnostics();
    for cohort in &diagnostics.cohorts {
        assert_eq!(cohort.outcome, Outcome::Converged {}, "{}", cohort.cohort);
    }
    for constraint in &diagnostics.constraints {
        assert_eq!(constraint.outcome, ConstraintOutcome::Enforced {});
    }
    model
}

fn bench_coefficients(c: &mut Criterion) {
    let mut group = c.benchmark_group("fit_coefficients");
    let data = pooled_rows(2_000, 0);
    for knot_count in [4_usize, 8, 16, 32, 64] {
        let spec = pooled(knot_count);
        converged(&spec, &data);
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
            converged(&spec, &data);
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
        converged(&spec, &data);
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
            converged(&spec, &data);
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
            converged(&spec, &data);
            group.bench_with_input(BenchmarkId::new(name, cohorts), &data, |b, data| {
                b.iter(|| black_box(fit(&spec, data).expect("fit")));
            });
        }
    }
    group.finish();
}

fn bench_predict(c: &mut Criterion) {
    let mut group = c.benchmark_group("predict_rows");
    let model = converged(&by_cohort(20, false), &cohort_rows(20, 500));
    for rows_each in [50_usize, 500, 5_000] {
        let data = cohort_rows(20, rows_each);
        let values = model.predict(&data).expect("preflight");
        assert_eq!(values.len(), 20 * rows_each);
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
        let published = converged(&pooled(knot_count), &data).publish(as_of);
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
    let published = converged(&by_cohort(20, false), &cohort_rows(20, 500)).publish(as_of);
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
    let model = converged(&spec, &pooled_rows(rows, outlier_every));
    model.get_diagnostics().cohorts[0].iterations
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
                    rows.checked_div(outlier_every).unwrap_or(0),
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
            let free = converged(&by_cohort_in("joint", "shared", cohorts, huber), &data);
            let held = converged(&ordered(cohorts, huber), &data);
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

/// The same small pooled Huber fit on clean rows and with one row in four
/// moved off the curve, so that only the number of reweighted solves differs.
fn bench_conditioning(c: &mut Criterion) {
    let mut group = c.benchmark_group("fit_huber_conditioning");
    let spec = pooled_with(8, loss(true), 1e-8, REPORT_BUDGET);
    for (name, outlier_every) in [("clean", 0), ("outliers", 4)] {
        let data = pooled_rows(40, outlier_every);
        converged(&spec, &data);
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
