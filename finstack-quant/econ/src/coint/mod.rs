//! Cointegrating regressions and residual, break and panel tests.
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
