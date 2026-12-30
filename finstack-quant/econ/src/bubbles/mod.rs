//! Right-tailed recursive ADF scans and tests of random-walk variance scaling.
//!
//! [`crate::bubble_scan()`] compares recursive regressions to simulated random walks.
//! [`crate::variance_tests()`] compares variance growth across fixed horizons. Both take a
//! critical probability such as 0.95 and return separate global and local evidence.

mod explosive;
mod simulation;
mod variance;

pub use explosive::{
    BubbleCalibration, BubbleEndpoint, BubbleEpisode, BubbleFit, BubbleSpec, bubble_scan,
};
pub use simulation::SimulatedTail;
pub use variance::{
    VarianceHorizon, VarianceTestsFit, VarianceTestsSpec, VarianceWild, WrightRatio, WrightScore,
    variance_tests,
};
