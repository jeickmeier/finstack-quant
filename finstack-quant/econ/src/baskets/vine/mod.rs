//! Ordered C-vines with the target as the last leaf.
//!
//! Both estimators freeze marginal ranks and conditional dependence on the training prefix.
//! Each later row supplies contemporaneous conditioning variables and a target whose
//! conditional percentile is scored.

mod gaussian;
mod margins;
mod mixed;
mod pair;

pub use gaussian::{VineFit, vine_scores};
use margins::margins;
pub use mixed::{MixedVineFit, VineEdge, VineFamily, VineSelection, VineSpec, mixed_vine};
