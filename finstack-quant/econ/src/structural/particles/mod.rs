//! Sequential inference for pruned structural policies.
//!
//! A cloud filters states under one calibration. SMC² and tempering weight
//! multiple clouds on a finite prior. For continuous priors under a linear
//! policy, use [`crate::estimate_model()`] instead.

pub(crate) mod filter;
mod sampling;
mod types;

pub use sampling::{particle_filter, smc_squared, tempered_smc};
pub use types::{ParticleFit, ParticleModel, ParticleSpec, ParticleStage};
