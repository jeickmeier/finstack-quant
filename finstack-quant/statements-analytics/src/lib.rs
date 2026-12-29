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

//! # Finstack Quant Statements Analytics
//!
//! Higher-level analysis, reporting, and extension implementations that build
//! on the core [`finstack_quant_statements`] evaluation engine.
//!
//! This crate provides:
//!
//! - **Analysis** — sensitivity, scenario sets, variance, DCF, goal seek,
//!   covenants, backtesting, and introspection
//! - **Extensions** — concrete analytics extensions (corkscrew, credit
//!   scorecard) called directly via inherent methods
//! - **Templates** — real estate, roll-forward, and vintage model builders
//!
//! # Module Guide
//!
//! | Module | Purpose |
//! |--------|---------|
//! | [`analysis`] | DCF valuation, scenario sets, sensitivity, goal seek, backtesting, introspection, reports, covenant evaluation and forecasting, ECL |
//! | [`extensions`] | Corkscrew roll-forward validation and credit scorecard rating assignment |
//! | [`templates`] | Real estate, roll-forward, and vintage model builders |
//!
//! # Quick Start
//!
//! [`analysis::CorporateAnalysisBuilder`] evaluates a model once and optionally adds DCF
//! equity valuation and per-instrument credit context:
//!
//! ```no_run
//! use finstack_quant_core::{currency::Currency, dates::PeriodId, money::Money};
//! use finstack_quant_statements::builder::ModelBuilder;
//! use finstack_quant_statements::checks::{builtins::NonFiniteCheck, CheckSuite};
//! use finstack_quant_statements_analytics::analysis::{
//!     CorporateAnalysisBuilder, CorporateDcfRequest, DcfInputs, DcfOptions, DcfProjection,
//!     StatementValuationCut, TerminalFcffBasis,
//! };
//! use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let model = {
//!     let mut model_builder = ModelBuilder::new("lbo-demo");
//!     model_builder.source_snapshot("example-source");
//!     model_builder.periods("2025Q1..Q4", None)?;
//!     model_builder.value_money(
//!         "revenue",
//!         &[
//!             (PeriodId::quarter(2025, 1).expect("valid period fixture"), Money::from((10_000_000_i64, Currency::USD))),
//!             (PeriodId::quarter(2025, 2).expect("valid period fixture"), Money::from((10_500_000_i64, Currency::USD))),
//!             (PeriodId::quarter(2025, 3).expect("valid period fixture"), Money::from((11_000_000_i64, Currency::USD))),
//!             (PeriodId::quarter(2025, 4).expect("valid period fixture"), Money::from((11_500_000_i64, Currency::USD))),
//!         ],
//!     );
//!     model_builder.compute("ebitda", "revenue * 0.25")?;
//!     model_builder.compute("ufcf", "ebitda * 0.6")?;
//!     model_builder.with_meta("currency", serde_json::json!("USD"));
//!     model_builder.build()?
//! };
//!
//! let checks = CheckSuite::builder("corporate")
//!     .add_check(NonFiniteCheck { nodes: finstack_quant_statements::checks::builtins::NodeSelection::all() })
//!     .build()?;
//!
//! let as_of = time::macros::date!(2025 - 01 - 01);
//! let request = CorporateDcfRequest {
//!     cut: StatementValuationCut { as_of, observed_through: as_of, currency: Currency::USD },
//!     inputs: DcfInputs {
//!         wacc: 0.10,
//!         terminal_value: TerminalValueSpec::GordonGrowth { stable_growth_rate: 0.02 },
//!         ufcf_node: "ufcf".to_owned(),
//!         net_debt_override: Some(20_000_000.0),
//!     },
//!     projection: DcfProjection {
//!         terminal_date: time::macros::date!(2025 - 12 - 31),
//!         normalized_annual_fcff: Some(TerminalFcffBasis::TrailingAdditive),
//!         forward_remainder_node: None,
//!         stable_growth_ceiling: Some(0.05),
//!     },
//!     options: DcfOptions::default(),
//! };
//! let analysis = CorporateAnalysisBuilder::new(model)
//!     .dcf(request)
//!     .checks(checks)
//!     .analyze()?;
//!
//! if let Some(equity) = &analysis.equity {
//!     println!("Equity value: {}", equity.equity_value);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Conventions
//!
//! - Ratios (DSCR, coverage, leverage, valuation multiples) are returned as
//!   plain scalars: `2.0` means `2.0x`.
//! - Percentage-style inputs (WACC, growth) follow the decimal convention:
//!   `0.10` means `10%`.
//! - Scenario overrides are deterministic full-period scalar overrides unless a
//!   lower-level API states otherwise.
//!
//! # References
//!
//! - Discounting and DCF context: `docs/REFERENCES.md#hull-options-futures`
//! - Coverage and leverage interpretation: `docs/REFERENCES.md#tuckman-serrat-fixed-income`

pub mod analysis;
mod cell;
mod run;
#[cfg(test)]
#[path = "../tests/support/statement_result.rs"]
mod test_support;

pub mod extensions;

pub mod schema;
/// Templates for common financial model structures.
pub mod templates;

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`. Without it those samples
/// are dead text and rot silently on any API change.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

pub(crate) use cell::{CellGap, cell_amount, cell_value};
