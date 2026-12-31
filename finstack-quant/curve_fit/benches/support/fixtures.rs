//! Specs and row tables of the fit benches.

use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_curve_fit::ModelSpec;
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

pub(crate) fn loss(huber: bool) -> Value {
    if huber {
        json!({ "kind": "huber", "multiple": 1.345, "floor": 0.5, "burn_in": 5 })
    } else {
        json!({ "kind": "squared" })
    }
}

/// The iteration budget of the timed fits: the crate README's example.
pub(crate) const BUDGET: u32 = 400;

/// A pooled spec with one spline on `knot_count` knots, under squared loss.
pub(crate) fn pooled(knot_count: usize) -> ModelSpec {
    pooled_with(knot_count, json!({ "kind": "squared" }), 1e-8, BUDGET)
}

/// A pooled spec with one spline on `knot_count` knots.
pub(crate) fn pooled_with(
    knot_count: usize,
    loss: Value,
    tolerance: f64,
    max_iterations: u32,
) -> ModelSpec {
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
pub(crate) fn pooled_rows(rows: usize, outlier_every: usize) -> TableEnvelope {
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
pub(crate) fn by_cohort(cohorts: usize, huber: bool) -> ModelSpec {
    by_cohort_in("independent", "per_cohort", cohorts, huber)
}

/// [`by_cohort`] under the cohort mode `mode`, with the currency effect of
/// scope `currency_scope`.
pub(crate) fn by_cohort_in(
    mode: &str,
    currency_scope: &str,
    cohorts: usize,
    huber: bool,
) -> ModelSpec {
    spec(by_cohort_value(mode, currency_scope, cohorts, huber))
}

/// The joint fit of [`bench_joint`] with its cohorts held in order: each
/// cohort's curve, at its own average currency mix, at or above the curve of
/// the cohort before it, at every knot and every whole `x` of the range.
/// The cohorts are drawn from one curve, so the order is not in the data and
/// rows bind along the whole range.
pub(crate) fn ordered(cohorts: usize, huber: bool) -> ModelSpec {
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
pub(crate) fn cohort_rows(cohorts: usize, rows_each: usize) -> TableEnvelope {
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
