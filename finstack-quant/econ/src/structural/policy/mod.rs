//! First-order rational expectations policy functions.
//!
//! Construct a [`crate::PolicySpec`] from dated equations and inspect
//! [`crate::PolicyFit::status`] after [`crate::solve_policy()`]. Several equilibrium
//! classifications have no unique transition matrix.

mod schur;
mod solve;
mod types;

pub use solve::solve_policy;
pub use types::{PolicyFit, PolicyMethod, PolicyRoot, PolicySpec, PolicyStatus};
