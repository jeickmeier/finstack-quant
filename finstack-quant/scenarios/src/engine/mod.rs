//! Deterministic scenario execution engine.
//!
//! Applies [`ScenarioSpec`](crate::ScenarioSpec) operations to a mutable
//! [`ExecutionContext`](crate::ExecutionContext) in a fixed order, flushing
//! market bumps after each operation so later adapters observe the
//! fully-applied prior state.

mod effects;
mod hierarchy;
mod instrument_shocks;
pub(crate) mod runner;
mod statements;

#[cfg(test)]
mod tests;

pub(crate) use effects::{requested_shock, verify_curve_change, verify_market_actions};
pub(crate) use hierarchy::expand_hierarchy_operations;
#[cfg(test)]
pub(super) use runner::ScenarioEngine;
pub(crate) use statements::active as statements_active;
