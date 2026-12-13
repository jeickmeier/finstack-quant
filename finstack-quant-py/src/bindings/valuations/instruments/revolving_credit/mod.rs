//! Typed `RevolvingCredit` instrument surface: the facility class, its
//! fluent builder and cashflow schedule.
//!
//! Mirrors the `PyTermLoan` pattern in `term_loan.rs`: every public Rust
//! field is a getter, and the nested specs (`rate`, `fees`,
//! `draw_repay_spec`) stay in their serde dict shape per the nested-spec rule.
//! `raw_cashflow_schedule`
//! exposes the facility's `CashflowScheduleSource` implementation.

mod facility;

pub(crate) use facility::{PyRevolvingCredit, PyRevolvingCreditBuilder};
