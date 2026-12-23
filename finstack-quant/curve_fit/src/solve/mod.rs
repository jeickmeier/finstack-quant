//! Solving one problem: the checked penalized normal equations, the robust
//! residual scale, the reweighting loop over them, and the minimum of a
//! solve under linear rows.

#[cfg(test)]
mod fixtures;
mod irls;
mod qp;
mod scale;
mod system;

pub(crate) use irls::{Fit, ProblemSolve, solve_problem};
pub(crate) use qp::{Refusal, Row, RowValues, dot};
pub(crate) use system::{Block, System};
