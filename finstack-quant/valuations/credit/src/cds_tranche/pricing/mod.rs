//! Daily finite-pool pricing for synthetic credit tranches.
//!
//! For each required civil close the pool uses cumulative conditional default
//! probabilities measured from valuation close. Capped loss erodes principal
//! from below and recovered principal erodes it from above. Literal correlation
//! inputs select each cap law. An unresolved or inconsistent loss trajectory
//! fails before payment projection.
//!
//! The normal factors use adaptive open order-eight Gauss–Legendre panels.
//! Student-t compares two shared-scale Laguerre rules. Heterogeneous pools use
//! count, subset, grouped-count or adjacent-grid recursions with mass checks.
//!
//! Each day earns its original-clock premium on opening outstanding. Only the
//! loss increment produces protection cash, paid on the selected civil date
//! or at the stated business-day lag. Scheduled premium, earned-only balances,
//! event claims and upfront settle independently. Residual quotes exclude
//! confirmed balances. The discrete civil close approximates intraday timing.

mod engine;
mod expected_loss;
mod heterogeneous;
mod integration;
mod pool;
pub(crate) mod pool_loss;
pub(crate) mod prepared;
pub(crate) mod pricer;
mod registry;
pub(super) mod sensitivities;
mod student_t_integration;
pub(super) mod work;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "../../../tests/performance/tranches.rs"]
mod performance_diagnostics;

#[cfg(test)]
#[path = "../../../tests/performance/calibration.rs"]
mod calibration_performance_diagnostics;

pub(crate) use pricer::CdsTranchePricer;
pub(super) use registry::BaseProjection;
pub(crate) use registry::TrancheHazardPricer;
