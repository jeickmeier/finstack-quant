//! Calendar-aligned panel covariance, feasible AR(1) and transformed IV.
//!
//! [`crate::panel_errors()`] models dependence in an exogenous equation.
//! [`crate::panel_iv()`] instead transforms regressors and instruments jointly
//! for endogenous predictors. Both use integer date keys to identify adjacent
//! observations within each unit.

mod estimation;
mod iv;

pub use estimation::{PanelAr, PanelCovariance, PanelErrorsFit, PanelErrorsSpec, panel_errors};
pub use iv::{PanelIvFit, PanelIvMethod, PanelIvSpec, panel_iv};
