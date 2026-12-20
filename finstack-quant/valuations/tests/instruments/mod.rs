//! Instrument integration tests - comprehensive test runner for all instruments
//!
//! This module organizes instrument tests by asset class and product type.

// Common Test Infrastructure

/// Shared parameter and registry contract tests.
///
/// Curve builders, tolerances and the parity helpers come from
/// `finstack_quant_valuations_test_support`.
mod common;
mod compounding_leg_wire_keys;
mod coupon_strike_inflation_wire_keys;
mod credit_wire_keys;
mod dates_calendars_wire_keys;
mod exotic_payoff_wire_keys;
mod fx_money_market_wire_keys;
mod listed_future_wire_keys;
mod loan_facility_wire_keys;
pub(crate) mod pricing_cases;
mod private_markets_wire_keys;
mod rates_projection_wire_keys;
mod registry_coverage;
mod serde_skip_guard;
mod settlement_timing_wire_keys;
mod underlying_identity_wire_keys;
mod unit_suffix_wire_keys;

#[path = "../support/mod.rs"]
#[allow(dead_code, unused_imports)]
pub(crate) mod test_support;

// Fixed Income Instruments

/// Bond tests - Fixed coupon bonds, zero-coupon bonds, floating rate notes
mod bond;

/// Bond future tests - Treasury and government bond futures
mod bond_future;
mod vendor_bond;

// Interest Rate Derivatives

/// Futures-option tests - Shared option-on-future wrappers
mod future_option;

// Credit Derivatives

/// Credit Default Swap (CDS) tests - Single-name protection
mod cds;

/// CDS index tests - Index CDS (e.g., CDX, iTraxx)
mod cds_index;

/// CDS option tests - Options on credit default swaps
mod cds_option;

/// CDS tranche tests - Structured credit tranches
mod cds_tranche;

// Equity Derivatives

/// Basket option tests - Multi-underlying options
mod basket;

/// Total Return Swap (TRS) tests - Cross-family equity and FI index TRS suites
mod trs;

/// Cross-family equity and FX variance-swap parity tests
mod variance_swap;

// FX Derivatives

/// FX barrier option tests - JSON/observed-state regression suite (single-family FX tests live in `fx/tests/`)
mod fx_barrier_option;

// Commodity Derivatives

/// Commodity option tests (JSON-pinned metrics regression; single-family commodity tests live in `exotics/tests/`)
mod commodity_spot_option;

// Real Estate

/// Real estate asset tests
#[path = "equity/real_estate/mod.rs"]
mod real_estate;

// Structured Products

/// Convertible bond tests - Bonds with embedded conversion options
mod convertible;

/// Structured credit tests - CLOs, CDOs, and synthetic structures
mod structured_credit;

// Financing

/// Revolving credit tests - Revolving credit facilities
mod revolving_credit;

/// Asset-backed facility tests - warehouse lines against collateral pools
mod asset_backed_facility;

/// Term loan tests - Institutional term loans and DDTL facilities
mod term_loan;

// Golden Test Vectors

// Market Edge Case Tests

/// Market-edge tests for CDS and Bond instruments
/// Tests for upfront conventions, accrual-on-default, ex-coupon, stub periods
mod market_edge_tests;

// Curve Dependency Completeness Tests

/// Curve dependency completeness tests
/// Verifies that instruments correctly declare all their curve dependencies
mod curve_dependency_completeness;

/// Equity dependency completeness tests
mod equity_dependency_completeness;

/// Forward curve dependency completeness tests
mod forward_curve_dependency_completeness;

/// Forward dependency completeness tests
mod forward_dependency_completeness;

mod fx_dependency_completeness;

// Option Bounds Tests

/// Option bounds tests - arbitrage-free bounds for options
mod test_option_bounds;

/// Focused pricing-override bags serialize under the three canonical keys.
mod override_wire_shape;

/// Dividend-yield identifiers are market scalars, not series.
mod dividend_yield_dependency;
