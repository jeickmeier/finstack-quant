//! A minimal one-quarter borrower with a short reporting history.
use crate::analysis::{FinancialReviewSpec, financial_review};
use finstack_quant_core::{Error, Result, schema::example};
use serde_json::{Value, json};

fn spec() -> Result<FinancialReviewSpec> {
    serde_json::from_value(json!({
        "issuer": "Acme", "currency": "USD", "as_of": "2025-05-01",
        "observations": [{
            "period": "2025Q1", "period_end": "2025-03-31",
            "available": "2025-04-30", "source": "10Q-p5",
            "revenue": 1000, "ebitda": 200, "free_cash_flow": 120
        }]
    }))
    .map_err(|e| Error::Internal(format!("financial review example: {e}")))
}

pub(super) fn financial_review_spec_examples() -> Result<Vec<Value>> {
    example(&spec()?)
}

pub(super) fn financial_review_examples() -> Result<Vec<Value>> {
    example(&financial_review(&spec()?)?)
}
