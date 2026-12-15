//! Credit analysis tools.
//!
//! - [`crate::analysis::credit::capital_structure`] — debt stack by seniority: leverage and coverage through each payment class, and the maturity wall
//! - [`crate::analysis::credit::recovery_waterfall`] — enterprise-value-to-tranche absolute-priority recovery waterfall and fulcrum detection
//! - [`crate::analysis::credit::scoring_bridge`] — statement observations admitted by the statistical credit score models
//! - [`crate::analysis::credit::verified_covenants`] — point-in-time covenant testing over explicitly qualified statement observations
//! - [`crate::analysis::credit::credit_context`] — coverage ratios (cash / total / fee-inclusive DSCR, interest coverage, LTV path) from statement data

pub(crate) mod capital_structure;
pub(crate) mod credit_context;
pub(crate) mod downside;
pub(crate) mod recovery_waterfall;
pub(crate) mod scoring_bridge;
pub(crate) mod verified_covenants;

pub(crate) use credit_context::{
    CreditContextReport, CreditContextSpec, CreditMeasure, CreditReferenceValue, credit_rows_table,
    evaluate_credit_context,
};
