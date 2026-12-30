//! Residual diagnostics and fitted marginal and switching distributions.
//!
//! Use [`crate::arch_lm()`] to check dependence in squared residuals before
//! interpreting the independent-observation tests in [`crate::distribution_fit()`].
//! The internal two-state filter supplies likelihoods for [`crate::regime()`].

mod arch;
mod distribution;
mod regime;

pub use arch::{ArchLmSpec, ArchLmTest, arch_lm};
pub use distribution::{DistributionFamily, DistributionFit, DistributionSpec, distribution_fit};
pub(crate) use regime::{Chain, fit_intercept_only};
