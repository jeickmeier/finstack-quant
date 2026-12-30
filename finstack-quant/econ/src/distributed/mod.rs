//! Conditional levels relationships and mixed-frequency distributed lags.
//!
//! Use [`crate::ardl_bounds()`] for equal-frequency levels and a joint test of
//! the long-run relation. Use [`crate::midas()`] to associate each
//! low-frequency observation with a high-frequency endpoint and an explicit
//! release calendar.

mod bounds;
mod critical;
mod inference;
pub(crate) mod lags;
mod midas;

pub use bounds::{
    ArdlBoundsFit, ArdlBoundsSpec, ArdlCandidate, ArdlCase, ArdlCriterion, ArdlSymmetry,
    DistributedOrder, ardl_bounds,
};
pub use inference::{ArdlBoundTest, ArdlDecision, ArdlReference};
pub use midas::{
    MidasDriver, MidasFit, MidasLagFit, MidasPeriod, MidasRelease, MidasSpec, MidasWeight, midas,
};
