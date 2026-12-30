//! Aligned residual, normality and distribution diagnostics.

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
