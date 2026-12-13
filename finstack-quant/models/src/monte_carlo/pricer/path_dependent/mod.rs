//! Generic path-dependent option pricer with event scheduling.
//!
//! Handles payoffs that depend on the entire price path (Asians, barriers, lookbacks)
//! with flexible event scheduling.

mod asian;
mod config;
mod lrm;
mod pricer;
mod sobol_bridge;
#[cfg(test)]
mod tests;

pub use asian::{AsianFixing, AsianMcSettings};
pub use config::{PathDependentPricerConfig, SobolConstruction, SobolProfile};
pub use pricer::PathDependentPricer;
