//! Serialization module integration tests.
//!
//! This test suite verifies:
//! - Wire format stability
//! - Roundtrip serialization correctness
//!
//! # Test Organization
//!
//! - [`wire_format`]: Wire format stability tests
//! - [`roundtrip`]: Roundtrip serialization tests for various types

mod roundtrip;
mod wire_format;
