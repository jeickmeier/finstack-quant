//! Corporate valuation using DCF methodology.
//!
//! This module provides integration between financial statement models and
//! DCF (Discounted Cash Flow) valuation, allowing direct valuation of companies
//! from forecast models.

pub(crate) mod dcf;
pub(crate) mod goal_seek;
pub(crate) mod path;
pub(crate) mod sensitivity;
#[cfg(test)]
mod tests;
pub(crate) mod types;
pub(crate) mod wacc;

use dcf::evaluate_dcf_from_results;
pub(super) use dcf::{monetary_node_money, trailing_year_metric};
use types::CorporateDcfRequest;
pub(crate) use types::StatementValuationCut;
