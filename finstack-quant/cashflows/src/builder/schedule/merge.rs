//! Schedule merging and outstanding-balance path reconstruction.

use super::types::*;
use crate::builder::Notional;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use std::collections::BTreeSet;

pub(super) fn merge_representation(
    current: Option<CashflowRepresentation>,
    next: CashflowRepresentation,
) -> CashflowRepresentation {
    use CashflowRepresentation::{Contractual, NoResidual, Placeholder, Projected};

    match (current, next) {
        (None, value) => value,
        (Some(Projected), _) | (_, Projected) => Projected,
        (Some(Placeholder), _) | (_, Placeholder) => Placeholder,
        (Some(Contractual), _) | (_, Contractual) => Contractual,
        (Some(NoResidual), NoResidual) => NoResidual,
    }
}

pub(super) fn merge_matching_option<T: Copy + PartialEq>(
    current: &mut Option<Option<T>>,
    value: Option<T>,
) {
    *current = Some(match *current {
        None => value,
        Some(existing) if existing == value => existing,
        Some(_) => None,
    });
}

/// Merge multiple schedules into one deterministic composite schedule.
///
/// Concatenates flows from every input schedule, including mixed-currency
/// rows, deduplicates the union of
/// their `meta.calendar_ids`, and reduces remaining metadata fields with the
/// rules listed below. The combined flow list is then re-sorted by the crate's
/// canonical flow-ordering helper so the resulting schedule is in canonical
/// order.
///
/// # Arguments
///
/// * `schedules` - Iterable of [`CashFlowSchedule`] values to combine.
/// * `notional` - Opening principal of a tracked composite. Nonzero principal
///   movements must use its currency and yield a nonnegative closing balance
///   on every economic date. If any input is untracked, the composite is an
///   untracked cash collection and this notional is representative only.
/// * `day_count` - Day count convention attached to the merged schedule.
///
/// # Returns
///
/// A single [`CashFlowSchedule`] containing every input flow, sorted, with
/// merged metadata.
///
/// # Metadata merge rules
///
/// - `representation`: `Projected` dominates mixed inputs, followed by
///   `Placeholder`, `Contractual`, and `NoResidual`.
/// - `calendar_ids`: union of all inputs, sorted and deduplicated.
/// - `commitment`, `issue_date`, `maturity`: kept only if every input agrees,
///   where an input without a value disagrees with one that has it;
///   mismatches give `None`.
/// - `overnight_coupons`: original observation and accrual conventions retained per parent.
/// - `projected_fixings`: union of all inputs, normalized.
///
/// Empty input yields an empty schedule with default metadata.
pub fn merge_cashflow_schedules<I>(
    schedules: I,
    notional: Notional,
    day_count: DayCount,
) -> finstack_quant_core::Result<CashFlowSchedule>
where
    I: IntoIterator<Item = CashFlowSchedule>,
{
    let mut flows: Vec<CashFlow> = Vec::new();
    let mut untracked_principal = false;
    let mut calendar_ids: BTreeSet<String> = BTreeSet::new();
    let mut projected_fixings: Vec<crate::fixings::ProjectedFixing> = Vec::new();
    let mut overnight_coupons: Vec<OvernightCoupon> = Vec::new();
    let mut commitment: Option<Option<Money>> = None;
    let mut issue_date: Option<Option<Date>> = None;
    let mut maturity_date: Option<Option<Date>> = None;
    let mut representation: Option<CashflowRepresentation> = None;

    for schedule in schedules {
        let meta = schedule.meta;
        representation = Some(merge_representation(representation, meta.representation));
        untracked_principal |= meta.untracked_principal;
        flows.extend(schedule.flows);
        calendar_ids.extend(meta.calendar_ids);
        projected_fixings.extend(meta.projected_fixings);
        overnight_coupons.extend(meta.overnight_coupons);
        merge_matching_option(&mut commitment, meta.commitment);
        merge_matching_option(&mut issue_date, meta.issue_date);
        merge_matching_option(&mut maturity_date, meta.maturity);
    }

    crate::fixings::normalize_projected_fixings(&mut projected_fixings);
    CashFlowSchedule::from_flows(
        flows,
        notional,
        day_count,
        CashFlowMeta {
            overnight_coupons,
            untracked_principal,
            projected_fixings,
            representation: representation.unwrap_or_default(),
            calendar_ids: calendar_ids.into_iter().collect(),
            commitment: commitment.unwrap_or(None),
            issue_date: issue_date.unwrap_or(None),
            maturity: maturity_date.unwrap_or(None),
        },
    )
}

impl CashFlowSchedule {
    /// Calendar-year ladder of this schedule's flows against caller-supplied PVs.
    ///
    /// Buckets every flow by the Gregorian year of its payment date and sums
    /// principal-like amounts (`CFKind::is_principal_like`), all other amounts,
    /// and the supplied present values per year. Amounts are taken in native
    /// currency units without FX conversion. Every row must use the same
    /// currency; mixed-currency schedules are rejected before aggregation.
    /// The ladder counts cash only: rows that are not
    /// [`CFKind::is_cash_settlement`](finstack_quant_core::cashflow::CFKind::is_cash_settlement) (PIK capitalization, defaulted-notional
    /// write-down) contribute to no column.
    ///
    /// # Arguments
    ///
    /// * `pvs` - Present value of each flow, one entry per flow in
    ///   [`Self::get_flows`] order and in the same currency units as the flow
    ///   amounts; must be finite.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `pvs` does not
    /// have one entry per flow or contains a non-finite value, and
    /// [`finstack_quant_core::Error::CurrencyMismatch`] for mixed-currency rows.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FixedCouponSpec, RollRule, ScheduleParams,
    /// };
    /// use finstack_quant_core::{currency::Currency, dates::Date, money::Money};
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(
    ///         Money::from((1_000_000_i64, Currency::USD)),
    ///         Date::from_calendar_date(2025, Month::January, 15)?,
    ///         Date::from_calendar_date(2026, Month::January, 15)?,
    ///     )
    ///     .fixed_cf(FixedCouponSpec {
    ///         coupon_type: CouponType::Cash,
    ///         rate: dec!(0.05),
    ///         schedule: ScheduleParams {
    ///             frequency: Tenor::semi_annual(),
    ///             day_count: DayCount::Thirty360,
    ///             business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///             calendar_id: "weekends_only".into(),
    ///             stub: StubKind::ShortFront,
    ///             end_of_month: false,
    ///             payment_lag_days: 0,
    ///             adjust_accrual_dates: false,
    ///             roll_rule: RollRule::None,
    ///         },
    ///     })
    ///     .build(None, None)?;
    /// let ladder = schedule.calendar_year_ladder()?;
    /// assert_eq!(ladder.first().map(|row| row.year), Some(2025));
    /// # Ok(())
    /// # }
    /// ```
    pub fn calendar_year_ladder(
        &self,
    ) -> finstack_quant_core::Result<Vec<crate::aggregation::CalendarYearCash>> {
        crate::aggregation::calendar_year_ladder(
            self.flows
                .iter()
                .filter(|flow| flow.get_kind().is_cash_settlement()),
        )
    }
}
