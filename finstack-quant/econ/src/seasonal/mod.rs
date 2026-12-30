//! Monthly and quarterly regression adjustment, filtering and revision analysis.
//!
//! [`crate::seasonal_adjustment()`] estimates the regression and extracts
//! components. Use [`crate::seasonal_reconstruction()`] to recombine supplied
//! components directly under additive or multiplicative identities.

mod adjust;
mod calendar;
mod components;
mod seats;
mod types;
mod x11;

pub use adjust::seasonal_adjustment;
pub use components::seasonal_reconstruction;
pub use types::{
    SeasonalCalendar, SeasonalChoice, SeasonalComponents, SeasonalDetection, SeasonalFit,
    SeasonalIntervention, SeasonalKind, SeasonalMethod, SeasonalReconstructionSpec,
    SeasonalRevision, SeasonalScale, SeasonalSpec, SeasonalTransform, X11Diagnostics, X11Spec,
};
