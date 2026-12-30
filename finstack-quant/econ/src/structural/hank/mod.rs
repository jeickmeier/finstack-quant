//! Heterogeneous households, sticky prices and a leveraged intermediary.
//!
//! [`crate::hank()`] compares monetary rules under a common sequence of anticipated
//! disturbances. Include quiet dates to examine recovery after the last shock.

mod credit;
mod economy;
mod types;

pub use economy::hank;
pub use types::*;
