//! Point-in-time spread, sales attribution and earnings quality for one borrower.

mod comparison;
mod review;
mod sales;
mod statements;
mod tables;
#[cfg(test)]
mod tests;
mod types;

pub use review::financial_review;
pub use sales::{SaleLine, SalesBridge};
pub use types::{
    FinancialObservation, FinancialPlan, FinancialQuarter, FinancialReview, FinancialReviewSpec,
    ReviewAdjustment, ReviewPeer, ReviewPeerExclusion, ReviewPeerReport, ReviewPeerScreen,
    ReviewPlanKind, ReviewTotals, ReviewVariance,
};
