//! Dated cross-sectional research with exact-lag inference on date averages.

mod forward;
mod study;

pub use forward::{
    ForwardReturns, ForwardRow, ForwardSpec, ReturnRelease, SignalExclusion, SignalRelease,
    forward_returns,
};
pub use study::{
    DateMean, FamaMacBethDate, FamaMacBethDelay, FamaMacBethFit, FamaMacBethSpec, SignalDate,
    SignalDelay, SignalSpec, SignalStudy, fama_macbeth, signal_study,
};
