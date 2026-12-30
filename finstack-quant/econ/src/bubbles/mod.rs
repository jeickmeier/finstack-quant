//! Right-tailed recursive ADF scans and tests of random-walk variance scaling.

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
