//! Time-series designs with fixed or reproducible independent normal inputs.
//! Validation fixes the width of each draw. The recursions start at the
//! first simulated date, before the retained sample and its observation mask.

mod design;
mod pairs;
mod process;
mod validate;

use super::{Budget, Layout, Simulation, invalid};
pub use design::*;
pub(super) use process::simulate;
pub(super) use validate::layout;
