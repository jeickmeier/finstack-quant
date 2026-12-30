//! Risk metrics test suite.
//!
//! Tests for Greek calculations, convergence properties, invariants, and edge cases.
//!
//! ## Test Organization
//!
//! - `bump_config_routing` - Every finite-difference greek honours `bump_config`
//! - `convergence` - Analytical vs finite difference Greek convergence
//! - `credit_historical_var` - Credit-spread history recalibrates hazard curves from quotes
//! - `determinism` - Deterministic results for identical inputs
//! - `edge_cases` - Boundary conditions and degenerate cases
//! - `invariants` - Property-based tests for metric invariants
//! - `sign_conventions` - Correct sign conventions for all Greeks
//! - `theta_horizons` - Theta is finite at every horizon for the pins and registry examples
//! - `theta_observed_fixings` - Theta records the held spot for fixings inside the roll
//! - `var_quantile` - Historical-simulation VaR/ES quantile-estimator tests
//!
//! ## Notes
//!
//! - `vanna_volga_pockets` exercises internal bumping helpers; keep it in this module so
//!   integration coverage includes vanna/volga paths.

#[path = "../common/mod.rs"]
pub(crate) mod common;
pub(crate) use crate::instruments::test_support::credit as credit_support;
pub(crate) use crate::instruments::test_support::equity_fx_options as option_support;

mod bump_config_routing;
mod convergence;
mod credit_historical_var;
mod determinism;
mod edge_cases;
mod invariants;
mod option_provider_consolidation;
mod sign_conventions;
pub(crate) mod theta_horizons;
mod theta_observed_fixings;
mod vanna_volga_pockets;
mod var_quantile;
