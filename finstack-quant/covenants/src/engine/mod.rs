//! Point-in-time covenant evaluation, breach tracking, and consequence execution.
//!
//! # Scope and conventions
//!
//! - **Test dates are caller-controlled.** [`Covenant::test_frequency`] is
//!   descriptive metadata only: the engine evaluates whenever the caller
//!   invokes [`CovenantEngine::evaluate`] with a `test_date` and explicit scope.
//! - **Equity cures are not modeled.** Numerical compliance against the
//!   captured breach threshold within the captured inclusive cure deadline
//!   records a dated cure. A later waiver or amendment alone leaves an open
//!   episode open.
//! - **Metric values are taken as-is (LTM contract).** The engine performs no
//!   trailing-twelve-month or other window aggregation; producers supply
//!   calculation-ready ratios and exact monetary measures.

pub(crate) mod consequences;
pub(crate) mod covenant_engine;
pub(crate) mod evaluation;
pub(crate) mod types;
pub(crate) mod value;

pub use consequences::{
    ConsequenceApplication, ConsequenceApplicationOutcome, ConsequenceConflictPolicy,
    ConsequenceExecutionReport, ConsequenceFailure, ConsequenceTarget, ConsequenceTargetError,
    CovenantBreach, CovenantConsequence, CureBasis, CureRecord, CureRule, IncurrenceAction,
    MaturityConflictRule, RateConflictRule, SweepConflictRule, TrackedCovenantSnapshot,
    TrackingRecord, TrackingScope,
};
pub use covenant_engine::{CovenantAssessment, CovenantEngine};
pub(crate) use evaluation::{evaluate_numeric, springing_condition_met, validate_metric};
pub use types::{
    BoundKind, Covenant, CovenantScope, CovenantSpec, CovenantType, CovenantWaiver, CovenantWindow,
    SpringingCondition, ThresholdTest,
};
pub use value::{
    ComparisonRounding, CovenantOutcome, CovenantValue, HeadroomOverflow, IndeterminatePolicy,
    IndeterminateReason, ThresholdSource,
};

#[cfg(test)]
mod tests;
