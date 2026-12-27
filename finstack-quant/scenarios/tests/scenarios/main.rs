//! Integration tests for `finstack-quant-scenarios`.

mod canonical_contract;
mod common;
mod composite_shocks;
#[path = "../engine/mod.rs"]
mod engine;
#[path = "../../../core/tests/market_data/hierarchy_json.rs"]
mod hierarchy_json;
#[path = "../hierarchy_targeting/mod.rs"]
mod hierarchy_targeting;
mod horizon_theta_parity;
#[path = "../integration/mod.rs"]
mod integration;
mod market_shock_targets;
mod par_cds_bump;
mod report_serialization;
mod schema_contract;
#[path = "../shocks/mod.rs"]
mod shocks;
mod spec_validation_test;
#[path = "../templates/mod.rs"]
mod templates;
