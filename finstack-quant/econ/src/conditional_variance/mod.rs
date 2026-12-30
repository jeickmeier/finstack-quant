//! Univariate conditional variance estimation, prediction and diagnostics.
//!
//! Use [`crate::conditional_variance()`] for user-specified starting states,
//! fixed coefficients, higher lags or news curves. [`crate::garch()`] instead
//! estimates common first-order models with a sample-based initial variance.

mod density;
mod dynamics;
mod estimation;
mod forecast;
mod model;
mod simulation;
pub(crate) use simulation::{standardize, variance_path};

pub use model::{
    ConditionalVarianceFit, ConditionalVarianceSpec, VarianceEstimation, VarianceInference,
    VarianceLaw, VarianceModel, conditional_variance,
};
