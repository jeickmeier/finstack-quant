//! Request-scoped portfolio evaluation planning and execution.
//!
//! This module is the single production path for portfolio position pricing,
//! state-local pricing-option ownership, Rayon scheduling, and deterministic
//! valuation assembly. Public workflow functions remain in their existing
//! modules and compile their work into this internal executor.

mod executor;
#[cfg(test)]
#[path = "tests/observed.rs"]
pub(crate) mod observed;
mod plan;
mod state;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use executor::POSITION_PARALLEL_MIN_POSITIONS;
pub(crate) use executor::try_map_positions;
pub(crate) use executor::{
    PositionExecution, RawEvaluationInput, RawSelectiveSeed, evaluate_raw_portfolio,
};
pub(crate) use plan::{
    EvaluationMetricProfile, EvaluationProfile, EvaluationProvenance, PortfolioEvaluationPlan,
    PositionInvalidation, RiskFailurePolicy,
};
