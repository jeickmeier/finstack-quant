//! Model declarations, deterministic equilibrium and dated residual derivatives.
//! Postfix expressions lower to indexed, acyclic scalar operations. The same
//! compiled residuals serve steady state, perturbations and transition paths.
mod compiler;
mod declarations;
mod program;
mod solve;
mod tape;

pub use declarations::*;
pub(crate) use program::{CompiledModel, PathDomain, evaluate_objective, tensors};
pub(crate) use solve::linearize;
pub use solve::steady_state;
