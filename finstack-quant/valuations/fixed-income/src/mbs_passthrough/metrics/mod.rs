//! Agency MBS risk metrics.
//!
//! This module provides MBS-specific risk metrics under Rec 14:
//!
//! - **OAS (Option-Adjusted Spread)**: Monte Carlo Hull-White OAS with dated
//!   conditional-forward refinancing response, survival-exponent prepayment
//!   scaling, antithetic pairing, ACT/365F settlement clock, explicit solver
//!   controls, and price standard-error diagnostics (semiannual default per
//!   Decision #17A).
//! - **Frozen-Strip Z-Spread**: Deterministic frozen-prepayment spread
//!   companion on native discount factors and curve clock.
//! - **Effective Duration & Convexity**: Two-sided parallel rate risk using
//!   Rec 14 §2's survival-exponent law and §3's dated fixed-tenor forward proxy.
//! - **Bucketed DV01**: Key-rate bucketed interest-rate sensitivities via
//!   `UnifiedDv01Calculator` with per-month dated forward-proxy rebuild.

#[doc(hidden)]
pub mod duration;
pub mod mc_oas;
mod register;
#[cfg(test)]
mod tests;

pub(crate) use mc_oas::{McOasConfig, calculate_mc_oas};
#[cfg(test)]
use register::OasCalculator;
pub(crate) use register::register_mbs_passthrough_metrics;
