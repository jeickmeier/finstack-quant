//! Centered rates-credit lattice with checked marginal fits and strict Bernoulli coupling.

pub use band_table::BandTable;

mod band_table;
mod calibration;
mod pricing;
mod sampling;
#[cfg(test)]
mod tests;
mod tree;

pub use tree::{
    HazardFloorSaturation, NodeCoupon, RatesCreditCalibrationTargets, RatesCreditConfig,
    RatesCreditFit, RatesCreditInterval, RatesCreditPathCheckpoint, RatesCreditPathState,
    RatesCreditTree, VarianceRetention,
};
