//! Reproducible economic data-generating processes.
mod cross;
mod engine;
mod factor;
mod panel;
mod time;
mod types;
mod vector;

pub use engine::generate_sample;
use engine::{Layout, Simulation, invalid};
pub use time::*;
pub use types::*;
pub use vector::*;
