//! Money and currency types integration tests.
//!
//! This test suite verifies correctness for:
//! - Money type operations and currency safety
//! - FX provider implementations
//! - Rounding contexts
//!
//! # Test Organization
//!
//! - `money_fx`: FX conversion tests
//! - `rounding`: Rounding context tests

mod money_fx;

mod rounding;
