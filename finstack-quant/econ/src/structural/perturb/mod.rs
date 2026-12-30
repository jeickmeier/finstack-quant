//! Symmetric Taylor policies for stochastic structural systems.
//!
//! [`crate::perturbation()`] extends a first-order solution through degree two or
//! three. The simulated response averages paired differences under common innovations.

mod algebra;
mod derivatives;
mod path;
mod simulation;
mod types;

pub(crate) use path::{PrunedPolicy, PrunedState};
pub use simulation::perturbation;
pub use types::{PerturbationFit, PerturbationSpec};
