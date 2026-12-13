//! Solving one cohort: the checked penalized normal equations, the robust
//! residual scale, and the reweighting loop over them.

mod irls;
mod scale;
mod system;

pub(crate) use irls::solve_cohort;
pub(crate) use system::System;
