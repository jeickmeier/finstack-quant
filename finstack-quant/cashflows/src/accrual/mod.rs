//! Schedule-driven accrued interest.
//!
//! [`accrued_interest_amount`] allocates each original payment period's cash
//! coupon over its contractual day-count clock and applies settlement entitlement.

mod engine;
#[cfg(test)]
#[path = "../../tests/performance/accrual_work.rs"]
mod performance_work;
#[cfg(test)]
mod tests;

pub use engine::{AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount};
