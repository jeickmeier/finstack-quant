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
#![doc(test(attr(allow(clippy::expect_used))))]

//! Portfolio construction, valuation, metrics, attribution, scenarios, and
//! optimization on top of `finstack-quant-core` market data and
//! `finstack-quant-valuations` instruments.
//!
//! # Quick Start
//!
//! ```rust
//! use finstack_quant_portfolio::Portfolio;
//! use finstack_quant_portfolio::position::{Position, PositionUnit};
//! use finstack_quant_portfolio::types::Entity;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_valuations::instruments::rates::deposit::Deposit;
//! use std::sync::Arc;
//! use time::macros::date;
//!
//! let as_of = date!(2024-01-01);
//!
//! let deposit = Deposit::builder()
//!     .id("DEP_1M".into())
//!     .notional(Money::from((1_000_000_i64, Currency::USD)))
//!     .start_date(as_of)
//!     .maturity(date!(2024-02-01))
//!     .day_count(finstack_quant_core::dates::DayCount::Act360)
//!     .discount_curve_id("USD".into())
//!     .build()
//!     .expect("test should succeed");
//!
//! let position = Position::new(
//!     "POS_001",
//!     "ACME_CORP",
//!     "DEP_1M",
//!     Arc::new(deposit),
//!     1.0,
//!     PositionUnit::Units,
//! ).expect("test should succeed")
//!  .with_attribute("asset_class", "cash");
//!
//! let portfolio = Portfolio::builder("MY_FUND")
//!     .base_currency(Currency::USD)
//!     .as_of(as_of)
//!     .entity(Entity::new("ACME_CORP"))
//!     .position(position)
//!     .build()
//!     .expect("test should succeed");
//! ```
//!
//! # References
//!
//! - Brinson-Fachler attribution: `docs/REFERENCES.md#brinson-fachler-1985`
//! - Euler capital allocation: `docs/REFERENCES.md#tasche-2008-capital-allocation`
//! - Liquidity-adjusted VaR: `docs/REFERENCES.md#bangia-1999-lvar`

// One public path per item: the modules below hold the crate-defining
// types and stay private, so `Error`, `Result`, `Portfolio`, `PortfolioSpec`,
// `PortfolioBuilder`, `PortfolioResult` and credit decisions live at the crate root only. Every
// other item is reached through its public module and is not re-exported here.
mod builder;
mod credit_decision;
mod error;
mod portfolio;
mod results;

pub use builder::PortfolioBuilder;
pub use credit_decision::{
    CreditAction, CreditAllocation, CreditAllocationSpec, CreditBook, CreditContribution,
    CreditMandate, CreditOpportunity, CreditTicket, credit_allocation,
};
pub use error::{Error, Result};
pub use portfolio::{Portfolio, PortfolioSpec};
pub use results::PortfolioResult;

pub mod allocation;
pub mod attribution;
pub mod book;
pub mod brinson;
pub(crate) mod carino;
pub mod cashflows;
pub mod dataframe;
pub mod dependencies;
pub(crate) mod evaluation;
pub mod excess_return;
pub mod factor_brinson;
pub mod factor_model;
pub mod fi_attribution;
pub(crate) mod fx;
pub mod grid_attribution;
pub mod grouping;
pub mod margin;
pub mod materialization;
pub mod metrics;
/// Portfolio optimization engines and constraints.
pub mod optimization;
pub mod performance;
pub mod position;
pub mod primitive;
pub mod replay;
pub mod scenarios;
/// JSON Schema registry for the portfolio wire contracts.
pub mod schema;
pub mod sensitivity;
pub mod types;
pub mod valuation;

#[cfg(test)]
#[path = "../tests/common/markets.rs"]
mod test_utils;

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`. Without it those samples
/// are dead text and rot silently on any API change.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
