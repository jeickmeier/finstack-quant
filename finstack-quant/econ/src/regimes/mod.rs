//! Nonlinear autoregressive estimation, inference and recursive forecasting.
//!
//! Use [`crate::threshold_test()`] for a discrete split and
//! [`crate::smooth_transition()`] for a continuously changing regression
//! weight. Both keep fitted parameters fixed when bootstrapping future paths.

mod forecast;
mod smooth;
mod threshold;

pub use forecast::{RegimeForecast, RegimeForecastSpec};
pub use smooth::{
    SmoothTransitionFit, SmoothTransitionSpec, TransitionFamily, TransitionTest, smooth_transition,
};
pub use threshold::{ThresholdCell, ThresholdTestFit, ThresholdTestSpec, threshold_test};
