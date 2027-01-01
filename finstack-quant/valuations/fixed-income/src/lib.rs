#![forbid(unsafe_code)]
#![warn(clippy::float_cmp)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::indexing_slicing,
        clippy::float_cmp,
    )
)]
// Allow expect() in doc tests (they are test code)
#![doc(test(attr(allow(clippy::expect_used))))]

//! Fixed income instruments: bonds, loans, MBS, and structured products.
//!
//! This module provides fixed income instrument modeling including
//! government and corporate bonds, mortgage-backed securities, and structured
//! credit products. All instruments support cashflow generation, discounting,
//! and standard risk metrics (duration, convexity, DV01).
//!
//! # Features
//!
//! - **Bonds**: Fixed-rate, floating-rate, callable, putable, amortizing
//! - **Mortgage Securities**: Agency MBS pass-throughs, CMOs, TBAs, dollar rolls
//! - **Structured Credit**: ABS, CLO, RMBS, CMBS with tranches and waterfalls
//! - **Lending**: Term loans, revolving credit facilities
//! - **Derivatives**: Bond futures with CTD mechanics, FI index TRS
//!
//! # Pricing Models
//!
//! Fixed income instruments support multiple pricing approaches:
//! - **Discounting**: Present value of projected cashflows
//! - **Tree-based**: Hull-White short rate trees for callable/putable bonds
//! - **Quote-based**: Yield-to-maturity, clean/dirty price conversion
//! - **OAS**: Option-adjusted spread for embedded options
//!
//! # Quick Example
//!
//! ```rust
//! use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::dates::{DayCount, Tenor};
//! use finstack_quant_core::math::Compounding;
//! use finstack_quant_core::money::Money;
//! use time::macros::date;
//!
//! // Create a 5-year USD Treasury bond
//! let bond = Bond::builder()
//!     .id("UST-5Y".into())
//!     .notional(Money::from((1_000_000_i64, Currency::USD)))
//!     .issue_date(date!(2025 - 01 - 15))
//!     .maturity(date!(2030 - 01 - 15))
//!     .cashflow_spec(
//!         CashflowSpec::fixed(0.045, Tenor::semi_annual(), DayCount::ActActIsma)
//!             .expect("valid coupon spec"),
//!     )
//!     .quote_compounding(Compounding::SEMI_ANNUAL)
//!     .discount_curve_id("USD-TREASURY".into())
//!     .build()
//!     .expect("valid bond");
//!
//! assert_eq!(bond.id.as_str(), "UST-5Y");
//! ```
//!
//! # See Also
//!
//! - [`Bond`](crate::bond::Bond) for standard fixed/floating rate bonds
//! - `StructuredCredit` for ABS, CLO, and securitized products (the
//!   `finstack-quant-valuations-structured-credit` crate, re-exported by the
//!   umbrella as `instruments::fixed_income::structured_credit`)
//! - [`AgencyMbsPassthrough`](crate::mbs_passthrough::AgencyMbsPassthrough) for mortgage pass-throughs
//! - [`finstack_quant_cashflows`] for cashflow generation

#[cfg(test)]
use crate as fi;

#[cfg(test)]
#[path = "../tests/performance/cashflow_accrual_support.rs"]
mod cashflow_accrual_support;

mod balance_path;
mod earned_interest;
mod pre_delivery;
mod tree_cash;

#[doc(hidden)]
pub mod cs01_z_spread;
pub(crate) mod floating_reset_descriptors;
#[doc(hidden)]
pub mod hazard01;
pub(crate) mod oas_solve;
pub(crate) mod rates_credit;

pub mod bond;
/// Bond future module - Bond futures contracts.
pub mod bond_future;
pub mod convertible;
pub mod dollar_roll;
pub mod fi_trs;
pub mod inflation_linked_bond;
/// Quote arithmetic shared by term loans and revolving credit facilities.
pub mod loan_quotes;
/// Dated loan terms shared by term loans and revolving credit facilities.
pub mod loan_terms;
pub mod mbs_passthrough;
pub mod revolving_credit;
pub mod tba;
pub mod term_loan;

pub use bond::bond_quote::BondQuoteInput;
pub use bond::conventions::BondConvention;
pub use bond::merton_mc_config::{
    BarrierCrossing, CalibrationParameter, MertonMcCalibrationSpec, MertonMcConfig, PikMode,
    PikSchedule,
};
pub use convertible::spec::{
    AntiDilutionPolicy, ConversionEvent, ConversionPolicy, ConversionSpec, DilutionEvent,
    DividendAdjustment, PriceTrigger,
};
pub use fi_trs::underlying::IndexUnderlyingParams;

mod family;
pub use family::FIXED_INCOME;

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
