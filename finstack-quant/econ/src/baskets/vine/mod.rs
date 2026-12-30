//! Ordered C-vines with the target as the last leaf.

mod gaussian;
mod margins;
mod mixed;
mod pair;

pub use gaussian::{VineFit, vine_scores};
use margins::margins;
pub use mixed::{MixedVineFit, VineEdge, VineFamily, VineSelection, VineSpec, mixed_vine};
