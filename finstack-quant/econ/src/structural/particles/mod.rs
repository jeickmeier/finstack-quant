//! Sequential inference for pruned structural policies.

pub(crate) mod filter;
mod sampling;
mod types;

pub use sampling::{particle_filter, smc_squared, tempered_smc};
pub use types::{ParticleFit, ParticleModel, ParticleSpec, ParticleStage};
