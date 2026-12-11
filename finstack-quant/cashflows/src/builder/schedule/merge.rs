//! Schedule merging and outstanding-balance path reconstruction.

use super::ordering::{
    compare_decimal_fast, compare_flows_after_amount, compare_flows_after_currency,
    is_canonically_sorted, primary_flow_key,
};
use super::types::*;
use crate::builder::Notional;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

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
    let iter = schedules.into_iter();
    let (lower, _) = iter.size_hint();
    let mut flow_runs: Vec<Vec<CashFlow>> = Vec::with_capacity(lower);
    let mut total_flows = 0usize;
    let mut untracked_principal = false;
    let mut calendar_ids: Vec<String> = Vec::new();
    let mut fixing_runs: Vec<Vec<crate::fixings::ProjectedFixing>> = Vec::new();
    let mut total_fixings = 0usize;
    let mut overnight_runs: Vec<Vec<OvernightCoupon>> = Vec::new();
    let mut total_overnight = 0usize;
    let mut commitment: Option<Option<Money>> = None;
    let mut issue_date: Option<Option<Date>> = None;
    let mut maturity_date: Option<Option<Date>> = None;
    let mut representation: Option<CashflowRepresentation> = None;

    for schedule in iter {
        representation = Some(merge_representation(
            representation,
            schedule.meta.representation,
        ));
        let schedule_flows = schedule.flows;
        let schedule_meta = schedule.meta;
        untracked_principal |= schedule_meta.untracked_principal;
        if !schedule_flows.is_empty() {
            debug_assert!(is_canonically_sorted(&schedule_flows));
            total_flows += schedule_flows.len();
            flow_runs.push(schedule_flows);
        }
        for cal in schedule_meta.calendar_ids {
            if let Err(pos) =
                calendar_ids.binary_search_by(|existing| existing.as_str().cmp(cal.as_str()))
            {
                calendar_ids.insert(pos, cal);
            }
        }
        if !schedule_meta.projected_fixings.is_empty() {
            total_fixings += schedule_meta.projected_fixings.len();
            fixing_runs.push(schedule_meta.projected_fixings);
        }
        if !schedule_meta.overnight_coupons.is_empty() {
            total_overnight += schedule_meta.overnight_coupons.len();
            overnight_runs.push(schedule_meta.overnight_coupons);
        }
        merge_matching_option(&mut commitment, schedule_meta.commitment);
        merge_matching_option(&mut issue_date, schedule_meta.issue_date);
        merge_matching_option(&mut maturity_date, schedule_meta.maturity);
    }

    let mut projected_fixings = flatten_runs(fixing_runs, total_fixings);
    if projected_fixings.len() > 1 {
        crate::fixings::normalize_projected_fixings(&mut projected_fixings);
    }
    let overnight_coupons = flatten_runs(overnight_runs, total_overnight);
    let flows = merge_sorted_flow_runs(flow_runs, total_flows);

    CashFlowSchedule::from_sorted_flows(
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

fn flatten_runs<T>(mut runs: Vec<Vec<T>>, total: usize) -> Vec<T> {
    match runs.len() {
        0 => Vec::new(),
        1 => runs.pop().unwrap_or_default(),
        _ => {
            let mut out = Vec::with_capacity(total);
            for run in runs {
                out.extend(run);
            }
            out
        }
    }
}

fn merge_sorted_flow_runs(mut runs: Vec<Vec<CashFlow>>, total_flows: usize) -> Vec<CashFlow> {
    match runs.len() {
        0 => Vec::new(),
        1 => runs.pop().unwrap_or_default(),
        2 => {
            let Some(second) = runs.pop() else {
                return Vec::new();
            };
            let Some(first) = runs.pop() else {
                return second;
            };
            merge_two_runs(first, second)
        }
        _ => merge_k_runs(runs, total_flows),
    }
}

fn merge_two_runs(a: Vec<CashFlow>, b: Vec<CashFlow>) -> Vec<CashFlow> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let mut ia = a.into_iter();
    let mut ib = b.into_iter();
    let mut ka = ia.as_slice().first().map(primary_flow_key);
    let mut kb = ib.as_slice().first().map(primary_flow_key);
    while let (Some(key_a), Some(key_b)) = (ka, kb) {
        let take_a = if key_a != key_b {
            key_a < key_b
        } else if let (Some(fa), Some(fb)) = (ia.as_slice().first(), ib.as_slice().first()) {
            compare_flows_after_currency(fa, fb) != std::cmp::Ordering::Greater
        } else {
            true
        };
        if take_a {
            if let Some(flow) = ia.next() {
                out.push(flow);
            }
            ka = ia.as_slice().first().map(primary_flow_key);
        } else {
            if let Some(flow) = ib.next() {
                out.push(flow);
            }
            kb = ib.as_slice().first().map(primary_flow_key);
        }
    }
    out.extend(ia);
    out.extend(ib);
    out
}

