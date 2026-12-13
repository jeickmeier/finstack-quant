//! Schema registry for the curve-fit crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! `gen_curve_fit_schemas` binary writes one JSON Schema per entry, and the
//! Python and WASM packages generate their wire types from them. Render an
//! entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate).

use std::collections::BTreeMap;

use finstack_quant_core::Result;
use finstack_quant_core::schema::{SchemaArtifact, example};
use serde_json::Value;

use crate::{
    Basis, Cohort, CohortSummary, Diagnostics, Hyperparameter, IdentifiabilityCheck, Knots, Loss,
    ModelSpec, ModelSpecSchema, Outcome, Penalty, ResponseSpec, Search, SolveControl, Term,
    Transform, Unseen, Weights,
};

/// One independent fit per rating: a base curve in duration plus a currency
/// effect, under a Huber loss. Column names and numbers are illustrative,
/// not a calibrated model.
fn example_spec() -> ModelSpec {
    let ratings = ["AAA", "AA", "A", "BBB", "BB", "B"];
    let curvature = [10.0, 10.0, 5.0, 5.0, 2.0, 2.0];
    ModelSpec {
        schema: ModelSpecSchema::CurveFitSpec,
        cohort: Cohort::Independent {
            column: "rating".into(),
            levels: ratings.iter().map(|rating| (*rating).to_string()).collect(),
        },
        response: ResponseSpec {
            column: "spread".into(),
            transform: Transform::Identity,
            unit: "bp".into(),
        },
        weights: Weights::EffectiveSampleSize {
            column: "weight".into(),
        },
        terms: vec![
            Term::Spline {
                name: "base".into(),
                x: "duration".into(),
                basis: Basis::NaturalCubic,
                knots: Knots::Fixed {
                    values: vec![1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0],
                },
                penalties: vec![Penalty::Curvature {
                    weight: "lambda_s".into(),
                }],
            },
            Term::Categorical {
                name: "currency".into(),
                column: "currency".into(),
                unseen: Unseen::Error,
                penalties: vec![Penalty::Ridge {
                    weight: "lambda_a".into(),
                }],
            },
        ],
        loss: Loss::Huber {
            multiple: 1.345,
            floor: 2.0,
            burn_in: 5,
        },
        search: Search::Fixed {
            values: BTreeMap::from([
                ("lambda_a".to_string(), Hyperparameter::Scalar(5.0)),
                (
                    "lambda_s".to_string(),
                    Hyperparameter::PerCohort(
                        ratings
                            .iter()
                            .zip(curvature)
                            .map(|(rating, value)| ((*rating).to_string(), value))
                            .collect(),
                    ),
                ),
            ]),
        },
        control: SolveControl {
            tolerance: 1e-8,
            max_iterations: 400,
            min_pivot: 1e-10,
        },
    }
}

fn model_spec_examples() -> Result<Vec<Value>> {
    let spec = example_spec();
    // Validate it so the published specification is one the loader accepts.
    spec.validate()?;
    example(&spec)
}

/// Diagnostics of a fit of three declared cohorts under a Huber loss: one
/// that converged, one whose rows share a single `x`, and one with no rows.
/// The numbers are illustrative.
fn diagnostics_examples() -> Result<Vec<Value>> {
    let unsolved =
        |cohort: &str, outcome: Outcome, observations: usize, weight: f64| CohortSummary {
            cohort: cohort.into(),
            outcome,
            observations,
            weight_sum: weight,
            effective_sample_size: weight,
            iterations: 0,
            degrees_of_freedom: None,
            scale: None,
            threshold: None,
            min_pivot: None,
        };
    example(&Diagnostics {
        cohorts: vec![
            CohortSummary {
                cohort: "A".into(),
                outcome: Outcome::Converged {},
                observations: 148,
                weight_sum: 3250.5,
                effective_sample_size: 96.4,
                iterations: 9,
                degrees_of_freedom: Some(5.2),
                scale: Some(11.8),
                threshold: Some(15.871),
                min_pivot: Some(0.31),
            },
            unsolved(
                "BBB",
                Outcome::Unidentified {
                    check: IdentifiabilityCheck::DistinctX,
                },
                3,
                3.0,
            ),
            unsolved("BB", Outcome::NoData {}, 0, 0.0),
        ],
    })
}

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        Diagnostics,
        "curve_fit",
        "diagnostics",
        Output,
        "Per-cohort outcomes and diagnostics of a curve fit."
    )
    .with_examples(diagnostics_examples),
    finstack_quant_core::schema_artifact!(
        ModelSpec,
        "curve_fit",
        "model_spec",
        Input,
        "Declarative specification of a penalized additive curve fit."
    )
    .with_examples(model_spec_examples),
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

    #[test]
    fn the_published_example_is_the_documented_spec() {
        let documented: Value =
            serde_json::from_str(include_str!("../tests/data/model_spec.json")).expect("fixture");
        let published = serde_json::to_value(example_spec()).expect("serialize");
        assert_eq!(published, documented);
    }
}
