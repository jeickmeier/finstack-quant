//! Comprehensive test suite for convertible bond instruments.
//!
//! Tests are organized into focused modules:
//! - `fixtures`: Common test fixtures, market contexts, and helper functions
//! - `test_pricing_basic`: Basic valuation, parity, conversion value
//! - `test_tree_convergence`: Binomial tree pricing and convergence
//! - `test_greeks`: Greeks calculations and sensitivities
//! - `test_conversion_policies`: Voluntary, mandatory, window, event-triggered
//! - `test_embedded_options`: Calls, puts, and combinations
//! - `test_sensitivities`: Market parameter sensitivities
//! - `test_edge_cases`: Edge cases, error handling, currency safety
//! - `test_metrics`: Metric calculator framework integration
//! - `test_oas`: Option-adjusted spread
//! - `quantlib_parity`: QuantLib parity tests for convertible bonds

mod fixtures;
mod quantlib_parity;
mod test_conversion_policies;
mod test_edge_cases;
mod test_embedded_options;
mod test_greeks;
mod test_hazard_credit;
mod test_metrics;
mod test_oas;
mod test_pricing_basic;
mod test_production_audit;
mod test_sensitivities;
mod test_tree_convergence;
