//! Residual diagnostics and fitted marginal and switching distributions.

mod arch;
mod distribution;
mod regime;
mod standardize;

pub use arch::{ArchLmSpec, ArchLmTest, arch_lm};
pub use distribution::{DistributionFamily, DistributionFit, DistributionSpec, distribution_fit};
pub use regime::{MarkovFit, markov_switching};
