//! Calibrated stationary, ordinary and seasonal unit-root tests.
//!
//! Choose the null through [`crate::RootMethod`]. KPSS variants test stationarity, HEGY
//! simulates all seasonal roots together and other methods simulate an ordinary unit root.
//! Read each statistic with its own rejection tail.

mod estimate;
mod simulation;
mod spec;

pub use simulation::unit_root;
pub use spec::{
    RootFit, RootLagSearch, RootMethod, RootNull, RootShift, RootSpec, RootStatistic, RootTail,
};
