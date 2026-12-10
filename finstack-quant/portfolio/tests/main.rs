//! Integration tests for this crate.
//!
//! Former top-level `tests/*.rs` binaries are modules of this one target
//! so the crate links once instead of once per file.

#[path = "common/mod.rs"]
mod common;

mod aggregation_grouping_and_df;
mod aggregation_metrics;
mod attribution_golden;
mod book_hierarchy_test;
mod composite_valuation;
mod core_portfolio_and_builder;
mod delivery_and_curve_risk;
mod evaluation_plan;
mod factor_model_engines;
mod factor_model_serialization;
mod integration_scenarios;
#[path = "common/linked.rs"]
mod linked;
mod margin_aggregation;
mod margin_bilateral_irs;
mod margin_serialization;
mod materialization;
mod materialization_benchmark_contract;
mod materialization_schema;
mod numerical_stability;
mod optimization_basic;
mod optimization_semantics;
mod overnight_alias;
#[path = "performance/context_bump.rs"]
mod performance_context_bump;
#[cfg(feature = "json-schema")]
mod portfolio_schema_contract;
mod replay;
mod report_serialization;
mod report_tables;
mod result_schema;
mod scenario_view_names;
mod selective_repricing;
mod serialization;
mod test_optimization_fixes;
mod valuation_fallback;
mod valuation_fx;
mod valuations_integration;
mod weight_allocation;
