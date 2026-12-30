//! Switching regressions and time-varying exposures on consecutive observations.
//!
//! A threshold assigns the equation by an observed trigger, a regime fit
//! infers a hidden two-state chain and a dynamic regression lets coefficients
//! evolve continuously. The three designs share chronological predictor rows.

mod dynamic;
mod regime;
mod threshold;

pub(crate) use regime::lagged;
pub(crate) use threshold::{Split, search};

pub use dynamic::{DynamicRegressionFit, DynamicRegressionSpec, dynamic_regression};
pub use regime::{RegimeFit, RegimeSpec, regime};
pub use threshold::{ThresholdFit, ThresholdSpec, threshold};

#[cfg(test)]
mod tests;
