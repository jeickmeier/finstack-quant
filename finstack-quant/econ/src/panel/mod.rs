//! Panel samples, fixed effects, and cross-sectional dependence.

pub(crate) mod dependence;
mod fixed_effects;
pub(crate) mod sample;

pub use fixed_effects::{FeFit, FeSpec, PanelIndex, PanelSummary, fixed_effects};
pub(crate) use fixed_effects::{absorb, columns_of, retained_rows, row_major, sorted_rows};
