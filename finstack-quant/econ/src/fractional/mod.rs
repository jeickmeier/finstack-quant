//! Stationary fractional integration and low-frequency memory estimation.
//! Use parametric ARFIMA for joint short- and long-memory forecasts. The
//! semiparametric tests ask about the low-frequency behavior alone.

mod arfima;
mod memory;
mod prediction;

pub use arfima::{ArfimaFit, ArfimaFixed, ArfimaMethod, ArfimaSpec, arfima};
pub use memory::{MemoryMethod, MemoryTestFit, MemoryTestSpec, memory_test};
