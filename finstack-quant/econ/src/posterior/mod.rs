//! Conditional latent paths and stochastic volatility.
//!
//! Use [`crate::simulation_smoother()`] for conditional Gaussian paths with
//! known parameters and [`crate::stochastic_volatility()`] for latent log
//! variance with parameter uncertainty. Both use equal-length chains
//! and [`crate::DrawSummary`] diagnostics.
mod draws;
mod mixture;
mod smoother;
mod volatility;

pub(crate) use draws::Summary;
pub use draws::{DrawSummary, SamplingChain, SamplingSpec};
pub(crate) use mixture::sample_volatility;
pub(crate) use smoother::sample_states;
pub use smoother::{SimulationSmootherFit, SimulationSmootherSpec, simulation_smoother};
pub use volatility::{
    StochasticVolatilityFit, StochasticVolatilitySpec, VolatilityPrior, stochastic_volatility,
};
