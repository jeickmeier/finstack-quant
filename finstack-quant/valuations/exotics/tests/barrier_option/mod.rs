//! Barrier option test suite.
//!
//! This module organizes tests for barrier option pricing:
//! - Day count basis: Validates correct separation of vol vs discount bases
//! - Pricing: Analytical and Monte Carlo convergence
//! - Barrier types: Up/Down, In/Out combinations

mod boundary_qualification;
mod helpers;
mod test_day_count_basis;
mod theta_observed_state;
