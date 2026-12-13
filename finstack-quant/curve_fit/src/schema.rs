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
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::schema::{SchemaArtifact, example};
use serde_json::Value;

use crate::{
    Basis, Cohort, CohortCurve, CohortSummary, Comparison, ConstraintOutcome, ConstraintRow,
    ConstraintSpec, ConstraintSummary, CurvePoint, CurveQuery, Diagnostics, Effect, Grid,
    GridPoints, GridSpan, Hyperparameter, IdentifiabilityCheck, Knots, Loss, ModelSpec,
    ModelSpecSchema, Outcome, Pairing, Penalty, PublishedCohort, PublishedCurve,
    PublishedCurveSchema, Relation, ResponseSpec, RowTemplate, Scope, Search, Side, SkipReason,
    SolveControl, TemplateEffect, Term, Transform, Unseen, Weights,
};

/// The base curve of `cohort` at the average currency mix stays at or above
/// zero, checked every half year of duration over the cohort's range.
fn not_negative(cohort: &str) -> Comparison {
    Comparison {
        name: format!("{}_not_negative", cohort.to_lowercase()),
        high: Side::Row(RowTemplate {
            cohort: cohort.into(),
            effects: vec![TemplateEffect::Average {
                term: "currency".into(),
            }],
        }),
        low: Side::Constant { value: 0.0 },
        grid: Grid {
            column: "duration".into(),
            points: GridPoints::Stepped {
                over: GridSpan::Overlap,
                step: 0.5,
            },
            pairing: Pairing::Same,
        },
        relation: Relation::Ge,
        gap: 0.0,
    }
}

/// One independent fit per rating: a base curve in duration plus a currency
/// effect, under a Huber loss, with the best rating's curve held at or above
/// zero. Column names and numbers are illustrative, not a calibrated model.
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
                knots: Knots::Support {
                    candidates: vec![0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0],
                    min_count: 5,
                },
                scope: Scope::PerCohort,
                penalties: vec![Penalty::Curvature {
                    weight: "lambda_s".into(),
                }],
            },
            Term::Categorical {
                name: "currency".into(),
                column: "currency".into(),
                unseen: Unseen::Error,
                scope: Scope::PerCohort,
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
            feasibility_tolerance: 1e-9,
        },
        constraints: vec![ConstraintSpec::Compare(not_negative("AAA"))],
    }
}

fn model_spec_examples() -> Result<Vec<Value>> {
    let spec = example_spec();
    // Validate it so the published specification is one the loader accepts.
    spec.validate()?;
    example(&spec)
}

