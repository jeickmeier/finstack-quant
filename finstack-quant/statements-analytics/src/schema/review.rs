//! A minimal one-quarter borrower with a short reporting history.
use super::fixtures::first;
use crate::analysis::{
    CreditWatchlistSpec, FinancialReviewSpec, WatchlistBorrower, credit_watchlist, financial_review,
};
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

/// One borrower with an escalated flag and no covenant tests, so unresolved.
fn watchlist() -> Result<CreditWatchlistSpec> {
    let review = financial_review(&spec()?)?;
    Ok(CreditWatchlistSpec {
        as_of: review.as_of,
        maximum_filing_age: 120,
        minimum_headroom: 0.15,
        flags: vec!["missing:total_assets".into()],
        borrowers: vec![WatchlistBorrower {
            review,
            covenants: None,
        }],
    })
}

pub(super) fn credit_watchlist_spec_examples() -> Result<Vec<Value>> {
    example(&watchlist()?)
}

pub(super) fn watchlist_row_examples() -> Result<Vec<Value>> {
    first(&credit_watchlist(&watchlist()?)?, "watchlist row")
}
