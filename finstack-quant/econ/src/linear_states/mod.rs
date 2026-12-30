//! General linear Gaussian inference, diffuse effects and steady-state prediction.

mod diffuse;
mod inference;
mod riccati;
mod system;

pub(crate) use inference::state_likelihood;
pub use inference::{LinearStateFit, LinearStateSpec, StateInitialization, linear_states};
pub use riccati::{RiccatiFit, RiccatiSpec, riccati};
pub(crate) use system::stationary_covariance;
