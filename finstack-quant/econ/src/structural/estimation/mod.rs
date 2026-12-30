//! Likelihood, local identification and posterior inference for linearized economies.
//!
//! The point fit fixes the parameters used for smoothing and historical
//! contributions. MCMC and adaptive tempering are optional posterior studies
//! reported separately so their draws never replace the point solution.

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
