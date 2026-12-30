//! Symmetric Taylor policies for stochastic structural systems.

mod algebra;
mod derivatives;
mod path;
mod simulation;
mod types;

pub(crate) use path::{PrunedPolicy, PrunedState};
pub use simulation::perturbation;
pub use types::{PerturbationFit, PerturbationSpec};
