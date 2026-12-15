//! Stationarity, variance scaling and AR(1) persistence of equally spaced levels.

mod interval;
mod statistics;

pub use interval::{HalfLifeInterval, HalfLifeSpec, half_life_interval};
pub use statistics::{
    KpssBound, KpssRegression, KpssSpec, KpssTest, OuFit, VarianceRatio, VarianceRatioTest, kpss,
    ou_fit, variance_ratio,
};
