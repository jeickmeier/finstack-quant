//! Cross-sectional density compression, local distribution dynamics and aggregate forecast laws.
mod density;
mod forecast;
mod projection;
mod study;
mod types;

pub use study::aggregate_law;
pub use types::{AggregateLawFit, AggregateLawSpec, ForecastAudit, WealthDensity};
