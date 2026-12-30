//! Relative-value formation, frozen hedge evaluation and signal timing.

mod formation;
mod grid;
mod nonlinear;
mod partial;
mod passage;
mod sparse;
mod vine;

use formation::{BasketProjection, dimensions, direction, project_basket};
pub use formation::{
    band_positions, basket_spread, least_predictable_basket, pair_distances, rolling_spread_scores,
    spread_scores,
};
pub(crate) use formation::{score, spread_scale};
pub use grid::{BasketExposure, BasketFit, BasketSpec, BasketTurnover, constrained_basket};
pub use nonlinear::{ClusterFit, kernel_residuals, pair_clusters};
pub use partial::{PartialFit, partial_cointegration};
pub use passage::{OuBands, ou_passage, ou_thresholds};
pub use sparse::{SparseFit, SparseSearch, SparseSpec, sparse_basket};
pub use vine::{
    MixedVineFit, VineEdge, VineFamily, VineFit, VineSelection, VineSpec, mixed_vine, vine_scores,
};
