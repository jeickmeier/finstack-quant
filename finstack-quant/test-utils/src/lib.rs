//! Shared test utilities for finstack-quant workspace crates.
//!
//! The [`mod@assert`] module compares observed numbers with expected ones, and
//! [`memory`] measures the heap use of one call for the `memory` benches. Golden
//! suites, which compare with external reference values, are loaded by the
//! unpublished `finstack-quant-goldens` crate.

#![forbid(unsafe_code)]
#![warn(clippy::float_cmp)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![doc(test(attr(allow(clippy::expect_used))))]

pub mod assert;
pub mod memory;
