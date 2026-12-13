//! Integration tests for interest rate options.
//!
//! Tests full pricing scenarios with realistic market data and validates
//! market-standard relationships like cap-floor parity.

mod market_scenarios;
mod parity;
mod quantlib_parity;
mod valuation;
