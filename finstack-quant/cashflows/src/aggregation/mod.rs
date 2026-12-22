//! Currency-preserving aggregation of cashflows into `Period`s.
//!
//! # Period Contract
//!
//! All aggregation functions bucket flows into half-open intervals
//! `[period.start, period.end)`: a flow dated exactly on `period.end` belongs
//! to the *next* period. Periods must be sorted by start date and
//! non-overlapping; the public entry points validate this and return
//! [`finstack_quant_core::Error::Validation`] otherwise.
//!
//! # Summation Policy
//!
//! Nominal per-currency rollups
//! ([`aggregate_by_period`] and
//! [`aggregate_cashflows_checked`])
//! add `Decimal` [`Money`](finstack_quant_core::money::Money) amounts exactly and
//! round the total at most once, via
//! [`Money::checked_sum`](finstack_quant_core::money::Money::checked_sum). A total
//! is exact when it fits in Decimal's 28-29 digits; otherwise only digits below
//! the currency's minor unit are rounded. A currency mismatch, or a total that
//! cannot keep its minor unit, is an error. The same aggregator accepts native
//! present-value contributions on the report dates selected by product pricers.

mod life;
mod periods;
#[cfg(test)]
mod tests;

pub use life::repayment_life;
pub(crate) use periods::calendar_year_ladder_rows;
pub use periods::{
    CalendarYearLadderRow, PeriodAggregation, aggregate_by_period, aggregate_cashflows_checked,
    calendar_year_ladder,
};
