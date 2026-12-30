//! Regression stability and asymmetric adjustment.

pub(crate) mod asymmetric;
mod breaks;
pub(crate) use breaks::{BreakAnalysis, analyze, segmentation, validate};

pub use asymmetric::{NardlFit, NardlResponse, NardlSpec, nardl};
pub use breaks::{BreakAlarm, BreaksFit, BreaksSpec, breaks};

#[cfg(test)]
mod tests;
