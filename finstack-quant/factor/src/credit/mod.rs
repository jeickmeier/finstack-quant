//! Credit factor hierarchy artifacts, calibration, and decomposition.

pub mod calibration;
pub mod decomposition;
/// Canonical names of the generic and bucket credit factors.
pub(crate) mod factor_id;
mod forecast;
pub mod hierarchy;
mod peel;
mod tables;
/// Decimal-spread input convention and bp conversion.
mod units;

pub use forecast::FactorCovarianceForecast;
