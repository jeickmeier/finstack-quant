//! Shock recovery and population VAR diagnostics.
//!
//! Start with [`crate::recoverability()`] to assess which policy innovations a
//! measurement set reveals. Additional leads can improve inference even when
//! contemporaneous measurements omit shocks.

mod analysis;
mod projection;
mod system;
mod types;

pub use analysis::recoverability;
pub use types::*;
