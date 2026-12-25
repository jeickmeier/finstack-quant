//! Shared helpers for equity integration tests (also `#[path]`-included by the
//! umbrella crate where cross-family tests need equity builders or direct Greeks).

pub mod greeks;
pub mod options;
pub mod trs;
pub use finstack_quant_valuations_test_support::trs_market;
