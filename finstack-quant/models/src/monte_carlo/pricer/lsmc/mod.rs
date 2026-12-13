//! Held-out Longstaff–Schwartz pricing of a unit cash-settled GBM option.
//!
//! Training freezes exercise on the exact contractual nodes. Pricing uses
//! disjoint Philox groups. Sampling uncertainty is conditional on that policy.

mod engine;
mod pricer;
mod regression;
#[cfg(test)]
mod tests;
mod types;

pub use engine::ExercisePolicy;
pub use pricer::LsmcPricer;
pub use types::{ExerciseBoundaryPoint, LsmcResult, LsmcSettings};
