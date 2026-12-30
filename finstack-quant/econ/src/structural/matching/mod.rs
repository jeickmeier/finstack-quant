//! Structural minimum-distance estimation and hierarchical DSGE-VAR inference.
mod common;
mod distance;
mod projection;
mod types;
mod var;

pub use distance::match_model;
pub(crate) use projection::{try_var_projection, var_projection};
pub use types::*;
pub use var::dsge_var;
