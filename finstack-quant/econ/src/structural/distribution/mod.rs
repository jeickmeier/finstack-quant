//! Cross-sectional density compression, local distribution dynamics and aggregate forecast laws.
//!
//! Density matching and recursive forecast audits can run independently of
//! a household solve. Reiter projections and Krusell–Smith forecasts start
//! from the same stationary household contract and use distinct dynamics.
mod density;
mod forecast;
mod projection;
mod study;
mod types;

pub use study::aggregate_law;
pub use types::{AggregateLawFit, AggregateLawSpec, ForecastAudit, WealthDensity};
