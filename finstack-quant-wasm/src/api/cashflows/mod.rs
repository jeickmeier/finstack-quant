//! WASM bindings for the `finstack-quant-cashflows` crate.
//!
//! The submodules hold the `CashFlowSchedule` / `CashFlowBuilder` /
//! `AccrualIndex` handles and free functions over wire-shaped spec and
//! aggregation values.

pub mod accrual;
pub mod aggregation;
pub mod fixings;
mod operations;
pub mod schedule;
pub mod sculpting;
pub mod specs;

pub use operations::*;
