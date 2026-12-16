//! Residual diagnostics and fitted marginal and switching distributions.

mod arch;
mod distribution;
mod regime;

pub use arch::{ArchLmSpec, ArchLmTest, arch_lm};
pub use distribution::{DistributionFamily, DistributionFit, DistributionSpec, distribution_fit};
pub(crate) use regime::Chain;
pub use regime::{MarkovFit, markov_switching};
