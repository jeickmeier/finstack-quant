//! Structural impact identification, restrictions and posterior decision summaries.
//!
//! Start with [`crate::identify()`] for one reduced form. For historical
//! attribution and forecast-error variances, [`crate::shocks()`] carries
//! the chosen identification through the VAR. Use [`crate::summarize_shocks()`]
//! only once distinct reduced-form draws and their admissible paths have
//! been grouped under the same structural measure.
mod estimate;
mod proxy;
mod restrictions;
mod summary;
mod system;
mod types;

pub use estimate::identify;
pub(crate) use restrictions::zero_rotation;
pub use summary::{ShockDraw, ShockSummaryFit, ShockSummarySpec, summarize_shocks};
pub use types::{
    IdentificationFit, IdentificationMethod, IdentificationSpec, ProxyDiagnostics, ShockRestriction,
};
