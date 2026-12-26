//! P&L attribution integration tests, one module per feature area.

#[allow(dead_code)]
#[path = "../support/attribution_test_utils.rs"]
mod attribution_support;

mod analytical_self_consistency;
mod audit_steps;
mod bond_attribution;
mod carry_credit_factor;
mod carry_decomposition_window;
mod convertible_attribution;
mod coverage_gaps;
mod credit_carry_split;
mod credit_factor_linear;
mod credit_factor_waterfall_parallel;
mod credit_index_tranche;
mod credit_rolled_moves;
mod credit_schema_contract;
mod cross_factor_attribution_tests;
mod economic_factors;
mod factors_snapshot;
mod fx_attribution;
mod held_state;
mod invariants;
mod long_rows_levels;
mod market_held_models;
mod market_restore;
mod metrics_based_convexity;
mod metrics_based_fx;
mod metrics_based_windows;
mod no_model;
mod overnight;
mod quantlib_parity;
mod rate_move_basis;
mod realized_period_cash;
mod return_contribution;
mod rounding_policy;
mod scalars_attribution;
mod schema_contract;
mod serialization_roundtrip;
mod spec_tests;
mod taylor_carry_detail;
mod taylor_wing_buckets;
mod types_pnl;
mod vol_factor_attribution;
mod vol_index_future;
mod window_settlement;
