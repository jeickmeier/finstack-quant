//! Switching regressions and time-varying exposures on consecutive observations.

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
