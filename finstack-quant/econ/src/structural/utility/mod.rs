//! Recursive utility in an endowment economy with persistent Gaussian risks.
mod contract;
mod grid;
mod pricing;
mod solve;

pub use contract::{
    UtilityCurve, UtilityFit, UtilityKernel, UtilityMoments, UtilitySpec, UtilityVolatility,
};
pub use solve::recursive_utility;
