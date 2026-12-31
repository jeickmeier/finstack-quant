//! Comprehensive IR Future instrument test suite.
//!
//! Organized into logical modules covering:
//! - Construction and builders
//! - Pricing scenarios
//! - Metrics (PV, DV01, Theta, Bucketed DV01)
//! - Edge cases and error handling
//! - Market standard validations

mod test_construction;
mod test_contract;
mod test_convexity;
mod test_edge_cases;
mod test_market_standard;
mod test_metrics;
mod test_pricing;
mod test_qualification;
mod test_reference_compounding;
mod utils;
