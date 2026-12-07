//! Full-rank, unweighted least squares with an optional holdings identity.
//!
//! Columns and targets are scaled independently for bounded SVD arithmetic.
//! Holdings constrain the aggregate fitted return; they do not weight the loss.

mod fast;
mod svd;
#[cfg(test)]
mod tests;

pub(crate) use fast::try_fast_multi_factor_fit;
pub use svd::constrained_least_squares;
pub(crate) use svd::normalized_svd_fit;
