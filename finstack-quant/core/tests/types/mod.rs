//! Core financial types integration tests.
//!
//! This test suite verifies correctness for:
//! - Rate types and conversions (Rate, Bps)
//! - Arithmetic operations on rate types
//! - Cross-type conversions
//!
//! # Test Organization
//!
//! - `rates`: Rate type tests (Rate, Bps)
//! - `rating_scales`: Rating scale and registry validation

mod rates;
mod rating_scales;
