//! Strong structural vector ARMA estimation and innovation diagnostics.
mod diagnostics;
mod estimation;
mod filter;
mod model;

pub use diagnostics::{FundamentalnessFit, FundamentalnessSpec, InformationTest, fundamentalness};
pub use model::{SvarmaClass, SvarmaFit, SvarmaMethod, SvarmaRegime, SvarmaSpec, svarma};
