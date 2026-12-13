//! Solving one problem: the checked penalized normal equations, the robust
//! residual scale, and the reweighting loop over them.

mod irls;
#[cfg(test)]
mod qp;
mod scale;
mod system;

pub(crate) use irls::solve_problem;
pub(crate) use system::{Block, System};
