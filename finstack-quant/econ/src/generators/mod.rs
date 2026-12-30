//! Reproducible economic data-generating processes.
mod cross;
mod engine;
mod factor;
mod panel;
mod time;
mod types;
mod vector;

use engine::{Budget, Layout, Simulation, invalid};
pub use engine::{generate_batch, generate_sample};
pub use time::*;
pub use types::*;
pub use vector::*;
