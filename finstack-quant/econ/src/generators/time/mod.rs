//! Time-series designs with fixed or reproducible independent normal inputs.
mod design;
mod pairs;
mod process;
mod validate;

use super::{Budget, Layout, Simulation, invalid};
pub use design::*;
pub(super) use process::simulate;
pub(super) use validate::layout;
