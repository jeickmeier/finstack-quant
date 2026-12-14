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

//! # Finstack Quant Statements — Financial Statement Modeling Engine
//!
//! The `finstack-quant-statements` crate enables users to build financial statement models
//! as directed graphs of metrics evaluated over discrete periods (monthly, quarterly, annually).
//!
//! ## Key Features
//!
//! - **Declarative modeling** with a rich DSL for formulas
//! - **Time-series forecasting** with deterministic and statistical methods
//! - **Capital structure integration** for debt/equity tracking
//! - **Dynamic metric registry** (no recompilation needed)
//! - **Currency-safe arithmetic** with explicit FX handling
//! - **Deterministic evaluation**
//! - **EBITDA normalization & adjustments** with audited add-backs and cap policies
//!
//! ## Quick Start
//!
//! ```rust
//! use finstack_quant_core::dates::PeriodId;
//! use finstack_quant_statements::Result;
//! use finstack_quant_statements::builder::ModelBuilder;
//! use finstack_quant_statements::types::AmountOrScalar;
//!
//! # fn main() -> Result<()> {
//! // Build a simple P&L model
//! let model = {
//!     let mut model_builder = ModelBuilder::new("Acme Corp");
//!     model_builder.periods("2025Q1..Q4", Some("2025Q2"))?;
//!     model_builder.value("revenue", &[
//!         (PeriodId::quarter(2025, 1).expect("valid period fixture"), AmountOrScalar::scalar(10_000_000.0)),
//!         (PeriodId::quarter(2025, 2).expect("valid period fixture"), AmountOrScalar::scalar(11_000_000.0)),
//!     ]);
//!     model_builder.compute("cogs", "revenue * 0.6")?;
//!     model_builder.compute("gross_profit", "revenue - cogs")?;
//!     model_builder.build()?
//! };
//! # Ok(())
//! # }
//! ```
//!
//! ## Architecture
//!
//! The crate is organized into:
//!
//! - **types**: Wire types for serialization (`NodeSpec`, `FinancialModelSpec`)
//! - **builder**: Type-safe builder API with compile-time state enforcement
//! - **error**: Error types with context
//! - **adjustments**: Normalization engine plus add-back specs/caps for adjusted EBITDA
//! - **dsl**: Formula DSL (parser, AST, compiler) for arithmetic, time-series, rolling and statistical functions
//! - **evaluator**: DAG-based evaluation with topological sort, precedence resolution, and capital structure integration
//! - **capital_structure**: Debt/equity structure modeling and the `cs.*` market-context namespace
//! - **forecast**: Deterministic and statistical forecast methods (growth, seasonal, Monte Carlo)
//! - **registry**: Dynamic metric registry with namespace management and built-in `fin.*` metrics
//! - **checks**: Financial-statement consistency checks framework
//! - **schema**: Checked-in JSON Schema artifacts for persisted statement contracts
//! - **source**: A borrower's reported table and its mapping onto standard items
//! - **taxonomy**: Standard line items, their aliases and derivations, per statement layout
//!
//! ## Analytics
//!
//! Higher-level analysis tools (sensitivity, scenario sets, DCF, etc.) and
//! concrete analytics extensions (e.g. `CorkscrewExtension`,
//! `CreditScorecardExtension`) live in the `finstack-quant-statements-analytics`
//! crate.

pub mod adjustments;
/// Type-safe model builder API.
pub mod builder;
/// Debt and equity structure modeling.
pub mod capital_structure;
/// Financial statement checks framework.
pub mod checks;
/// Coverage report: which items and metrics a model supports.
pub mod coverage;
/// Formula DSL parsing and compilation.
pub mod dsl;
/// Error types for statement modeling.
mod error;
/// Evaluation engine for metric graphs.
pub mod evaluator;
/// Forecast methods and time-series drivers.
pub(crate) mod forecast;
/// Metric registry and namespace management.
pub mod registry;
/// Checked-in JSON Schemas for persisted statement contracts.
pub mod schema;
/// A borrower's statements as reported, and their mapping onto standard items.
pub mod source;
/// Standard line-item taxonomy.
pub mod taxonomy;
/// Core statement model types.
pub mod types;
/// Internal utilities used within the crate implementation.
pub(crate) mod utils;

pub use error::{Error, Result};

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`. Without it those samples
/// are dead text and rot silently on any API change.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

#[cfg(test)]
extern crate self as finstack_quant_statements;
#[cfg(test)]
#[path = "../tests/support/rates.rs"]
mod rates_support;
#[cfg(test)]
#[path = "../tests/support/period_flows.rs"]
mod support;
