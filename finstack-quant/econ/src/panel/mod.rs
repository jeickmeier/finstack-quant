//! Panel samples, fixed effects, and cross-sectional dependence.
//!
//! Use [`crate::sample()`] to select vintages before forming model rows.
//! [`crate::fixed_effects()`] can then prune singletons, so trace observations
//! through both sets of source indices before joining residuals to releases.

pub(crate) mod dependence;
mod fixed_effects;
pub(crate) mod sample;

pub use fixed_effects::{FeFit, FeSpec, PanelIndex, PanelSummary, fixed_effects};
pub(crate) use fixed_effects::{absorb, columns_of, row_major, sorted_rows};