const EXHAUSTED_RUN: usize = usize::MAX;

#[derive(Clone, Copy)]
struct MergeEntry {
    key: u64,
    amount: Decimal,
    run_idx: usize,
}

impl MergeEntry {
    const EXHAUSTED: Self = Self {
        key: u64::MAX,
        amount: Decimal::ZERO,
        run_idx: EXHAUSTED_RUN,
    };

    #[inline]
    fn from_flow(flow: &CashFlow, run_idx: usize) -> Self {
        Self {
            key: primary_flow_key(flow),
            amount: flow.get_amount().amount_decimal(),
            run_idx,
        }
    }
}

#[inline]
fn entry_lt(a: MergeEntry, b: MergeEntry, runs: &[std::vec::IntoIter<CashFlow>]) -> bool {
    if a.run_idx == EXHAUSTED_RUN {
        return false;
    }
    if b.run_idx == EXHAUSTED_RUN {
        return true;
    }
    if a.key != b.key {
        return a.key < b.key;
    }
    match compare_decimal_fast(a.amount, b.amount) {
        std::cmp::Ordering::Less => return true,
        std::cmp::Ordering::Greater => return false,
        std::cmp::Ordering::Equal => {}
    }
    let (Some(fa), Some(fb)) = (
        runs[a.run_idx].as_slice().first(),
        runs[b.run_idx].as_slice().first(),
    ) else {
        return a.run_idx < b.run_idx;
    };
    match compare_flows_after_amount(fa, fb) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => a.run_idx < b.run_idx,
    }
}

fn merge_k_runs(flow_runs: Vec<Vec<CashFlow>>, total_flows: usize) -> Vec<CashFlow> {
    let mut runs: Vec<std::vec::IntoIter<CashFlow>> =
        flow_runs.into_iter().map(Vec::into_iter).collect();
    let size = runs.len().next_power_of_two();
    let half = size / 2;
    let mut tree = vec![MergeEntry::EXHAUSTED; size];
    let mut winners = vec![MergeEntry::EXHAUSTED; size];

    for i in 0..half {
        let left = runs
            .get(2 * i)
            .and_then(|r| {
                r.as_slice()
                    .first()
                    .map(|f| MergeEntry::from_flow(f, 2 * i))
            })
            .unwrap_or(MergeEntry::EXHAUSTED);
        let right = runs
            .get(2 * i + 1)
            .and_then(|r| {
                r.as_slice()
                    .first()
                    .map(|f| MergeEntry::from_flow(f, 2 * i + 1))
            })
            .unwrap_or(MergeEntry::EXHAUSTED);
        if entry_lt(right, left, &runs) {
            winners[half + i] = right;
            tree[half + i] = left;
        } else {
            winners[half + i] = left;
            tree[half + i] = right;
        }
    }
    for p in (1..half).rev() {
        let left = winners[2 * p];
        let right = winners[2 * p + 1];
        if entry_lt(right, left, &runs) {
            winners[p] = right;
            tree[p] = left;
        } else {
            winners[p] = left;
            tree[p] = right;
        }
    }

    let mut winner = winners[1];
    let mut out = Vec::with_capacity(total_flows);
    while winner.run_idx != EXHAUSTED_RUN {
        let run_idx = winner.run_idx;
        if let Some(flow) = runs[run_idx].next() {
            out.push(flow);
        }
        let mut cur = runs[run_idx]
            .as_slice()
            .first()
            .map_or(MergeEntry::EXHAUSTED, |f| MergeEntry::from_flow(f, run_idx));
        let mut node = (size + run_idx) >> 1;
        while node > 0 {
            if entry_lt(tree[node], cur, &runs) {
                std::mem::swap(&mut cur, &mut tree[node]);
            }
            node >>= 1;
        }
        winner = cur;
    }
    out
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
