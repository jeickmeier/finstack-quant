//! Schema registry for the features crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! `gen_features_schemas` binary writes one JSON Schema per entry, and the
//! WASM package generates its TypeScript declarations from them. Render an
//! entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate).

use finstack_quant_core::Result;
use finstack_quant_core::schema::{SchemaArtifact, example};
use serde_json::{Value, json};

use crate::{
    CrossSectionalOp, PairwiseOp, PanelOperation, PanelTransformResult, PanelTransformSpec,
    TimeSeriesOp, transform_panel,
};

// Keep the operation selectors and key lists on the runtime enums. Grouping
// operations with identical parameter shapes keeps the bundled schema small.
pub(crate) fn timeseries_params(schema: &mut schemars::Schema) {
    parameter_constraints(
        schema,
        TimeSeriesOp::ALL
            .iter()
            .map(|op| (op.name(), op.param_keys(), false)),
    );
}

pub(crate) fn cross_sectional_params(schema: &mut schemars::Schema) {
    parameter_constraints(
        schema,
        CrossSectionalOp::ALL
            .iter()
            .map(|op| (op.name(), op.param_keys(), *op == CrossSectionalOp::Clip)),
    );
}

fn parameter_constraints(
    schema: &mut schemars::Schema,
    ops: impl Iterator<Item = (String, &'static [&'static str], bool)>,
) {
    let mut groups = std::collections::BTreeMap::<_, Vec<String>>::new();
    for (name, keys, absolute_clip) in ops {
        groups.entry((keys, absolute_clip)).or_default().push(name);
    }
    let mut rules = Vec::new();
    for ((keys, absolute_clip), names) in groups {
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();
        for &key in keys {
            let bound = match key {
                "window" | "min_periods" | "periods" | "buckets" => {
                    json!({"type":"integer", "minimum":1, "maximum":crate::types::MAX_PORTABLE_INT_PARAM})
                }
                "sigma" | "threshold" => json!({"minimum":0}),
                "max_abs" => json!({"exclusiveMinimum":0,"maximum":1}),
                "span" => json!({"minimum":1}),
                "half_life" => json!({"exclusiveMinimum":0}),
                "quantile" | "upper" | "lower" if !absolute_clip => {
                    json!({"minimum":0,"maximum":1})
                }
                _ => json!({}),
            };
            if matches!(key, "half_life" | "span") {
                required.push(key);
            }
            properties.insert(key.to_owned(), bound);
        }
        // The field's numeric map constrains every member, including clip
        // levels. Ordering and min_periods <= window need the resolved defaults.
        rules.push(json!({
            "if": {"properties":{"op":{"enum":names}}},
            "then": {
                "required": if required.is_empty() { vec![] } else { vec!["params"] },
                "properties":{"params":{
                    "properties":properties, "additionalProperties":false, "required":required
                }}
            }
        }));
    }
    schema.insert("allOf".into(), Value::Array(rules));
}

/// Three trading days of closing prices for two tickers, piped through daily
/// returns and then a cross-sectional z-score of those returns per day.
///
/// The result example runs this specification through [`transform_panel`],
/// so the published output is one the pipeline itself produced.
fn example_spec() -> PanelTransformSpec {
    let tickers = ["AAA", "BBB"];
    let days = ["2026-01-05", "2026-01-06", "2026-01-07"];
    let entity: Vec<String> = tickers
        .iter()
        .flat_map(|ticker| days.iter().map(move |_| (*ticker).to_string()))
        .collect();
    let order: Vec<String> = tickers
        .iter()
        .flat_map(|_| days.iter().map(|day| (*day).to_string()))
        .collect();
    PanelTransformSpec {
        values: [100.0, 102.0, 101.0, 50.0, 50.5, 51.5]
            .into_iter()
            .map(Some)
            .collect(),
        entity: Some(entity),
        time_key: Some(order.clone()),
        order: Some(order),
        operations: vec![
            PanelOperation::Timeseries {
                name: "ret_1d".into(),
                op: TimeSeriesOp::Returns,
                params: Some(serde_json::json!({ "periods": 1 })),
                input: None,
            },
            PanelOperation::CrossSectional {
                name: "ret_1d_z".into(),
                op: CrossSectionalOp::Zscore,
                params: None,
                input: None,
            },
        ],
    }
}

/// The two cross-sectional operations most pipelines start with.
fn cross_sectional_op_examples() -> Result<Vec<Value>> {
    let mut examples = example(&CrossSectionalOp::Zscore)?;
    examples.extend(example(&CrossSectionalOp::Rank)?);
    Ok(examples)
}

/// Rolling correlation and rolling beta of a series to a second series.
fn pairwise_op_examples() -> Result<Vec<Value>> {
    let mut examples = example(&PairwiseOp::RollingCorr)?;
    examples.extend(example(&PairwiseOp::RollingBeta)?);
    Ok(examples)
}

/// The returns and per-day z-score columns of the example pipeline.
fn panel_transform_result_examples() -> Result<Vec<Value>> {
    example(&transform_panel(&example_spec())?)
}

fn panel_transform_spec_examples() -> Result<Vec<Value>> {
    let spec = example_spec();
    // Run it once so the published specification is one the pipeline accepts.
    transform_panel(&spec)?;
    example(&spec)
}

/// Simple returns, and a trailing rolling mean.
fn time_series_op_examples() -> Result<Vec<Value>> {
    let mut examples = example(&TimeSeriesOp::Returns)?;
    examples.extend(example(&TimeSeriesOp::RollingMean)?);
    Ok(examples)
}

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        CrossSectionalOp,
        "features",
        "cross_sectional_op",
        Component,
        "Supported cross-sectional transform operation."
    )
    .with_examples(cross_sectional_op_examples),
    finstack_quant_core::schema_artifact!(
        PairwiseOp,
        "features",
        "pairwise_op",
        Component,
        "Supported pairwise rolling time-series transform operation."
    )
    .with_examples(pairwise_op_examples),
    finstack_quant_core::schema_artifact!(
        PanelTransformResult,
        "features",
        "panel_transform_result",
        Output,
        "Ordered result columns from a panel transform pipeline."
    )
    .with_examples(panel_transform_result_examples),
    finstack_quant_core::schema_artifact!(
        PanelTransformSpec,
        "features",
        "panel_transform_spec",
        Input,
        "Specification for a panel transform pipeline."
    )
    .with_examples(panel_transform_spec_examples),
    finstack_quant_core::schema_artifact!(
        TimeSeriesOp,
        "features",
        "time_series_op",
        Component,
        "Supported time-series transform operation."
    )
    .with_examples(time_series_op_examples),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_artifact_renders_a_titled_schema() {
        for artifact in ARTIFACTS {
            let schema = artifact.generate().expect("render schema");
            assert!(schema.get("title").is_some(), "{}", artifact.type_name());
        }
    }
}
