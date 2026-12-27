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

pub(crate) use hierarchy::expand_hierarchy_operations;
#[cfg(test)]
pub(super) use runner::ScenarioEngine;
