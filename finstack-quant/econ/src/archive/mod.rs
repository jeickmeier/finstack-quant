//! Versioned study persistence, portable byte I/O and typed replay.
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
