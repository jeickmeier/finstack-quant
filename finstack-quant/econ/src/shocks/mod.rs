//! VAR responses, finite forecast-error spectra, historical attribution and bands.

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
