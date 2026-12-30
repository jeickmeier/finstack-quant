//! Post-estimation reports with immutable call-local settings.
//!
//! Each model supplies equations, ordered terms and any supported interval
//! families. Table validation precedes formatting so numeric exports and
//! rounded presentations share a common row order.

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
