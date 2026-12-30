//! Structural equation models, solution methods, inference and policy analysis.
//!
//! Start with [`crate::ModelSpec`] and [`crate::solve_policy()`] for dated equations.
//! Check the equilibrium classification before interpreting responses from
//! [`crate::dynamics()`] or testing shock recovery with [`crate::recoverability()`].

pub(crate) mod constraints;
pub(crate) mod counterfactual;
pub(crate) mod defaults;
pub(crate) mod distribution;
pub(crate) mod dynamics;
pub(crate) mod estimation;
pub(crate) mod generations;
pub(crate) mod hank;
pub(crate) mod household;
pub(crate) mod information;
pub(crate) mod matching;
pub(crate) mod model;
pub(crate) mod particles;
pub(crate) mod perturb;
pub(crate) mod policy;
pub(crate) mod realization;
pub(crate) mod recovery;
pub(crate) mod utility;
