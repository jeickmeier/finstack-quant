//! Serialization Integration Tests
//!
//! Round-trip serialization tests ensuring data integrity:
//!
//! - [`instrument_roundtrip`]: JSON serialization for all instrument types
//! - [`json_loader`]: Instrument envelopes, validation and loading limits
//! - [`result_roundtrip`]: ValuationResult serialization

pub mod instrument_roundtrip;
mod json_loader;
pub mod result_roundtrip;
