//! Block PCA, projected factor dynamics and mixed-frequency state models.
//!
//! Choose block PCA for a complete date-by-series matrix. For a ragged
//! publication archive, use a restricted state model and specify which
//! factors each observed series may load on.
mod dynamic;
mod principal;
mod rank;
mod reporting;
mod transition;

pub use dynamic::{FactorMethod, FactorSystemSpec, factor_system};
pub use principal::{
    FactorBlock, FactorForecast, FactorPrediction, FactorResampling, StaticFactorFit,
    StaticFactorSpec, static_factors,
};
pub use rank::FactorRank;
pub(crate) use rank::select_rank;
pub use reporting::FactorSystemFit;
