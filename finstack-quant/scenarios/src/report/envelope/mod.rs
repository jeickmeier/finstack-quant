//! Checked application snapshots and elective, same-build replay.

mod snapshot;
#[cfg(test)]
mod transitions;
mod verification;

pub(crate) use snapshot::ReplayInputs;
pub use snapshot::{ApplicationEnvelope, ApplicationEnvelopeError, ApplicationResult};
