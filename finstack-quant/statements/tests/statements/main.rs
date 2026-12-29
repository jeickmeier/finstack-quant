//! Integration tests for `finstack-quant-statements`.

mod audit_accrual;
mod audit_regressions;
mod builder_all;
mod canonical_contract;
mod capital_opening_and_accrual;
mod capital_structure_builder;
mod capital_structure_integration;
#[path = "../checks/mod.rs"]
mod checks;
mod coverage;
mod dsl_all;
mod evaluator_engine;
mod evaluator_rollup;
mod evaluator_tests;
mod feature_completeness_tests;
mod finance_accounting_regressions;
mod finance_dimension_regressions;
mod finance_engine_regressions;
mod finance_forecast_regressions;
mod finance_model_regressions;
mod finance_temporal_regressions;
mod forecast_all;
mod functions_all;
mod integration_all;
mod loan_pricing;
mod market_standards_tests;
mod monte_carlo_capital_structure;
mod normalization_bridges;
mod production_reporting_audit;
mod proptest_evaluator;
mod refinancing;
mod registry_dynamic;
mod schema_contract;
mod senior_review_builder;
mod senior_review_dsl;
mod senior_review_engine_checks;
mod source_mapping;
mod source_markdown;
mod spec_tests;
mod suggest;
mod taxonomy;
mod tie_out;
mod wire_admission;

#[path = "../support/rates.rs"]
mod rates_support;
#[path = "../support/period_flows.rs"]
mod support;
