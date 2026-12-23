//! Monte Carlo execution engine and runtime configuration.
//!
//! This module contains the generic simulation loop used throughout the crate.
//! [`McEngine`] combines a [`crate::monte_carlo::traits::RandomStream`], a
//! [`crate::monte_carlo::traits::StochasticProcess`], a compatible
//! [`crate::monte_carlo::traits::Discretization`], and a [`crate::monte_carlo::traits::Payoff`] into
//! discounted Monte Carlo estimates.
//!
//! The engine provides:
//!
//! - reusable serial and parallel path loops
//! - deterministic path-to-stream mapping for reproducibility
//! - online mean / variance estimation via Welford's algorithm
//! - fixed budgets for price and sampling uncertainty
//! - optional path capture for visualization and diagnostics
//! - [`simulate_path_fractional`], a per-path loop that injects pre-generated
//!   fractional noise for rough-volatility schemes the generic engine rejects
//! - built-in antithetic pairing in the generic engine loop
//!
//! # Important Runtime Constraints
//!
//! Several configuration combinations are intentionally rejected at runtime:
//!
//! - estimates require at least two independent observations; each antithetic
//!   pair contributes one observation
//! - parallel execution requires an RNG with deterministic stream splitting
//! - capture identifies the two physical legs of each antithetic group
//! - fixed-size capture retains the lowest ranked physical IDs in ascending ID order
//!
//! # Conventions
//!
//! - `discount_factor` is the present-value multiplier for the payoff horizon
//!   and must be finite and non-negative.
//! - Payoffs produce undiscounted [`finstack_quant_core::money::Money`] amounts in the
//!   requested currency. The engine applies `discount_factor` after each path is
//!   simulated.
//! - Confidence intervals are reported on discounted path values.
//!
//! # References
//!
//! - Online variance accumulation follows
//!   `docs/REFERENCES.md#welford-1962`.
//! - Discounting conventions should be consistent with
//!   `docs/REFERENCES.md#hull-options-futures`.

mod config;
mod fractional;
mod pricing;
mod simulation;

#[cfg(test)]
mod tests;

pub use config::{MAX_CAPTURED_PATHS, MAX_NUM_PATHS, McEngineConfig};
pub use fractional::{
    FractionalBatch, FractionalCapture, FractionalPath, simulate_fractional_batch_philox,
    simulate_path_fractional,
};
pub use pricing::{McEngine, McPricingInputs};

pub(crate) use pricing::{
    DiscountedGroup, PathInputs, PathScratch, adaptive_chunk_size, build_correlation_factor,
    parallel_path_chunks,
};
pub(crate) use simulation::{
    NoiseHook, PathBuffers, PathLoop, fill_shocks, run_path_events, run_path_loop,
};
