//! Switching regressions and time-varying exposures on consecutive observations.

mod dynamic;
mod regime;
mod threshold;

use regime::lagged;

pub(crate) use dynamic::{dynamic_regression_example, fitted_regression_example};
pub(crate) use regime::regime_example;
pub(crate) use threshold::threshold_example;

pub use dynamic::{DynamicRegressionFit, DynamicRegressionSpec, dynamic_regression};
pub use regime::{RegimeFit, RegimeSpec, regime};
pub use threshold::{ThresholdFit, ThresholdSpec, threshold};

#[cfg(test)]
mod tests;
