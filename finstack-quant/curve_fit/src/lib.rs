//! Penalized additive curve fits for finstack-quant.
//!
//! A generic curve model (a smooth base curve per cohort plus characteristic
//! effects, fitted robustly) is a declarative [`ModelSpec`]. Alternative
//! methodologies are configurations of one fit path. Cohorts are fitted one
//! at a time, or together in one problem in which a term is each cohort's
//! own or shared by all.
//!
//! # Module Guide
//!
//! - **Spec** — [`ModelSpec`] and its nested types: closed, tagged serde
//!   types with a typed `schema` marker. Load one with
//!   [`ModelSpec::from_slice_strict`]; check one built in memory with
//!   [`ModelSpec::validate`].
//! - **Schema** — [`schema::ARTIFACTS`], the JSON Schemas this crate
//!   publishes.
//!
//! # Quick Start
//!
//! ```rust
//! use finstack_quant_core::contract::LoadLimits;
//! use finstack_quant_curve_fit::ModelSpec;
//!
//! let json = r#"{
//!   "schema": "finstack_quant.curve_fit_spec/1",
//!   "cohort": { "mode": "pooled", "label": "ALL" },
//!   "response": { "column": "spread", "transform": "identity", "unit": "bp" },
//!   "weights": { "kind": "raw", "column": "weight" },
//!   "terms": [{
//!     "kind": "spline", "name": "base", "x": "duration", "basis": "natural_cubic",
//!     "knots": { "kind": "fixed", "values": [1.0, 5.0, 10.0] },
//!     "scope": "per_cohort",
//!     "penalties": [{ "kind": "curvature", "weight": "lambda" }]
//!   }],
//!   "loss": { "kind": "squared" },
//!   "search": { "kind": "fixed", "values": { "lambda": { "scalar": 1.0 } } },
//!   "control": {
//!     "tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10,
//!     "feasibility_tolerance": 1e-9
//!   },
//!   "constraints": []
//! }"#;
//! let spec = ModelSpec::from_slice_strict(json.as_bytes(), &LoadLimits::default())?;
//! assert_eq!(spec.terms.len(), 1);
//! # Ok::<(), finstack_quant_core::contract::ContractError>(())
//! ```
//!
//! # Conventions
//!
//! - The spec names every column it reads. Nothing is defaulted: tolerances,
//!   budgets and thresholds are required fields.
//! - The toolkit never converts units. The response's unit label is carried
//!   to the outputs unchanged.
//! - A penalty weight is not scale-free: it depends on the weight scheme and
//!   on the units of the spline's `x` column.
//! - Maps in the spec are ordered by key, so equal specs serialize to equal
//!   bytes.

#![forbid(unsafe_code)]
#![warn(clippy::float_cmp)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::float_cmp,
    )
)]
#![doc(test(attr(allow(clippy::expect_used))))]

mod constraint;
mod data;
mod design;
mod diagnostics;
mod fit;
mod index;
mod publish;
/// Schema registry: every root serde contract this crate publishes.
pub mod schema;
mod solve;
mod spec;
mod terms;
mod weights;

pub use constraint::{
    Comparison, ConstraintSpec, Grid, GridPoints, GridSpan, OrderedLadder, OrderedLevels, Pairing,
    Relation, RowTemplate, Side, TemplateEffect,
};
pub use diagnostics::{
    CohortSummary, ConstraintOutcome, ConstraintRow, ConstraintSummary, Diagnostics,
    IdentifiabilityCheck, Outcome, SkipReason, SolveFailure,
};
pub use fit::{FittedModel, fit};
pub use publish::{
    CohortCurve, CurvePoint, CurveQuery, Effect, PublishedCohort, PublishedConstraint,
    PublishedCurve, PublishedCurveSchema,
};
pub use spec::{
    Basis, Cohort, Hyperparameter, Knots, Loss, ModelSpec, ModelSpecSchema, Penalty, ResponseSpec,
    Scope, Search, SolveControl, Term, Transform, Unseen, Weights,
};

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
