//! Nonparametric dynamic factor extraction, filtering and nowcasts.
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
