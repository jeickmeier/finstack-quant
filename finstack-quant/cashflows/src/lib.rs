#![forbid(unsafe_code)]
#![warn(clippy::float_cmp)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::indexing_slicing,
        clippy::float_cmp,
    )
)]
#![doc(test(attr(allow(clippy::expect_used))))]

//! Cashflow schedule construction, accrual, and currency-preserving aggregation.
//!
//! [`builder`] creates currency-tagged [`builder::CashFlowSchedule`] values;
//! [`accrual`] and [`aggregation`] provide schedule-level calculations;
//! [`CashflowProvider`] integrates instrument cashflow providers; and
//! [`CashflowScheduleBuildSpec`] plus [`schema`] expose serde and schema
//! boundaries. Instrument pricing belongs in the valuation crates.
//!
//! # Conventions
//!
//! Amounts retain their [`Money`](finstack_quant_core::money::Money) currency, and checked aggregation does not
//! perform FX conversion. Coupon rates are decimals (`0.05` means 5%); fields
//! ending in `_bp` are basis points. Schedule dates follow the day-count,
//! calendar, business-day, stub, roll, and payment-lag rules in
//! [`builder::ScheduleParams`]. [`finstack_quant_core::cashflow::CFKind`] is non-exhaustive, so
//! downstream matches require a catch-all arm.
//!
//! # Errors
//!
//! Fallible builders, checked aggregation, and JSON helpers return
//! `finstack_quant_core::Error` for malformed or incomplete inputs, invalid
//! dates, currency mismatches, and missing floating-rate market data. Published
//! fixings require index history. Unpublished fixings require a projection curve.
//!
//! # Example
//!
//! ```rust
//! use finstack_quant_cashflows::builder::{
//!     CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
//! };
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
//! use finstack_quant_core::money::Money;
//! use rust_decimal_macros::dec;
//! use time::Month;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let issue = Date::from_calendar_date(2025, Month::January, 15)?;
//! let maturity = Date::from_calendar_date(2026, Month::January, 15)?;
//!
//! let schedule = CashFlowSchedule::builder()
//!     .principal(Money::from((1_000_000_i64, Currency::USD)), issue, issue, maturity)?
//!     .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)?
//!     .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)?
//!     .fixed_cf(FixedCouponSpec {
//!         coupon_type: CouponType::Cash,
//!         rate: dec!(0.05),
//!         schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
//!             frequency: Tenor::semi_annual(),
//!             day_count: DayCount::Thirty360,
//!             business_day_convention: BusinessDayConvention::ModifiedFollowing,
//!             calendar_id: Some("weekends_only".into()),
//!             stub: StubKind::ShortFront,
//!             grid: finstack_quant_core::dates::GridMode::Natural,
//!             payment_lag_days: 0,
//!             adjust_accrual_dates: false,
//!         }).expect("valid schedule conventions"),
//!     })?
//!     .build(None, None)?;
//!
//! assert!(!schedule.get_flows().is_empty());
//! # Ok(())
//! # }
//! ```
//!
//! # References
//!
//! - Day-count and schedule conventions: `docs/REFERENCES.md#isda-2006-definitions`
//! - Bond-market accrued-interest conventions: `docs/REFERENCES.md#icma-rule-book`

pub mod aggregation;
/// Raw index observations retained for realized-forward scenario rolls.
pub mod fixings;

/// Composable cashflow builder.
pub mod builder;

/// DSCR / target-coverage debt sculpting solver.
pub mod sculpting;

mod traits;

pub mod accrual;
mod json;
pub mod schema;

pub use json::{
    CashflowScheduleBuildInput, CashflowScheduleBuildSpec, CouponLegSpec, DatedFlowJson,
    MarginStepSpec, PaymentProgramSpec, PaymentStepSpec,
};
pub use traits::{CashflowProvider, CashflowScheduleSource, schedule_from_dated_flows};

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`. Without it those samples
/// are dead text and rot silently on any API change.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
