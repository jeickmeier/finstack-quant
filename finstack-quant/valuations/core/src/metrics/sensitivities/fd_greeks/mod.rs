//! Generic finite difference greek calculators for equity instruments.
//!
//! Provides reusable implementations of Delta, Gamma, and Vega calculators
//! that work with any instrument implementing the required traits.
//!
//! This eliminates code duplication across exotic options (AsianOption, Autocallable,
//! BarrierOption, LookbackOption, etc.) that all use the same finite difference pattern.
//!
//! # Numerical Stability
//!
//! These calculators implement guards against numerical instability:
//! - **Represented spot nodes**: Validates `0 < bump_fraction < 1` and distinct
//!   ordered represented nodes `0 < S- < S0 < S+` with no absolute bump floor.
//! - **Common random numbers (CRN)**: For Monte Carlo priced instruments, all bump
//!   scenarios use the same seed ("greeks_crn") to ensure variance reduction and
//!   stable finite differences.
//! - **Non-positive spot validation**: Returns an error if spot price is non-positive.

pub(crate) mod bump;
mod first_order;
mod second_order;
#[cfg(test)]
mod tests;

pub use first_order::{GenericFdDelta, GenericFdVega};
pub use second_order::{GenericFdGamma, GenericFdVanna, GenericFdVolga};

#[cfg(test)]
use bump::{effective_spot_bump, validate_spot};
