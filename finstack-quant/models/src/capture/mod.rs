//! Optional, observation-only diagnostics of the numerical base valuation.
//!
//! The registry scopes a request to a single synchronous price. Kernels read
//! it before dispatching parallel work and merge observations on the calling
//! thread. Direct engines can also use the recorders without the registry.
mod contract;
mod distribution;
mod paths;
mod request;
mod scope;
mod tables;
mod tree;

pub use contract::{CaptureRequest, PricingCapture};
pub use distribution::DistributionSummary;
pub use paths::{
    CapturedCashflow, CapturedPath, FactorDescriptor, PathDataset, PathRecorder, PricingEvent,
};
pub use request::{CaptureBudget, PathMode, PathRequest, PathSelection};
pub(crate) use request::{charge_capacity, over_budget};
#[doc(hidden)]
pub use scope::enter_direct_price;
pub use scope::{
    path_request, publish, publish_event, publish_tree, streaming, tree_window, update_tree,
    with_capture, with_capture_leg, with_path_chunks, without_capture,
};
pub use tree::{TreeDataset, TreeEdge, TreeNode, TreeRecorder, TreeWindow};

#[cfg(test)]
mod tests;
