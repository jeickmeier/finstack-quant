//! Dated policy interventions with labelled causal responses.
mod adapters;
mod bank;
mod kernel;
mod moments;
mod study;
mod types;

pub use study::counterfactual;
pub use types::*;
