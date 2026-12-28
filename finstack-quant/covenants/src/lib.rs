//! Covenant evaluation, chronological breach tracking, and compliance forecasting.
//!
//! [`CovenantEngine`] evaluates explicit [`CovenantSpec`] values from a typed
//! [`CovenantMetricSource`]. [`ThresholdSchedule`] supports step-down limits,
//! [`forecast_covenant`] projects future compliance from dated rows,
//! [`forecast_breaches_generic`] sweeps an engine over any [`ModelTimeSeries`],
//! and [`templates::covenant_template`] builds standard packages from explicit
//! agreement terms.
//!
//! # Conventions
//!
//! - Callers choose each test date and explicit [`CovenantScope`];
//!   [`Covenant::test_frequency`] is metadata and is not enforced by the engine.
//! - Every numeric covenant requires an explicit `metric_id`; every built-in
//!   leverage and coverage ratio requires an explicit `denominator_metric_id`.
//! - Ratios use turns (`4.5` means 4.5x). Monetary covenants (`MaxCapex`,
//!   `MinLiquidity`) require exact [`CovenantValue::Decimal`] or
//!   [`CovenantValue::Money`] values.
//! - Equity cures are not modeled. Numerical recovery compares against the
//!   captured breach threshold inside the captured inclusive cure deadline.
//!
//! # Example
//!
//! ```rust
//! use finstack_quant_core::dates::{create_date, Tenor};
//! use time::Month;
//! use finstack_quant_covenants::{
//!     Covenant, CovenantEngine, CovenantOutcome, CovenantScope, CovenantSpec, CovenantType,
//!     CovenantValue, HashMapMetricSource,
//! };
//!
//! # fn main() -> finstack_quant_core::Result<()> {
//! let covenant = Covenant::new(
//!     CovenantType::MaxDebtToEbitda { threshold: 4.5 },
//!     "max_total_leverage",
//!     CovenantScope::Maintenance,
//!     Tenor::quarterly(),
//!     true,
//!     Some(30),
//! );
//! let engine = CovenantEngine::new(vec![
//!     CovenantSpec::with_metric(covenant, "debt_to_ebitda").with_denominator_metric("ebitda"),
//! ]);
//!
//! let metrics = HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.2), ("ebitda", 100.0)])?;
//! let test_date = create_date(2025, Month::March, 31)?;
//! let reports = engine.evaluate(&metrics, test_date, CovenantScope::Maintenance)?;
//!
//! assert_eq!(reports["max_total_leverage"].outcome, CovenantOutcome::Passed);
//! assert_eq!(reports["max_total_leverage"].threshold, Some(CovenantValue::Scalar(4.5)));
//! # Ok(())
//! # }
//! ```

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

pub(crate) mod engine;
pub(crate) mod forward;
pub(crate) mod metric;
pub(crate) mod report;
pub(crate) mod schedule;
pub mod schema;
pub(crate) mod series;
pub mod templates;
pub(crate) mod wire;

pub use engine::{
    BoundKind, ComparisonRounding, ConsequenceApplication, ConsequenceApplicationOutcome,
    ConsequenceConflictPolicy, ConsequenceExecutionReport, ConsequenceFailure, ConsequenceTarget,
    ConsequenceTargetError, Covenant, CovenantAssessment, CovenantBreach, CovenantConsequence,
    CovenantEngine, CovenantOutcome, CovenantScope, CovenantSpec, CovenantType, CovenantValue,
    CovenantWaiver, CovenantWindow, CureBasis, CureRecord, CureRule, HeadroomOverflow,
    IncurrenceAction, IndeterminatePolicy, IndeterminateReason, MaturityConflictRule,
    RateConflictRule, SpringingCondition, SweepConflictRule, ThresholdSource, ThresholdTest,
    TrackedCovenantSnapshot, TrackingRecord, TrackingScope,
};
pub use forward::{
    BatchCovenantForecast, BreachInclusionReason, CovenantForecast, CovenantForecastConfig,
    ForecastCoverageEntry, ForecastMode, FutureBreach, ModelTimeSeries, MonteCarloSamplingMeta,
    SamplingEndpointFlag, forecast_breaches_generic, forecast_breaches_selected_generic,
};
pub use metric::{CovenantMetricId, CovenantMetricSource, HashMapMetricSource};
pub use report::{CovenantReport, ReportCureStatus, reports_table};
pub use schedule::ThresholdSchedule;
pub use series::{
    DatedCovenantReports, DatedMetricSeries, DatedMetrics, forecast_breaches, forecast_covenant,
};

/// Compiles the crate `README.md` Rust samples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
