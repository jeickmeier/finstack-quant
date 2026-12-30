//! Quantile-specific interactive effects and factor-augmented vector systems.
mod common;
mod factor;
mod gibbs;
mod inference;
mod model;
mod regression;
mod system;
mod variational;

pub use factor::quantile_factors;
pub use model::{
    FactorBlockTest, FactorGrowthFit, FactorGrowthSpec, FactorMeasurement, FactorPanelData,
    FactorQuantileSolver, FactorSmoothingKernel, FactorVarFit, FactorVarMethod, FactorVarPath,
    FactorVarSpec, LoadingSubspaceTest, QuantileFactorRank, QuantileFactorSlice,
    QuantileFactorsFit, QuantileFactorsSpec,
};
pub use system::factor_var;
