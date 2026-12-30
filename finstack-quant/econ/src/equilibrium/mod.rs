//! Rank choice, restricted Gaussian systems and structural common trends.
//! Start with `vecm_system` for diagnostics and forecasts in levels. Use
//! `svec` to identify orthogonal shocks and recover historical contributions.

mod estimate;
mod rank;
mod structural;
mod types;

pub use estimate::vecm_system;
pub use structural::svec;
pub use types::{
    JohansenCase, SvecFit, SvecMethod, SvecSpec, SvecZero, VecmGrangerTest, VecmRank, VecmRankTest,
    VecmRestrictionTest, VecmSystemFit, VecmSystemSpec,
};
