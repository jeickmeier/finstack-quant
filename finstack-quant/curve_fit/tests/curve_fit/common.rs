//! Shared builders for the fit tests: tables, specs and synthetic data.

use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_curve_fit::ModelSpec;
use indexmap::IndexMap;
use serde_json::{Value, json};

/// A `Float64` column.
pub(crate) fn floats(name: &str, values: &[f64]) -> TableColumn {
    TableColumn::new(name, TableColumnData::Float64(values.to_vec()))
}

/// A `String` column.
pub(crate) fn strings<S: AsRef<str>>(name: &str, values: &[S]) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::String(
            values
                .iter()
                .map(|value| value.as_ref().to_string())
                .collect(),
        ),
    )
}

/// A table of the given columns, with no metadata.
pub(crate) fn table(columns: Vec<TableColumn>) -> TableEnvelope {
    TableEnvelope::new(columns, IndexMap::new()).expect("a consistent table")
}

/// A spec from its JSON form, without validating it.
pub(crate) fn spec(value: Value) -> ModelSpec {
    serde_json::from_value(value).expect("the wire shape of a spec")
}

/// The JSON of a pooled spec with one spline in column `x`, response `y`
/// and raw weights `w`, under squared loss.
pub(crate) fn pooled(knots: &[f64], lambda: f64) -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": "pooled", "label": "ALL" },
        "response": { "column": "y", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "w" },
        "terms": [{
            "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
            "knots": { "kind": "fixed", "values": knots },
            "scope": "per_cohort",
            "penalties": [{ "kind": "curvature", "weight": "lambda" }]
        }],
        "loss": { "kind": "squared" },
        "search": { "kind": "fixed", "values": { "lambda": { "scalar": lambda } } },
        "control": {
            "tolerance": 1e-10, "max_iterations": 200, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": []
    })
}

/// The JSON of [`pooled`] with a categorical term `ccy` in column `level`,
/// under the given `unseen` policy and ridge weight.
pub(crate) fn pooled_with_levels(knots: &[f64], lambda: f64, unseen: &str, ridge: f64) -> Value {
    let mut value = pooled(knots, lambda);
    value["terms"].as_array_mut().expect("terms").push(json!({
        "kind": "categorical", "name": "ccy", "column": "level", "unseen": unseen,
        "scope": "per_cohort",
        "penalties": [{ "kind": "ridge", "weight": "ridge" }]
    }));
    value["search"]["values"]["ridge"] = json!({ "scalar": ridge });
    value
}

/// The JSON of [`pooled_with_levels`] with one independent cohort per level
/// of column `rating` in place of the pooled cohort.
pub(crate) fn by_rating_with_levels(ratings: &[&str], knots: &[f64], unseen: &str) -> Value {
    with(
        pooled_with_levels(knots, 1.0, unseen, 0.5),
        "/cohort",
        json!({ "mode": "independent", "column": "rating", "levels": ratings }),
    )
}

/// `value` with the JSON at `pointer` replaced.
pub(crate) fn with(mut value: Value, pointer: &str, replacement: Value) -> Value {
    *value
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("no {pointer} in the spec")) = replacement;
    value
}

/// A table with columns `x`, `y` and `w`.
pub(crate) fn xyw(x: &[f64], y: &[f64], w: &[f64]) -> TableEnvelope {
    table(vec![floats("x", x), floats("y", y), floats("w", w)])
}

/// A table with the single column `x`, for predicting from a pooled spec.
pub(crate) fn x_only(x: &[f64]) -> TableEnvelope {
    table(vec![floats("x", x)])
}

/// `count` points spread over `[low, high]` by the golden-ratio sequence:
/// distinct, unevenly spaced and reproducible without a random generator.
pub(crate) fn spread(count: usize, low: f64, high: f64) -> Vec<f64> {
    (1..=count)
        .map(|index| low + (high - low) * ((index as f64 * 0.618_033_988_75) % 1.0))
        .collect()
}

/// Largest absolute difference between two equally long slices.
pub(crate) fn max_abs_diff(left: &[f64], right: &[f64]) -> f64 {
    assert_eq!(left.len(), right.len());
    assert!(!left.is_empty());
    assert!(left.iter().chain(right).all(|v| v.is_finite()));
    left.iter()
        .zip(right)
        .map(|(left, right)| (left - right).abs())
        .fold(0.0, f64::max)
}
