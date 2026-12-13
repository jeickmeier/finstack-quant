//! Integration tests for this crate.
//!
//! Former top-level `tests/*.rs` binaries are modules of this one target
//! so the crate links once instead of once per file.

#[path = "asian_pricing.rs"]
mod asian_pricing;
#[path = "credit.rs"]
mod credit;
#[path = "credit_tables.rs"]
mod credit_tables;
#[path = "dtsm_serde.rs"]
mod dtsm_serde;
#[path = "fx_delta_vol_tests.rs"]
mod fx_delta_vol_tests;
#[path = "host_bridges.rs"]
mod host_bridges;
#[path = "liability_management.rs"]
mod liability_management;
#[path = "performance/lmm_reference.rs"]
mod lmm_reference;
#[path = "lookback_commodity_regressions.rs"]
mod lookback_commodity_regressions;
#[path = "market_data_diff_tests.rs"]
mod market_data_diff_tests;
#[path = "merton_reference_tests.rs"]
mod merton_reference_tests;
#[path = "model_audit_regressions.rs"]
mod model_audit_regressions;
#[path = "model_schema_contract.rs"]
mod model_schema_contract;
#[path = "option_contract.rs"]
mod option_contract;
#[path = "performance/brownian_bridge.rs"]
mod performance_brownian_bridge;
#[path = "performance/lmm.rs"]
mod performance_lmm;
#[path = "performance/lmm_extreme.rs"]
mod performance_lmm_extreme;
#[path = "portfolio_loss.rs"]
mod portfolio_loss;
#[path = "production_audit.rs"]
mod production_audit;
#[path = "production_equity_audit.rs"]
mod production_equity_audit;
#[path = "rates_credit_tree.rs"]
mod rates_credit_tree;
#[path = "recovery_waterfall.rs"]
mod recovery_waterfall;
#[path = "sabr_golden.rs"]
mod sabr_golden;
#[path = "simplicity_parity.rs"]
mod simplicity_parity;
#[path = "vol_cube_tests.rs"]
mod vol_cube_tests;
#[path = "vol_models_quantlib_tests.rs"]
mod vol_models_quantlib_tests;
#[path = "vol_surface_tests.rs"]
mod vol_surface_tests;
