//! Typed rates instruments: `InterestRateSwap`, `Swaption` and `CapFloor`.
//!
//! Mirrors the `PyBond` pattern in `instruments.rs`: frozen wrappers with one
//! getter per public Rust field, the serde surface (`to_json` / `from_json` /
//! pickle / `to_dict`), `price` / `metric` through the canonical pricer, and
//! consuming builders that wrap the Rust `FinancialBuilder` output one setter
//! for one setter.

mod cap_floor;
mod swap;
mod swaption;

pub use cap_floor::{PyCapFloor, PyCapFloorBuilder};
pub use swap::{PyInterestRateSwap, PyInterestRateSwapBuilder};
pub use swaption::{PySwaption, PySwaptionBuilder};
