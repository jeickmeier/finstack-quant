//! Internal credit scorecards.
//!
//! A [`ScorecardTemplate`](template::ScorecardTemplate) is a versioned method: groups
//! of factors, each graded by bands on a statement formula or by the analyst, then
//! joined by weights or by a two-way matrix and moved by capped notch adjustments. A
//! [`ScorecardConfig`](template::ScorecardConfig) applies it to one borrower and
//! period. The result is an internal score, never an agency rating (record
//! STATEMENTS-ANALYTICS-VALUATION-14).
//!
//! # Example
//!
//! ```no_run
//! use finstack_quant_core::dates::PeriodId;
//! use finstack_quant_statements::evaluator::Evaluator;
//! use finstack_quant_statements::types::FinancialModelSpec;
//! use finstack_quant_statements_analytics::extensions::{
//!     CreditScorecardExtension, ScorecardConfig, internal_scorecard_template,
//! };
//!
//! # fn main() -> finstack_quant_statements::Result<()> {
//! # let model: FinancialModelSpec = unimplemented!("a model with a source snapshot");
//! # let analyst_scores = unimplemented!("one graded entry for each analyst factor");
//! let results = Evaluator::new().evaluate(&model)?;
//! let scorecard = CreditScorecardExtension::new(ScorecardConfig {
//!     template: internal_scorecard_template()?,
//!     period: PeriodId::quarter(2025, 4)?,
//!     analyst_scores,
//!     adjustments: Vec::new(),
//!     min_rating: Some("4".into()),
//! })?;
//! let report = scorecard.execute(&model, &results)?;
//! println!("{}", report.message);
//! # Ok(())
//! # }
//! ```

pub(crate) mod extension;
pub(crate) mod report;
pub(crate) mod template;
