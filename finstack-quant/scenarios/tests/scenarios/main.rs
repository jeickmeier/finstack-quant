//! Integration tests for `finstack-quant-scenarios`.

mod canonical_contract;
mod common;
mod horizon_theta_parity;
mod par_cds_bump;
mod production_historical_roll_audit;
mod report_serialization;
mod scenario_modules;
mod schema_contract;
mod senior_review_market_regressions;
mod spec_validation_test;
#[path = "../templates/mod.rs"]
mod templates;
