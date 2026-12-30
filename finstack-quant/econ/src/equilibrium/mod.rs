//! Rank choice, restricted Gaussian systems and structural common trends.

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
