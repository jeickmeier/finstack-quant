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
        clippy::indexing_slicing,
        clippy::float_cmp,
    )
)]
#![doc(test(attr(allow(clippy::expect_used))))]

//! Finstack Quant Scenarios — Lightweight deterministic scenario capability.
//!
//! Apply shocks to market data and financial statement forecasts. This is the
//! cross-domain scenario surface: [`ScenarioSpec`] mutates a supplied
//! [`ExecutionContext`] across market data, instruments, rate bindings, and
//! statement forecast nodes. A statement model is optional: market-only and
//! instrument-only callers can pass `None`, while statement operations return a
//! typed error if no model is supplied. Statement-local named scenario sets live
//! in `finstack-quant-statements-analytics`; those evaluate scalar model overrides and
//! do not apply market or instrument shocks.
//!
//! # API Layers
//!
//! Most callers start with:
//! - [`ScenarioSpec`] and [`OperationSpec`] to describe shocks and time rolls
//! - [`ScenarioEngine`] to apply a spec deterministically
//! - [`ExecutionContext`] to supply market data, statements, instruments, and calendars
//! - [`build_from_template`] for reusable historical stress scenarios
//!
//! # Quick Start
//!
//! ```
//! use finstack_quant_scenarios::{ScenarioSpec, OperationSpec, CurveKind, ScenarioEngine, ExecutionContext};
//! use finstack_quant_core::dates::DayCount;
//! use finstack_quant_core::market_data::context::MarketContext;
//! use finstack_quant_core::market_data::term_structures::DiscountCurve;
//! use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
//! use finstack_quant_statements::types::FinancialModelSpec;
//! use time::macros::date;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let as_of = date!(2025-01-01);
//!
//! // The scenario bumps USD_SOFR, so that curve has to be in the context.
//! let mut market = MarketContext::new().insert(
//!     DiscountCurve::builder("USD_SOFR")
//!         .base_date(as_of)
//!         .day_count(DayCount::Act365F)
//!         .knots([(0.0, 1.0), (5.0, 0.80)])
//!         .interp(InterpStyle::Linear)
//!         .extrapolation(ExtrapolationPolicy::Extend)
//!         .build()?,
//! ).expect("insert market curve");
//! let mut model = FinancialModelSpec::new("test", finstack_quant_core::dates::build_periods("2025Q1..Q1", None)?);
//!
//! let scenario = ScenarioSpec {
//!     id: "stress_test".into(),
//!     name: Some("Q1 Stress Test".into()),
//!     description: None,
//!     operations: vec![
//!         OperationSpec::CurveParallelBp {
//!             curve_kind: CurveKind::Discount,
//!             curve_id: "USD_SOFR".into(),
//!             discount_curve_id: None,
//!             bp: 50.0,
//!         },
//!     ],
//!     priority: 0,
//!     resolution_mode: Default::default(),
//! };
//!
//! let engine = ScenarioEngine::default();
//! let mut ctx = ExecutionContext {
//!     market: &mut market,
//!     model: Some(&mut model),
//!     instruments: None,
//!     rate_bindings: None,
//!     calendar: None,
//!     as_of,
//! };
//!
//! let report = engine.apply(&scenario, &mut ctx)?;
//! println!("Applied {} effects", report.operations_applied);
//! # Ok(())
//! # }
//! ```
//!
//! # References
//!
//! - Day-count and business-day conventions: `docs/REFERENCES.md#isda-2006-definitions`
//! - Period notation: `docs/REFERENCES.md#iso-8601`

// Every public item is exported once, at the crate root; the modules below
// only organize the source. `schema` stays a public module because every
// crate publishes its registry as `<crate>::schema::ARTIFACTS`.

/// Adaptations for scenario execution across domains.
mod adapters;
/// Scenario execution engine and context.
mod engine;
/// Versioned persistence envelope for scenario specifications.
mod envelope;
/// Error types for scenario evaluation.
mod error;
/// Horizon total return analysis.
mod horizon;
/// Utility helpers for scenario operations.
mod interpolation;
/// JSON Schema generation helpers for scenario contracts.
#[cfg(feature = "json-schema")]
pub mod schema;
/// Scenario specification types and enums.
mod spec;
/// Historical stress test template types and builders.
mod templates;
/// Structured warning enum surfaced via `ApplicationReport.warnings`.
mod warning;

pub use engine::runner::{ScenarioEngine, apply_scenario};
pub use engine::types::{
    ApplicationEnvelope, ApplicationEnvelopeError, ApplicationReport, ApplicationResult,
    AppliedShock, AppliedShockTarget, ExecutionContext, LevelChange, RollForwardReport,
    ScenarioChangeManifest, ScenarioMarketTarget, ShockMagnitude, ShockNode, ShockUnit,
    instrument_envelopes,
};
pub use envelope::{ScenarioEnvelope, ScenarioSchema};
pub use error::{Error, Result};
pub use horizon::{
    HorizonAnalysis, HorizonReport, HorizonResult, HorizonSummary, compute_horizon_return,
};
pub use spec::operations::{OperationSpec, parallel_bp_many};
pub use spec::scenario::{ScenarioSpec, compose_scenarios};
pub use spec::types::{CurveKind, RateBindingSpec, TenorMatchMode, TimeRollMode};
pub use spec::validation::{ScenarioValidationReport, validate_scenario_spec_json};
pub use templates::metadata::{AssetClass, TemplateMetadata, TemplateSeverity};
pub use templates::registry::{
    build_from_template, build_template_component, list_builtin_template_metadata,
};
pub use warning::{UnresolvedTargetKind, Warning};

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`. Without it those samples
/// are dead text and rot silently on any API change.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