/// Diagnostics of an independent fit of three declared cohorts under a
/// Huber loss: one that converged, one whose rows share a single `x`, and
/// one with no rows. The converged cohort's curve was held at or above zero
/// and touches it at the short end; the same constraint on the cohort with
/// no rows was skipped. The numbers are illustrative.
fn diagnostics_examples() -> Result<Vec<Value>> {
    let unsolved =
        |cohort: &str, outcome: Outcome, observations: usize, weight: f64| CohortSummary {
            cohort: cohort.into(),
            outcome,
            observations,
            weight_sum: weight,
            effective_sample_size: weight,
            knots: Vec::new(),
            iterations: 0,
            degrees_of_freedom: None,
            binding_rows: None,
            scale: None,
            threshold: None,
            min_pivot: None,
            min_curve_value: None,
            tabulation_error: None,
        };
    example(&Diagnostics {
        cohorts: vec![
            CohortSummary {
                cohort: "A".into(),
                outcome: Outcome::Converged {},
                observations: 148,
                weight_sum: 3250.5,
                effective_sample_size: 96.4,
                knots: vec![1.0, 2.0, 3.0, 5.0, 7.0, 10.0],
                iterations: 12,
                degrees_of_freedom: Some(5.2),
                binding_rows: Some(1),
                scale: Some(11.8),
                threshold: Some(15.871),
                min_pivot: Some(0.31),
                min_curve_value: Some(0.0),
                tabulation_error: Some(1.4e-14),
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
        shared_degrees_of_freedom: None,
        constraints: vec![
            ConstraintSummary {
                comparison: not_negative("A"),
                outcome: ConstraintOutcome::Enforced {},
                rows: vec![
                    ConstraintRow {
                        high_x: 0.5,
                        low_x: 0.5,
                        slack: 2.0e-12,
                        binding: true,
                        multiplier: 3.75,
                    },
                    ConstraintRow {
                        high_x: 1.0,
                        low_x: 1.0,
                        slack: 6.4,
                        binding: false,
                        multiplier: 0.0,
                    },
                ],
                max_violation: Some(0.0),
            },
            ConstraintSummary {
                comparison: not_negative("BB"),
                outcome: ConstraintOutcome::Skipped {
                    reason: SkipReason::CohortNotFitted,
                },
                rows: Vec::new(),
                max_violation: None,
            },
        ],
    })
}

/// A published fit of two declared cohorts under squared loss: `A`
/// converged and carries its curve, `BBB` had no rows. The range of `A`
/// ends inside the knots, so its nodes are the three knots and the two range
/// ends. The numbers are illustrative, not a calibrated model.
fn example_published_curve() -> Result<PublishedCurve> {
    let spec = ModelSpec {
        schema: ModelSpecSchema::CurveFitSpec,
        cohort: Cohort::Independent {
            column: "rating".into(),
            levels: vec!["A".into(), "BBB".into()],
        },
        response: ResponseSpec {
            column: "spread".into(),
            transform: Transform::Identity,
            unit: "bp".into(),
        },
        weights: Weights::Raw {
            column: "weight".into(),
        },
        terms: vec![
            Term::Spline {
                name: "base".into(),
                x: "duration".into(),
                basis: Basis::NaturalCubic,
                knots: Knots::Fixed {
                    values: vec![1.0, 5.0, 10.0],
                },
                scope: Scope::PerCohort,
                penalties: vec![Penalty::Curvature {
                    weight: "lambda_s".into(),
                }],
            },
            Term::Categorical {
                name: "currency".into(),
                column: "currency".into(),
                unseen: Unseen::Zero,
                scope: Scope::PerCohort,
                penalties: vec![Penalty::Ridge {
                    weight: "lambda_a".into(),
                }],
            },
        ],
        loss: Loss::Squared {},
        search: Search::Fixed {
            values: BTreeMap::from([
                ("lambda_a".to_string(), Hyperparameter::Scalar(1.0)),
                ("lambda_s".to_string(), Hyperparameter::Scalar(2.0)),
            ]),
        },
        control: SolveControl {
            tolerance: 1e-8,
            max_iterations: 400,
            min_pivot: 1e-10,
            feasibility_tolerance: 1e-9,
        },
        constraints: Vec::new(),
    };
    let node = |x: f64, value: f64| CurvePoint { x, value };
    let effect = |level: &str, value: f64| Effect {
        term: "currency".into(),
        level: level.into(),
        value,
    };
    let curve = PublishedCurve {
        schema: PublishedCurveSchema::CurveFitPublishedCurve,
        as_of: parse_iso_date("2026-06-30")?,
        spec,
        cohorts: vec![
            PublishedCohort {
                summary: CohortSummary {
                    cohort: "A".into(),
                    outcome: Outcome::Converged {},
                    observations: 148,
                    weight_sum: 3250.5,
                    effective_sample_size: 96.4,
                    knots: vec![1.0, 5.0, 10.0],
                    iterations: 0,
                    degrees_of_freedom: Some(3.4),
                    binding_rows: Some(0),
                    scale: None,
                    threshold: None,
                    min_pivot: Some(0.31),
                    min_curve_value: Some(62.0),
                    tabulation_error: Some(1.4e-14),
                },
                curve: Some(CohortCurve {
                    x_min: 1.5,
                    x_max: 9.0,
                    nodes: vec![
                        node(1.0, 58.25),
                        node(1.5, 62.0),
                        node(5.0, 84.5),
                        node(9.0, 101.75),
                        node(10.0, 105.0),
                    ],
                    effects: vec![effect("EUR", -3.5), effect("USD", 1.25)],
                }),
            },
            PublishedCohort {
                summary: CohortSummary {
                    cohort: "BBB".into(),
                    outcome: Outcome::NoData {},
                    observations: 0,
                    weight_sum: 0.0,
                    effective_sample_size: 0.0,
                    knots: Vec::new(),
                    iterations: 0,
                    degrees_of_freedom: None,
                    binding_rows: None,
                    scale: None,
                    threshold: None,
                    min_pivot: None,
                    min_curve_value: None,
                    tabulation_error: None,
                },
                curve: None,
            },
        ],
        shared_degrees_of_freedom: None,
        constraints: Vec::new(),
    };
    // Validate it so the published example is one the loader accepts.
    curve.validate()?;
    Ok(curve)
}

fn published_curve_examples() -> Result<Vec<Value>> {
    example(&example_published_curve()?)
}

/// A query the published-curve example answers: cohort `A` at a duration of
/// 4, for the euro level of the currency term.
fn curve_query_examples() -> Result<Vec<Value>> {
    example(&CurveQuery {
        cohort: "A".into(),
        x: 4.0,
        levels: BTreeMap::from([("currency".to_string(), "EUR".to_string())]),
    })
}

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        CurveQuery,
        "curve_fit",
        "curve_query",
        Input,
        "One point to read from a published curve: a cohort, a position and the levels to add."
    )
    .with_examples(curve_query_examples),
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
    finstack_quant_core::schema_artifact!(
        PublishedCurve,
        "curve_fit",
        "published_curve",
        Output,
        "The curves of one fit as served and stored, with the spec that produced them."
    )
    .with_examples(published_curve_examples),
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
    fn the_curve_query_example_reads_the_published_curve_example() {
        let curve = example_published_curve().expect("example");
        let query: CurveQuery =
            serde_json::from_value(curve_query_examples().expect("examples")[0].clone())
                .expect("query");
        let value = curve.value(&query).expect("value");
        // Between the nodes at 1.5 and 5, less the euro effect of 3.5.
        assert!(value > 62.0 - 3.5 && value < 84.5 - 3.5, "{value}");
    }

    #[test]
    fn the_published_example_is_the_documented_spec() {
        let documented: Value =
            serde_json::from_str(include_str!("../tests/data/model_spec.json")).expect("fixture");
        let published = serde_json::to_value(example_spec()).expect("serialize");
        assert_eq!(published, documented);
    }
}
