//! General linear Gaussian inference, diffuse effects and steady-state prediction.
//! The system uses one regular date grid. Initial effects act before the
//! first observation. Current measurement noise can be correlated with the
//! shock entering the following transition.

mod diffuse;
mod inference;
mod riccati;
mod system;

pub(crate) use inference::state_likelihood;
pub use inference::{LinearStateFit, LinearStateSpec, StateInitialization, linear_states};
pub use riccati::{RiccatiFit, RiccatiSpec, riccati};
pub(crate) use system::stationary_covariance;
