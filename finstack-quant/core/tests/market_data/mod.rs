//! Market data module integration tests.
//!
//! This test suite verifies market data types and functionality:
//! - Term structure curves (discount, forward, hazard, inflation, base correlation)
//! - MarketContext container
//! - Bump infrastructure
//! - FX providers
//! - Scalar time series and dividends
//! - Credit index data
//! - Volatility surfaces
//!
//! # Test Organization
//!
//! - `test_helpers`: Shared test utilities
//! - `curves/`: Term structure curve tests
//! - `surfaces/`: Volatility surface tests
//! - `context`: MarketContext container tests
//! - `context_bumps`: Ordered shocks, failure atomicity and temporary bumps
//! - `bumps`: Bump infrastructure tests
//! - `fx`: FX provider tests
//! - `scalars`: Scalar time series and dividend tests
//! - `credit_index`: Credit index data tests
//! - `serde`: Cross-cutting serialization tests

// Test helpers shared across modules
mod test_helpers;

// Term structure curves
mod curves;

// Volatility surfaces
mod surfaces;

// Market context
mod context;
mod context_bumps;

// Bump infrastructure
mod bumps;

mod lifecycle;

// FX providers
mod fx;

// Scalar types (time series, dividends)
mod scalars;

// Credit index data
mod credit_index;

// Serialization tests
#[path = "serde.rs"]
mod market_data_serde;

// Hierarchy tests
mod hierarchy;
pub(crate) mod hierarchy_json;

mod quote_diffs;
