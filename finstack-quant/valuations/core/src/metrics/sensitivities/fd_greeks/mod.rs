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
//! - **Common random numbers (CRN)**: For Monte Carlo priced instruments,
//!   configured seed scenarios are preserved and unset scenarios bind an
//!   explicit CRN scenario across all bump nodes. Instruments implementing
//!   `Instrument::paired_mc_spot_greek` reuse `models::monte_carlo::greeks`
//!   to publish paired means and Student-t 95% confidence bounds.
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
