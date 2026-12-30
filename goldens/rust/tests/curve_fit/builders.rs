//! Builders of the tables and specs that the reference inputs are fitted with.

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
