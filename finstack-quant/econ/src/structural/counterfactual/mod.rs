//! Dated policy interventions with labelled causal responses.
//!
//! Each source supplies a common response matrix. The projection kernel
//! chooses one intervention across all weighted support points. Intervals,
//! second moments and subsequent revisions use that same dated menu.
mod adapters;
mod bank;
mod kernel;
mod moments;
mod study;
mod types;

pub use study::counterfactual;
pub use types::*;
