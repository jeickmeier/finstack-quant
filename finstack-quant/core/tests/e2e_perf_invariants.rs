//! End-to-end invariant test suite for `finstack-quant-core` across all 8 core feature areas
//! (FA1–FA8) and all 4 test tiers:
//!
//! - [`tier1_features`]: Isolated happy-path feature & tight mathematical/exact invariant tests.
//! - [`tier2_boundaries`]: Boundary, corner-case, extreme-domain, and negative/error-handling tests.
//! - [`tier3_combinations`]: Pairwise cross-feature combination tests sharing state/data flow.
//! - [`tier4_workloads`]: Realistic end-user multi-stage financial/quantitative pipelines.
//!
//! All tests are strictly opaque-box and invoke only public `finstack_quant_core` APIs.

#[path = "e2e_perf_invariants/tier1_features.rs"]
mod tier1_features;
#[path = "e2e_perf_invariants/tier2_boundaries.rs"]
mod tier2_boundaries;
#[path = "e2e_perf_invariants/tier3_combinations.rs"]
mod tier3_combinations;
#[path = "e2e_perf_invariants/tier4_workloads.rs"]
mod tier4_workloads;
