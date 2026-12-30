//! Strong structural vector ARMA estimation and innovation diagnostics.
//!
//! [`crate::svarma()`] compares spectral factors under strong innovation
//! assumptions. [`crate::fundamentalness()`] instead starts with supplied
//! Wold innovations and asks whether outside information or nonlinear
//! serial dependence reveals remaining predictability.
mod diagnostics;
mod estimation;
mod filter;
mod model;

pub use diagnostics::{FundamentalnessFit, FundamentalnessSpec, InformationTest, fundamentalness};
pub use model::{SvarmaClass, SvarmaFit, SvarmaMethod, SvarmaRegime, SvarmaSpec, svarma};
