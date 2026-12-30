//! Score-based covariance for quantile and resistant linear fits.
//!
//! Use [`crate::resistant()`] to downweight large residuals, or
//! [`crate::quantile_inference()`] to target a particular conditional quantile. Both
//! take complete, row-major samples with an optional leading constant.

mod common;
mod quantiles;
mod robust;

pub use quantiles::{
    QuantileInference, QuantileInferenceFit, QuantileInferenceSpec, QuantileSolver,
    quantile_inference,
};
pub use robust::{ResistantFit, ResistantMethod, ResistantSpec, resistant};
