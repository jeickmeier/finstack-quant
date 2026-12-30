//! Calibrated stationary, ordinary and seasonal unit-root tests.

mod estimate;
mod simulation;
mod spec;

pub use simulation::unit_root;
pub use spec::{
    RootFit, RootLagSearch, RootMethod, RootNull, RootShift, RootSpec, RootStatistic, RootTail,
};
