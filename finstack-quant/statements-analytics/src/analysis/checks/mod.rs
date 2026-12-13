//! Domain-level validation checks for financial statement models.
//!
//! These checks go beyond the core accounting-identity and data-quality checks
//! in [`finstack_quant_statements::checks::builtins`] and test cross-statement
//! reconciliation, internal consistency, and credit reasonableness.
//!
//! Higher-level conveniences:
//!
//! - [`CreditPolicy`] and [`ThreeStatementPolicy`] — thresholds, openings and comparison policy of the suites
//! - [`three_statement_checks`], [`credit_underwriting_checks`], and [`lbo_model_checks`] — pre-built check suites
//! - [`render_check_report_text`] and [`render_check_report_html`] — render [`finstack_quant_statements::checks::CheckReport`] as
//!   text or HTML
//!
//! [`three_statement_checks`]: crate::analysis::three_statement_checks
//! [`credit_underwriting_checks`]: crate::analysis::credit_underwriting_checks
//! [`render_check_report_text`]: crate::analysis::render_check_report_text
//! [`render_check_report_html`]: crate::analysis::render_check_report_html

pub(crate) mod consistency;
pub(crate) mod credit;
pub(crate) mod policy;
pub(crate) mod reconciliation;
pub(crate) mod renderer;
mod resolve;
pub(crate) mod suites;

pub(crate) use credit::TrendDirection;
pub(crate) use policy::{CreditPolicy, ThreeStatementPolicy};
pub(crate) use resolve::{currency_of, required};
pub(crate) use suites::lbo_model_checks;
