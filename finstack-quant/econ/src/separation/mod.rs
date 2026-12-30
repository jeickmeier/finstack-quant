//! Statistical separation of reduced-form innovations using variance or distributional restrictions.
//!
//! Use [`crate::variance_shifts()`] when relative shock variances change
//! across dates. Use [`crate::separate()`] for higher moments, marginal
//! densities, dependence or lagged covariance restrictions. Neither route
//! supplies causal labels. [`crate::shock_tests()`] evaluates supplied
//! components with their estimated directions held fixed.
mod common;
mod dependence;
mod diagonal;
mod estimate;
mod parametric;
mod variance;

pub use dependence::{ShockPair, ShockStatistic, ShockTestsFit, ShockTestsSpec, shock_tests};
pub use estimate::{
    SeparationCovariance, SeparationFit, SeparationMethod, SeparationSpec, SeparationStart,
    separate,
};
pub use variance::{
    VariancePair, VarianceShiftFit, VarianceShiftMethod, VarianceShiftSpec, variance_shifts,
};
