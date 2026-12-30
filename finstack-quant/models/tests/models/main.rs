//! Integration tests for `finstack-quant-models`.

mod asian_pricing;
mod credit;
mod credit_tables;
mod dtsm_serde;
mod entity_recovery;
mod fx_delta_vol_tests;
mod host_bridges;
mod hull_white_tree;
#[path = "../support/invalid_discount.rs"]
mod invalid_discount;
mod latent_factor;
mod liability_management;
mod lme_recovery;
mod lookback_commodity_regressions;
mod market_data_diff_tests;
mod merton_default_probability;
mod merton_reference_tests;
mod model_audit_regressions;
mod model_schema_contract;
mod option_contract;
mod pde_solver;
mod pde_solver2d;
#[path = "../performance/brownian_bridge.rs"]
mod performance_brownian_bridge;
#[path = "../performance/lmm.rs"]
mod performance_lmm;
#[path = "../performance/lmm_extreme.rs"]
mod performance_lmm_extreme;
mod portfolio_loss;
mod production_audit;
mod production_equity_audit;
mod rates_credit_outcomes;
mod rates_credit_tree;
mod rough_paths;
mod sabr_golden;
mod simplicity_parity;
mod vanilla;
mod vol_cube_tests;
mod vol_models_quantlib_tests;
mod vol_surface_tests;
