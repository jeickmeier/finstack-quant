//! Balanced panel root tests with Gaussian null calibration.
//!
//! Choose the null before comparing p-values. Hadri tests stationarity, PANIC
//! tests idiosyncratic unit roots and the remaining methods test unit roots in
//! levels. [`crate::panel_roots()`] reports the rejection tail for each
//! choice.

mod estimation;
mod factors;
mod statistics;

pub use estimation::{
    PanelRootCalibration, PanelRootFit, PanelRootMethod, PanelRootNull, PanelRootReference,
    PanelRootSpec, PanelRootTail, panel_roots,
};
