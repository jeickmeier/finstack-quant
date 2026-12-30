//! Location-scale censoring, count and sample-selection regressions.
//!
//! Select the observation mechanism first. Censored outcomes retain the
//! boundary observations, truncated samples exclude them, and sample
//! selection records missing outcomes explicitly. Counts can have different
//! known exposures even when observations share identical predictors.

mod censor;
mod common;
mod counts;
mod heckman;

pub use censor::{CensoredEffect, CensoredFit, CensoredModel, CensoredSpec, censored};
pub use counts::{CountFit, CountModel, CountSpec, DispersionTest, count_regression};
pub use heckman::{HeckmanFit, HeckmanMethod, HeckmanSpec, heckman};
