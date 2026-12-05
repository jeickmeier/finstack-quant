//! Schedule merging and outstanding-balance path reconstruction.

use super::types::*;
use crate::builder::Notional;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;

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

/// Outstanding principal on `date` from a balance path.
///
/// The balance is the last after-event balance dated on or before `date`, so
/// an event on `date` counts, or `initial` before the first event.
///
/// # Arguments
///
/// * `path` - After-event balances in date order, as returned by
///   [`CashFlowSchedule::outstanding_by_date`].
/// * `date` - Date the balance is read at.
/// * `initial` - Balance before the first event, in the path's currency.
///
/// # Returns
///
/// The raw outstanding amount in the path's currency without clamping.
pub fn outstanding_on(path: &[(Date, Money)], date: Date, initial: f64) -> f64 {
    path.partition_point(|(event_date, _)| *event_date <= date)
        .checked_sub(1)
        .and_then(|last| path.get(last))
        .map_or(initial, |(_, balance)| balance.amount())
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
    let mut flows = Vec::new();
    let mut untracked_principal = false;
    let mut calendar_ids = Vec::new();
    let mut projected_fixings = Vec::new();
    let mut overnight_coupons = Vec::new();
    let mut commitment: Option<Option<Money>> = None;
    let mut issue_date: Option<Option<Date>> = None;
    let mut maturity_date: Option<Option<Date>> = None;
    let mut representation: Option<CashflowRepresentation> = None;

    for schedule in schedules {
        representation = Some(merge_representation(
            representation,
            schedule.meta.representation,
        ));
        let schedule_flows = schedule.flows;
        let schedule_meta = schedule.meta;
        untracked_principal |= schedule_meta.untracked_principal;
        flows.extend(schedule_flows);
        calendar_ids.extend(schedule_meta.calendar_ids);
        projected_fixings.extend(schedule_meta.projected_fixings);
        overnight_coupons.extend(schedule_meta.overnight_coupons);
        merge_matching_option(&mut commitment, schedule_meta.commitment);
        merge_matching_option(&mut issue_date, schedule_meta.issue_date);
        merge_matching_option(&mut maturity_date, schedule_meta.maturity);
    }

    calendar_ids.sort_unstable();
    calendar_ids.dedup();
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
            calendar_ids,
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
    /// use finstack_quant_cashflows::builder::{CashFlowSchedule, FixedCouponSpec, CouponType, ScheduleParams};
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
    ///         schedule: ScheduleParams::semiannual_30360(),
    ///     })
    ///     .build(None)?;
    /// let pvs: Vec<f64> = schedule.get_flows().iter().map(|f| f.get_amount().amount()).collect();
    /// let ladder = schedule.calendar_year_ladder(&pvs)?;
    /// assert_eq!(ladder.first().map(|row| row.year), Some(2025));
    /// # Ok(())
    /// # }
    /// ```
    pub fn calendar_year_ladder(
        &self,
        pvs: &[f64],
    ) -> finstack_quant_core::Result<Vec<crate::aggregation::CalendarYearLadderRow>> {
        if let Some(first) = self.flows.first() {
            let expected = first.get_amount().currency();
            for flow in &self.flows {
                if flow.get_amount().currency() != expected {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected,
                        actual: flow.get_amount().currency(),
                    });
                }
            }
        }
        if self.flows.len() != pvs.len() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "calendar_year_ladder requires equal lengths, got flows={}, pvs={}",
                self.flows.len(),
                pvs.len()
            )));
        }
        crate::aggregation::calendar_year_ladder_rows(self.flows.iter().zip(pvs).map(
            |(flow, &pv)| {
                (
                    flow.get_date(),
                    Ok(flow.get_kind()),
                    flow.get_amount().amount(),
                    pv,
                )
            },
        ))
    }
}
