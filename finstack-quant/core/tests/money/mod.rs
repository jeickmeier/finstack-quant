//! Money and currency types integration tests.
//!
//! This test suite verifies correctness for:
//! - Money type operations and currency safety
//! - FX provider implementations
//! - Rounding contexts
//! - The supported currency catalogue against the pinned SIX ISO 4217 lists
//!
//! # Test Organization
//!
//! - `money_fx`: FX conversion tests
//! - `rounding`: Rounding context tests
//! - `iso_4217_six`: Currency identity and metadata against SIX List One/Three

mod iso_4217_six;

mod money_fx;

mod rounding;
