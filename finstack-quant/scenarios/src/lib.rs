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
//! - [`build_from_template`] for stylized event-inspired stress scenarios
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
//!     template_lineage: Vec::new(),
//!     resolution_mode: Default::default(),
//! };
//!
//! let engine = ScenarioEngine::default();
//! let mut ctx = ExecutionContext {
//!     market: &mut market,
//!     model: Some(&mut model),
//!     instruments: None,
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
/// State a scenario is applied to.
mod context;
mod engine;
/// Error types for scenario evaluation.
mod error;
/// Horizon total return analysis.
mod horizon;
/// Change manifest, application report and result envelope.
mod report;
/// JSON Schema generation helpers for scenario contracts.
pub mod schema;
mod spec;
/// Event-inspired stress template types and builders.
mod templates;
mod warning;
mod wire;

pub use context::ExecutionContext;
pub use engine::runner::{ScenarioEngine, apply_scenario};
pub use error::{Error, Result};
pub use horizon::{
    HorizonBreakeven, HorizonControls, HorizonReport, HorizonResult, HorizonReturns,
    HorizonSummary, compute_horizon_return, horizon_breakeven, normalize_horizon_return,
};
pub use report::actions::{ActionPhase, ActionReport};
pub use report::application::HazardRollEvidence;
pub use report::application::{ApplicationReport, HierarchySelection, RollForwardReport};
pub use report::carry::{CarryCoverage, CarryPosition, CarryRow, CarryStage, CarryStatus};
pub use report::changes::VolCellChange;
pub use report::changes::{
    AppliedShock, AppliedShockTarget, CollateralChange, CollateralModels, DetachmentChange,
    EquityDelivery, FxCrossComparison, FxCrossOutcome, FxDelivery, InstrumentOverrideEffect,
    InstrumentParameter, LevelChange, ScenarioChangeManifest, ScenarioMarketTarget, ShockMagnitude,
    ShockNode, ShockUnit,
};
pub use report::curves::{CurveDelivery, ParSpreadChange};
pub use report::envelope::{ApplicationEnvelope, ApplicationEnvelopeError, ApplicationResult};
pub use report::invalidation::RepriceReason;
pub use report::statements::{StatementAction, StatementEffect, StatementReport, StatementRequest};
pub use spec::operations::{HazardAction, OperationSpec, parallel_bp_many};
pub use spec::scenario::{ScenarioSpec, compose_scenarios};
pub use spec::types::VolSurfaceFilter;
pub use spec::types::{
    CurveKind, HazardRoll, RateBindingSpec, RateSource, RollFixings, RollVolatility,
    ScenarioOptions, StatementConfig, TenorMatchMode, TimeRollMode, TimeRollPolicy,
};
pub use spec::validation::{ScenarioValidationReport, validate_scenario_spec_json};
pub use templates::json::ScenarioTemplateSchema;
pub use templates::metadata::{
    AssetClass, TemplateClassification, TemplateLineage, TemplateMetadata, TemplateSeverity,
};
pub use templates::registry::{
    build_from_template, build_template_component, builtin_template_table,
    list_builtin_template_metadata,
};
pub use warning::Warning;

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`. Without it those samples
/// are dead text and rot silently on any API change.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
