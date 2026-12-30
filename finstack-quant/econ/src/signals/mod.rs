//! Dated cross-sectional research with exact-lag inference on date averages.
//!
//! Build a common panel with [`crate::forward_returns()`]. [`crate::signal_study()`] sorts
//! on a single predictor while [`crate::fama_macbeth()`] jointly prices all predictors.
//! Both retain the decision date as the time index and split the sample by entry delay.

pub(crate) mod forward;
pub(crate) mod study;

pub use forward::{
    ForwardReturns, ForwardRow, ForwardSpec, ReturnRelease, SignalExclusion, SignalRelease,
    forward_returns,
};
pub use study::{
    DateMean, FamaMacBethDate, FamaMacBethDelay, FamaMacBethFit, FamaMacBethSpec, SignalDate,
    SignalDelay, SignalSpec, SignalStudy, fama_macbeth, signal_study,
};
