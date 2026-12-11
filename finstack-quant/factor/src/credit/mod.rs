//! Credit factor hierarchy artifacts, calibration, and decomposition.

pub mod calibration;
pub mod decomposition;
mod forecast;
pub mod hierarchy;
mod peel;
mod tables;
/// Decimal-spread input convention and bp conversion.
mod units;

pub use forecast::{FactorCovarianceForecast, VolHorizon};
