//! Reduced-form VAR diagnostics, predictive refitting and conditioning.
mod analysis;
mod bootstrap;
mod conditions;

pub use analysis::{VarAnalysisFit, VarAnalysisSpec, VarDiagnostic, var_analysis};
pub use bootstrap::{VarBootstrap, VarBootstrapSpec};
pub(crate) use bootstrap::{center_residuals, kilian_adjust, kilian_bias, resample_var};
pub use conditions::{VarConditionalPath, VarConditions, VarRestriction};
