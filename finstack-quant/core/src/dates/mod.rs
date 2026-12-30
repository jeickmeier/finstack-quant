//! Date utilities: business-day adjustments, day-counts, schedules, IMM helpers.
//!
//! This module wraps the [`time`](https://docs.rs/time) crate and exposes
//! domain-specific helpers commonly needed by pricing engines through
//! `finstack_quant_core::dates`. `Date` is re-exported here; `Month`, `Duration`,
//! `Weekday` and the other `time` types are imported from `time` directly.
//!
//! # Highlights
//! - re-export of `time::Date` (import every other `time` type from `time` itself)
//! - holiday calendars and business-day conventions (`adjust`, `HolidayCalendar`)
//! - schedule generation utilities (`ScheduleBuilder`)
//! - IMM/third-Wednesday helpers for derivatives roll dates
//!
//! # Examples
//! ```rust
//! use finstack_quant_core::dates::{
//!     adjust, build_periods, calendar_by_id_strict, BusinessDayConvention, Date, GridMode,
//!     Schedule, StubKind, Tenor, create_date,
//! };
//! use time::{Duration, Month};
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//!
//! let target2 = calendar_by_id_strict("target2")?;
//! let trade_date = create_date(2024, Month::March, 29)?;
//! let adjusted = adjust(trade_date, BusinessDayConvention::Following, target2)?;
//! assert!(adjusted >= trade_date);
//!
//! let end = trade_date + Duration::days(365);
//! let schedule = Schedule::builder(trade_date, end)?
//!     .frequency(Tenor::quarterly())
//!     .stub_rule(StubKind::ShortBack)
//!     .grid(GridMode::Natural)
//!     .unadjusted()
//!     .build()?;
//! assert!(schedule.get_dates().len() >= 4);
//!
//! let periods = build_periods("2024Q1..Q4", None)?;
//! assert_eq!(periods.len(), 4);
//! # Ok(())
//! # }
//! ```
//!
//! # Holiday Calendars
//!
//! ## Features
//!
//! - **Built-in calendars** include 26 named market calendars and the date
//!   conventions `weekends_only` and `weekday-me`, generated at build time from
//!   `data/calendars/*.json` (see [`available_calendars`] for the exact
//!   identifier list)
//! - **Rule-based definitions**: JSON-defined rules for transparency and auditability
//! - **Cached rule evaluation**: each calendar year is evaluated on first use
//!   and kept as process-wide holiday and business-day bitsets
//! - **Composite calendars**: `+`-joined ids (for example `"nyse+gblo"`) resolve
//!   to a union calendar for multi-currency schedules
//! - **Business day adjustments**: Following, Modified Following, Preceding,
//!   Modified Preceding, Nearest conventions
//!
//! ## Lookup Cost
//!
//! The first lookup for a calendar year evaluates its rules into 366-bit
//! holiday and business-day masks. Later point queries check the admitted
//! periods, look up dated exceptions with a binary search and read the holiday
//! mask. Business-day counts use the business-day masks.
//!
//! Dated openings and closures take precedence over ordinary holidays and
//! venue weekend rules. Holiday labels also honor
//! each calendar's `ignore_weekends` setting.
//!
//! ## Supported Dates
//!
//! Each market calendar admits exact inclusive date intervals through its
//! `supported_periods` method. A market calendar can have gaps.
//! A point query, roll or business-day count returns a validation error when
//! it needs an uncovered date. Joint calendar coverage is the intersection of
//! all member intervals. Market purpose, sources and exceptions are maintained
//! in `data/calendars/*.json`. The `weekends_only` and `weekday-me` calendars are
//! unrestricted.
//!
//! ## Holidays and Business Days
//!
//! A business day follows the market's normal weekday regime, holidays and
//! exceptional trading or settlement sessions. Some calendars omit routine
//! weekends from holiday labels, so scheduling uses the business-day predicate.
//!
//! **Guideline**: Use `is_business_day` for scheduling and date adjustments.
//! Use `is_holiday` only when you need market-specific holiday information.
//!
//! ## Calendar Types
//!
//! - **Exchange calendars** include `nyse`, `jpx`, `hkex`, `tsx` and `eurex`.
//! - **Settlement calendars** include `target2` and `usny`.
//! - **Market-specific conventions** include SIFMA's U.S. bond-market
//!   recommendations (`sifma`) and SOFR repo value dates (`sofr`).
//! - **Country calendars**: banking holidays such as `gblo` (London), `jpto`
//!   (Tokyo) and `defr` (Frankfurt); see [`available_calendars`] for the full list
//! - **Date conventions** belong to no market: `weekends_only` has no holidays,
//!   and `weekday-me` opens every weekday except December 25 and January 1, plus
//!   the last calendar day of every month even on a weekend

pub use time::Date;

mod date_extensions;
mod epoch;

pub use date_extensions::DateExt;

mod daycount;
mod volatility_clock;

pub use daycount::context::{DayCountContext, DayCountContextState};
pub use daycount::convention::DayCount;
pub use volatility_clock::VolatilityClock;

pub use calendar::algo::easter_monday;
pub use calendar::business_days::WEEKENDS_ONLY_ID;
pub use calendar::business_days::canonical_calendar_id;
pub use calendar::business_days::{
    BusinessDayConvention, CalendarMetadata, CalendarPeriod, CalendarPurpose, CalendarSource,
    CoverageBasis, HolidayCalendar, adjust, available_calendars, calendar_by_id_strict,
};
pub use calendar::calendars_generated::WEEKENDS_ONLY;

mod schedule;

pub use schedule::builder::ScheduleBuilder;
pub use schedule::spec::ScheduleSpec;
pub use schedule::types::{GridMode, Schedule, StubKind};

mod imm;
mod tenor;

pub mod fx;

pub use tenor::{Tenor, TenorUnit};

pub use imm::{
    SifmaSettlementClass, is_cds_date, is_imm_date, next_cds_date, next_imm,
    next_semiannual_cds_maturity, next_sifma_settlement, next_third_friday, prev_cds_date,
    prev_cds_semiannual_roll, sifma_settlement_date, third_friday, third_wednesday,
};

mod calendar;

mod periods;
pub use periods::calendar::PeriodCalendar;
pub use periods::ltm::{LtmWindow, ltm_window};
pub use periods::period_id::{PeriodId, PeriodKind};
pub use periods::plan::{FiscalConfig, Period, PeriodPlan, build_fiscal_periods, build_periods};

pub use epoch::{
    CALENDAR_DAYS_PER_YEAR, create_date, date_from_epoch_days, days_since_epoch, parse_iso_date,
};

#[cfg(test)]
mod tests;
