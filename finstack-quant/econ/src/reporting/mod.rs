//! Post-estimation reports with immutable call-local settings.
mod distribution;
mod estimates;
mod forecasts;
mod regressions;
mod render;
mod resampled;
mod series;
mod states;
mod systems;
mod tables;
mod types;

pub use estimates::report;
pub use types::*;
