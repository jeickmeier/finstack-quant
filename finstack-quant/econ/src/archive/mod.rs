//! Versioned study persistence, portable byte I/O and typed replay.
//!
//! The portable interface exchanges caller-owned FQS1 bytes. Native builds
//! also offer atomic filesystem replacement and an HDF5 exchange wrapper.
//! Neither transport authenticates the producer.

mod bundle;
mod directory;
mod format;
#[cfg(not(target_arch = "wasm32"))]
mod jld2;
mod model;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod types;

pub use bundle::study_archive;
#[cfg(not(target_arch = "wasm32"))]
pub use jld2::StudyContainer;
#[cfg(not(target_arch = "wasm32"))]
pub use native::PendingStudy;
pub use types::*;
