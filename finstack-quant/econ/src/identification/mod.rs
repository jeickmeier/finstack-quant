//! Structural impact identification, restrictions and posterior decision summaries.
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
