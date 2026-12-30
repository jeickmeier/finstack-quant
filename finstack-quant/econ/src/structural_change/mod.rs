//! Regression stability and asymmetric adjustment.
//!
//! [`crate::breaks()`] dates coefficient changes from first-release observations.
//! [`crate::nardl()`] instead estimates asymmetric responses to increases and decreases of
//! quarterly drivers within a single stable equation.

pub(crate) mod asymmetric;
mod breaks;
pub(crate) use breaks::{BreakAnalysis, analyze, segmentation, validate};

pub use asymmetric::{NardlFit, NardlResponse, NardlSpec, nardl};
pub use breaks::{BreakAlarm, BreaksFit, BreaksSpec, breaks};

#[cfg(test)]
mod tests;
