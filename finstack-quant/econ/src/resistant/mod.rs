//! Score-based covariance for quantile and resistant linear fits.

mod common;
mod quantiles;
mod robust;

pub use quantiles::{
    QuantileInference, QuantileInferenceFit, QuantileInferenceSpec, QuantileSolver,
    quantile_inference,
};
pub use robust::{ResistantFit, ResistantMethod, ResistantSpec, resistant};
