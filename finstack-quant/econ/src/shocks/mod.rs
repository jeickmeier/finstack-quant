//! VAR responses, finite forecast-error spectra, historical attribution and bands.
//!
//! [`crate::identify()`] selects a structural factor. [`crate::shocks()`]
//! then evaluates structural and generalized paths on the same reduced
//! form. Historical attribution requires a full history, while impulse
//! and variance responses can use fixed parameters alone.

mod accounting;
mod inference;
mod model;
mod paths;
mod theory;

pub(crate) use accounting::reconstruct;
pub use model::{
    ShockAccounting, ShockEvent, ShockFit, ShockFrequency, ShockHistory, ShockInference,
    ShockIntervals, ShockResampling, ShockScale, ShockSource, ShockSpec,
};
pub use paths::shocks;
