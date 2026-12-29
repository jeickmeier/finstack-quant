//! Policy of the pre-built check suites.
//!
//! The suites in [`super::suites`] read standard taxonomy items by id
//! (`total_assets`, `net_income`, `total_debt`, ...). A model reaches them by
//! importing a borrower's statements through a source mapping or by naming
//! its nodes with the taxonomy's ids. What a caller states here is policy
//! only: dated opening balances, warning thresholds and the comparison
//! policy.

use serde::{Deserialize, Serialize};

/// Standard items of the `corporate` taxonomy that the check suites, the
/// credit assessment, the statistical scores and the LBO exit bridge read
/// from a model, by id.
///
/// A test asserts each is an item of the bundled taxonomy, so the consumers
/// and the taxonomy cannot drift.
pub const STANDARD_ITEMS: &[&str] = &[
    "revenue",
    "ebit",
    "ebitda",
    "depreciation",
    "interest_expense",
    "ebt",
    "tax_expense",
    "net_income",
    "cash",
    "accounts_receivable",
    "inventory",
    "current_assets",
    "ppe",
    "total_assets",
    "accounts_payable",
    "current_liabilities",
    "total_debt",
    "total_liabilities",
    "retained_earnings",
    "total_equity",
    "working_capital",
    "total_liquidity",
    "cfo",
    "cfi",
    "cff",
    "net_change_in_cash",
    "capex",
    "ppe_additions",
    "intangible_additions",
    "change_in_working_capital",
    "dividends",
    "dividends_declared",
    "dividends_payable",
    "cash_interest",
    "free_cash_flow",
    "cash_burn",
];

/// Policy of [`three_statement_checks`](super::suites::three_statement_checks).
///
/// The suite reads its line items from the model by taxonomy id; nothing
/// here names a node. Unknown JSON keys are rejected.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreeStatementPolicy {
    /// Opening cash at the start of the model's first period. The cash
    /// roll-forward is unevaluated without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_cash: Option<finstack_quant_statements::checks::DatedOpening>,
    /// Opening retained earnings at the start of the model's first period.
    /// The retained-earnings reconciliation is unevaluated without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_retained_earnings: Option<finstack_quant_statements::checks::DatedOpening>,
    /// Dividends payable at the start of the model's first period. When the
    /// model has `dividends_payable`, the dividend reconciliation does not
    /// compare the first period without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_dividends_payable: Option<finstack_quant_statements::checks::DatedOpening>,
    /// Comparison and reporting policy of the suite. Identities are compared
    /// exactly unless a tolerance is stated here.
    #[serde(default)]
    pub config: finstack_quant_statements::checks::CheckConfig,
}

/// Policy of
/// [`credit_underwriting_checks`](super::suites::credit_underwriting_checks).
///
/// The suite reads its line items from the model by taxonomy id; nothing
/// here names a node. Unknown JSON keys are rejected.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditPolicy {
    /// `(min, max)` leverage warning range; defaults to `(0.0, 6.0)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leverage_warn: Option<(f64, f64)>,
    /// Minimum coverage ratio that triggers a warning; defaults to `1.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_min_warn: Option<f64>,
    /// Comparison and reporting policy of the suite. Identities are compared
    /// exactly unless a tolerance is stated here.
    #[serde(default)]
    pub config: finstack_quant_statements::checks::CheckConfig,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A misspelled key must fail to parse: silently dropping it would
    /// discard the policy it states. A node key from the removed mappings is
    /// such a key.
    #[test]
    fn policies_reject_unknown_keys() {
        let err = serde_json::from_str::<CreditPolicy>(r#"{"coverage_min_warning": 2.0}"#)
            .expect_err("typo rejected");
        assert!(err.to_string().contains("coverage_min_warning"), "{err}");
        let err = serde_json::from_str::<CreditPolicy>(r#"{"debt_node": "debt"}"#)
            .expect_err("node key rejected");
        assert!(err.to_string().contains("debt_node"), "{err}");
        serde_json::from_str::<CreditPolicy>(r#"{"coverage_min_warn": 2.0}"#).expect("parses");
        serde_json::from_str::<CreditPolicy>("{}").expect("empty policy parses");

        let err = serde_json::from_str::<ThreeStatementPolicy>(r#"{"cash_node": "cash"}"#)
            .expect_err("node key rejected");
        assert!(err.to_string().contains("cash_node"), "{err}");
        serde_json::from_str::<ThreeStatementPolicy>("{}").expect("empty policy parses");
    }

    #[test]
    fn every_standard_item_is_a_corporate_taxonomy_item() {
        let taxonomy =
            finstack_quant_statements::taxonomy::Taxonomy::load("corporate").expect("taxonomy");
        for id in STANDARD_ITEMS {
            assert!(taxonomy.get_item(id).is_some(), "'{id}' is not an item");
        }
    }
}
