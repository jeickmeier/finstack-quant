//! Staggered treatment, clean-control projections and TWFE decompositions.

mod adjustment;
mod decomposition;
mod estimation;
mod inference;
mod projections;
mod regression;

pub use decomposition::{BaconFit, BaconPair, BaconSpec, BaconWeight, bacon};
pub use estimation::{
    AdoptionCell, AdoptionEvent, AdoptionFit, AdoptionMethod, AdoptionSpec, CleanProjection,
    ExposureRule, TrendBounds, adoption,
};
