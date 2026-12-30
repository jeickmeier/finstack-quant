//! Reduced-form VAR diagnostics, predictive refitting and conditioning.
//!
//! Use [`crate::var_analysis()`] to inspect dynamics at a specified lag order.
//! Conditional forecasts and bootstrap intervals answer different questions and share
//! the same unrestricted fit.
mod analysis;
mod bootstrap;
mod conditions;

pub use analysis::{VarAnalysisFit, VarAnalysisSpec, VarDiagnostic, var_analysis};
pub use bootstrap::{VarBootstrap, VarBootstrapSpec};
pub(crate) use bootstrap::{center_residuals, kilian_adjust, kilian_bias, resample_var};
pub use conditions::{VarConditionalPath, VarConditions, VarRestriction};
