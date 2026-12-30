//! Multivariate generators and analytic population targets.

mod design;
mod run;
mod shocks;
mod system;

pub use design::*;
pub(super) use run::{layout, simulate};
