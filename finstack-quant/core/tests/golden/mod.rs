//! Golden tests using the unified framework.
//!
//! This module contains tests that load expected values from JSON fixtures
//! and compare them against computed results using the `finstack_quant_test_utils::golden` framework.
//!
//! ## Available Test Suites
//!
//! - `variance_tests`: Realized variance estimator tests (Parkinson,
//!   Garman-Klass, Rogers-Satchell, Yang-Zhang)
//! - `daycount_reference_tests`: day counts against QuantLib, the ISDA 30/360
//!   workbook and cited-formula references
//! - `business_day_quantlib_tests`: QuantLib parity tests for business-day
//!   adjustment, offsets and counts
//! - `calendar_quantlib_tests`: QuantLib parity tests for holiday calendars
//! - `fx_forward_quantlib_tests`: QuantLib parity tests for FX forward value dates
//! - `fx_quote_units_tests`: cited-formula tests for FX pips and reciprocals
//! - `money_decimal_tests`: cited-formula tests for Money/Decimal precision,
//!   rounding and conversion
//! - `roll_date_reference_tests`: roll dates against QuantLib and cited CDS/IMM
//!   lattice definitions
//! - `schedule_reference_tests`: coupon schedule generation against QuantLib and the record 008 rules
//! - `irr_reference_tests`: 60-digit Decimal IRR and XIRR roots
//! - `rating_reference_tests`: hand-derived rating ladder, alias and scorecard band tables
//! - `cashflow_quantlib_tests`: QuantLib NPV and ICMA long-coupon parity, and
//!   high-precision flat discount factors
//! - `sifma_reference_tests`: published SIFMA settlement dates against the
//!   frozen SIFMA workbook and the record 010 strict-next rule
//! - `period_reference_tests`: reporting periods and LTM windows against an
//!   independent ISO 8601 / proleptic Gregorian reference (CORE-CONVENTIONS-014)

mod business_day_quantlib_tests;
mod calendar_quantlib_tests;
mod cashflow_quantlib_tests;
mod daycount_reference_tests;
mod fx_forward_quantlib_tests;
mod fx_quote_units_tests;
mod irr_reference_tests;
mod money_decimal_tests;
mod period_reference_tests;
mod rating_reference_tests;
mod roll_date_reference_tests;
mod schedule_reference_tests;
mod sifma_reference_tests;
mod variance_tests;
