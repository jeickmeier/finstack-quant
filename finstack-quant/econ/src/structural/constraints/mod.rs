//! Dated transition paths and constrained structural optimization.
//!
//! Use [`crate::transition_path()`] to impose limits on an equilibrium over dates and
//! [`crate::constrained_minimum()`] to put intervals on decisions or objective
//! constraints. Their multipliers refer to different residuals.

mod band;
mod minimum;
mod path;
mod types;

pub use minimum::{MinimumBound, MinimumConstraint, MinimumFit, MinimumSpec, constrained_minimum};
pub use path::transition_path;
pub use types::{
    TransitionBound, TransitionFit, TransitionMethod, TransitionShock, TransitionSpec,
};
