//! Nonparametric dynamic factor extraction, filtering and nowcasts.
//!
//! Estimate spectral projections on the selected window, then recover common
//! levels from observed cells and their lags. Two-sided filters use the
//! completed window, so they can incorporate later observations.
mod choice;
mod estimation;
mod projection;
mod spectral;
mod structural;
mod types;

pub use estimation::generalized_factors;
pub use types::{
    DynamicRankFit, DynamicRankSpec, GeneralizedFactorsFit, GeneralizedFactorsSpec,
    GeneralizedSpectrum, SingularBlockVar,
};
