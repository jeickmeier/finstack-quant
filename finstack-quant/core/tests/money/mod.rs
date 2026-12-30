//! Money and currency types integration tests.
//!
//! This test suite verifies correctness for:
//! - Money type operations and currency safety
//! - FX provider implementations
//! - Rounding contexts
//! - Currency parsing and cross-currency rejection
//!
//! # Test Organization
//!
//! - `money_fx`: FX conversion tests
//! - `rounding`: Rounding context tests
//! - `currency`: Currency parsing and cross-currency rejection

mod currency;

mod money_fx;

mod rounding;
