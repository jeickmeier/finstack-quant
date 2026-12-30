//! Aligned residual, normality and distribution diagnostics.
//!
//! Use regression diagnostics for a particular restriction or serial
//! pattern, normality for several variables on common rows, and goodness
//! of fit for one continuous sample with a fixed or estimated null.

mod goodness;
mod normal;
mod regression;

pub(crate) use goodness::edf;
pub use goodness::{
    GoodnessDistribution, GoodnessFit, GoodnessSpec, GoodnessTest, goodness_of_fit,
};
pub use normal::{NormalityFit, NormalitySpec, NormalityTest, normality};
pub use regression::{
    DiagnosticFit, DiagnosticLaw, DiagnosticSpec, DiagnosticTest, regression_diagnostic,
};
