//! Recursive utility in an endowment economy with persistent Gaussian risks.
//!
//! [`crate::recursive_utility()`] solves for continuation values and prices assets
//! using the implied discount factors. Growth and inflation inputs use log changes per
//! model period.

mod contract;
mod grid;
mod pricing;
mod solve;

pub use contract::{
    UtilityCurve, UtilityFit, UtilityKernel, UtilityMoments, UtilitySpec, UtilityVolatility,
};
pub use solve::recursive_utility;
