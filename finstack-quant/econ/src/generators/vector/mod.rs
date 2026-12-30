//! Multivariate generators and analytic population targets.
//! Vector laws set response and shock order. Panel paths stack units
//! within a date, whereas single-system histories stack variables only.

mod design;
mod run;
mod shocks;
mod system;

pub use design::*;
pub(super) use run::{layout, simulate};
