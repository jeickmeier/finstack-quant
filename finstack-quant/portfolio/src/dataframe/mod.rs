//! Tabular exports for portfolio results.
//!
//! Functions in this module turn portfolio valuations and metrics into
//! [`finstack_quant_core::table::TableEnvelope`] values that can be serialized or
//! consumed by downstream bindings without taking a Rust DataFrame dependency.
//!
//! # Conventions
//!
//! - Position values are exported with both native-currency and base-currency
//!   columns.
//! - Metric exports use long format so bucketed and custom keys remain easy to
//!   filter and pivot downstream.

mod report_tables;
mod valuation;

pub use valuation::{aggregated_metrics_to_table, metrics_to_table, positions_to_table};
