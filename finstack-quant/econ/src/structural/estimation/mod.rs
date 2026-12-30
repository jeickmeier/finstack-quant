//! Likelihood, local identification and posterior inference for linearized economies.

mod density;
mod derivatives;
mod evidence;
mod inference;
mod measurements;
mod sampling;
mod tempering;
mod types;

pub use inference::estimate_model;
pub use types::*;
