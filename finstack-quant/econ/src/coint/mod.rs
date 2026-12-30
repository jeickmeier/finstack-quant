//! Cointegrating regressions and residual, break and panel tests.
//!
//! Use [`crate::cointegrating_regression()`] for long-run estimates,
//! [`crate::residual_cointegration()`] for diagnostic tests and
//! [`crate::panel_cointegration()`] for balanced units. The null differs across
//! diagnostics. Read the reported calibration and tail before interpreting a probability.

mod common;
mod estimation;
mod panel;
mod panel_diagnostics;
mod residual;

pub use common::{CointBootstrap, CointData};
pub use estimation::{
    CointEstimator, CointegratingFit, CointegratingSpec, cointegrating_regression,
};
pub use panel::{PanelCointFit, PanelCointMethod, PanelCointSpec, panel_cointegration};
pub use residual::{
    CointBreak, CointDiagnostic, CointShift, ResidualCointFit, ResidualCointSpec,
    residual_cointegration,
};
