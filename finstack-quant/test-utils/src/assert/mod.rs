//! Lightweight panicking float assertions shared across workspace test trees.
//!
//! General assertions use [`crate::golden::Tolerance`]. The risk predicates
//! compare binary64 results against exact decimal limits for cross-host
//! qualification of Sharpe and volatility.
//!
//! # Examples
//!
//! ```
//! use finstack_quant_test_utils::assert::{approx_eq, in_range, relative_eq};
//!
//! approx_eq(1.00005, 1.0, 1e-3, "price");
//! relative_eq(100.4, 100.0, 0.01, "yield"); // 0.4% relative error, 1% tolerance
//! in_range(0.5, 0.0, 1.0, "probability");
//! ```

mod contains;
mod float;
mod risk;

pub use contains::{contains, contains_eps};
pub use float::{approx_eq, in_range, relative_eq};
pub use risk::{matches_risk, matches_risk_abs, matches_risk_rel};

#[cfg(test)]
mod tests;
