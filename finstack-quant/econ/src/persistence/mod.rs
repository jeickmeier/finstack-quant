//! Stationarity, variance scaling and AR(1) persistence of equally spaced levels.
//!
//! Use [`crate::kpss()`] to test a stationary null and [`crate::variance_ratio()`] to
//! assess scaling of changes. For a fitted AR(1), [`crate::half_life_interval()`] measures
//! uncertainty about decay in observation periods. [`crate::ou_fit()`] requires positive
//! stationary persistence for a continuous-time interpretation.

mod interval;
mod statistics;

pub(crate) use interval::half_life_interval_with_fit;
pub use interval::{HalfLifeInterval, HalfLifeSpec, half_life_interval};
pub use statistics::{
    KpssBound, KpssRegression, KpssSpec, KpssTest, OuFit, VarianceRatio, VarianceRatioTest, kpss,
    ou_fit, variance_ratio,
};
