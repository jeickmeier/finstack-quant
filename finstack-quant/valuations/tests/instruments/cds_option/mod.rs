//! `CdsOption` test suite, organised around the CDS spread quadrature pricer.
//!
//! - [`common`]: shared fixtures and a builder for setup-heavy tests.
//! - [`test_parameters`] / [`test_types`]: construction and validation.
//! - End-to-end and kernel-level pricing tests that require crate-private
//!   implementation details live beside the pricer as unit tests.
//! - [`test_greeks`]: registered delta, gamma, vega and theta.
//! - [`test_implied_vol`]: σ recovery from the live pricer.
//! - No-arbitrage bounds are covered beside the pricer as unit tests.
//! - [`test_moneyness`]: ITM/ATM/OTM behaviour.
//! - [`test_metrics_registry`]: metric-framework wiring.

mod cdx_ig_46;
mod common;

mod test_types;

mod test_greeks;
mod test_implied_vol;
mod test_jump_to_default;
mod test_knockout_convention;
mod test_public_properties;
mod test_recovery01_par_invariance;

mod test_moneyness;

mod test_metrics_registry;

// Bloomberg reconciliation against the public pricing surface.
mod test_bloomberg_cdsw_parity;
mod test_cdx_hy_price_strike;
mod test_cdx_ig_46_cdso_regressions;
mod test_cdx_ig_46_quadrature;
