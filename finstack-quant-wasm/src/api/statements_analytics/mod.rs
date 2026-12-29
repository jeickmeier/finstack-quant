//! WASM bindings for the `finstack-quant-statements-analytics` crate.
//!
//! Exposes financial statement analysis functions. Inputs are JSON strings
//! or plain objects; results are structured JavaScript objects, except the
//! `*Text` functions, which return formatted text. The stateful pieces are
//! classes: `DependencyTracer`, `CorkscrewExtension` and
//! `CreditScorecardExtension`.

mod capital_structure;
mod checks;
mod comps;
mod covenants;
mod ecl;
mod handles;
mod members;
mod review;
mod sensitivity;
mod templates;
mod valuation;

pub use capital_structure::{
    capital_structure_summary, recovery_waterfall, recovery_waterfall_table,
};
pub use checks::*;
pub use comps::{
    compute_multiple, peer_stats, percentile_rank, regression_fair_value, relative_value_report,
    score_relative_value, z_score,
};
pub use covenants::{
    assess_statement_covenants, compute_covenant_cushions, covenant_bridge,
    covenant_cushions_table, forecast_statement_covenants, statement_covenant_assessment_table,
    statement_covenant_forecast_table,
};
pub use handles::{JsCorkscrewExtension, JsCreditScorecardExtension, JsDependencyTracer};
pub use review::{credit_downside, credit_watchlist, financial_review};
pub use sensitivity::*;
pub use valuation::*;
