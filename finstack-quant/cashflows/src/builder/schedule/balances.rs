//! Principal replay by economic date, independent of cash settlement order.

use super::ordering::{compare_flows, is_canonically_sorted};
use super::types::CashFlowSchedule;
use crate::scaled::{add_scaled_i128, scaled_money};
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use smallvec::SmallVec;

impl CashFlowSchedule {
    /// Outstanding balance after each unique date, including amortization, PIK, and draws/repays.
    ///
    /// # Balance Changes
    ///
    /// - **Amortization**: Reduces outstanding (stored as positive amounts)
    /// - **PIK**: Increases outstanding (capitalizes into principal)
    /// - **Notional**: Draws are negative (increase outstanding), repays are positive
    ///
    /// Every principal row moves the balance by its explicit delta from the
    /// opening `notional.initial`; an issue funding row whose principal the
    /// opening notional already holds carries a zero delta (record
    /// CORE-CONVENTIONS-015 #4, #5).
    ///
    /// # Negative Balances
    ///
    /// Replays starting from a non-negative opening notional must stay
    /// non-negative at the close of every economic balance date; over-repayments
    /// return [`Error::Validation`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if a non-negative notional goes negative
    /// at the close of any balance date, or on a currency mismatch between
    /// flows and notional or decimal overflow during replay.
    pub fn outstanding_by_date(&self) -> Result<Vec<(Date, Money)>> {
        self.require_tracked_principal()?;
        replay_balances(
            &self.flows,
            self.notional.initial,
            Vec::new,
            |path, date, balance| {
                if path.is_empty() {
                    path.reserve(self.flows.len());
                }
                path.push((date, balance));
            },
        )
    }

    /// Return the outstanding principal at each requested date.
    ///
    /// Replays economic principal dates once, then joins sorted query dates
    /// to the path in linear time. Before its first event, the balance is the
    /// schedule's opening notional; on an event date, its closing balance is used.
    ///
    /// # Arguments
    ///
    /// * `dates` - Nondecreasing balance snapshot dates; duplicate dates return
    ///   duplicate balances. Empty input returns an empty vector.
    ///
    /// # Returns
    ///
    /// Principal balances in the representative notional currency, in the
    /// same order and with the same length as `dates`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for unsorted dates or untracked principal,
    /// and propagates currency mismatches or decimal overflow from balance replay.
    pub fn outstanding_at_dates(&self, dates: &[Date]) -> Result<Vec<Money>> {
        self.snapshots(dates, std::convert::identity)
    }

    pub(super) fn outstanding_f64_at_dates(&self, dates: &[Date]) -> Result<Vec<f64>> {
        self.snapshots(dates, |balance| balance.amount())
    }

    fn snapshots<T: Copy>(&self, dates: &[Date], convert: impl Fn(Money) -> T) -> Result<Vec<T>> {
        if !dates.is_sorted() {
            return Err(Error::Validation(
                "outstanding snapshot dates must be sorted".into(),
            ));
        }
        self.require_tracked_principal()?;
        let initial = self.notional.initial;
        let (mut out, last) = replay_balances(
            &self.flows,
            initial,
            || (Vec::with_capacity(dates.len()), initial),
            |(out, held), date, closing| {
                // A query on an event date takes that day's closing balance.
                let mut end = out.len();
                while end < dates.len() && dates[end] < date {
                    end += 1;
                }
                if end > out.len() {
                    out.resize(end, convert(*held));
                }
                *held = closing;
            },
        )?;
        if out.len() < dates.len() {
            out.resize(dates.len(), convert(last));
        }
        Ok(out)
    }

    fn require_tracked_principal(&self) -> Result<()> {
        if self.meta.untracked_principal {
            return Err(Error::Validation(
                "this cash collection has no tracked principal balance".into(),
            ));
        }
        Ok(())
    }

    /// Opening balance on `as_of`, excluding movements effective that day.
    pub(super) fn closing_balance_before(&self, as_of: Date) -> Result<Money> {
        let initial = self.notional.initial;
        replay_balances(
            &self.flows,
            initial,
            || initial,
            |held, date, closing| {
                if date < as_of {
                    *held = closing;
                }
            },
        )
    }

    /// Outstanding principal before and after each flow, aligned with
    /// [`Self::get_flows`].
    ///
    /// Closing stock follows the exact economic-date totals from
    /// [`Self::outstanding_by_date`]. Principal-row pairs show the explicit
    /// deltas in canonical reporting order. Contractual intraday event priority
    /// is product-specific. When an intermediate reporting balance is negative or
    /// unrepresentable, the group's pairs are unavailable and subsequent dates
    /// start from the exact closing stock.
    ///
    /// A coupon with no principal movement shows the stock immediately before
    /// its accrual end. Other settlements with no movement show stock on their
    /// payment date. Their pair is unavailable if principal also changes that
    /// day and the order of the cash settlement is unspecified.
    ///
    /// # Returns
    ///
    /// One optional `(before, after)` pair per flow, in the notional currency.
    ///
    /// # Errors
    ///
    /// Returns an error for untracked principal, a negative end-of-day stock,
    /// a currency mismatch, or an unrepresentable exact closing stock.
    pub fn balances_by_flow(&self) -> Result<Vec<Option<(Money, Money)>>> {
        self.require_tracked_principal()?;
        let mut balances = vec![None; self.flows.len()];
        let mut path = Vec::with_capacity(self.flows.len());
        let initial = self.notional.initial;
        if !record_ordered_rows(&self.flows, initial, &mut balances, &mut path) {
            // Settlement dates and principal dates can run in different orders.
            balances.fill(None);
            path.clear();
            let order = balance_replay_order(&self.flows);
            let mut opening = initial;
            for group in order.chunk_by(|left, right| left.1 == right.1) {
                opening = record_group(&self.flows, opening, group, &mut balances, &mut path)?;
            }
        }

        let mut cursor = 0usize;
        for (flow, balance) in self.flows.iter().zip(&mut balances) {
            if flow.get_balance_date().is_none() {
                let (target, reject_same_day) = match flow.get_accrual() {
                    Some(accrual) => (accrual.get_end(), false),
                    None => (flow.get_date(), true),
                };
                if cursor == 0 || path[cursor - 1].0 < target {
                    while cursor < path.len() && path[cursor].0 < target {
                        cursor += 1;
                    }
                } else {
                    cursor = path.partition_point(|(date, _)| *date < target);
                }
                if reject_same_day && path.get(cursor).is_some_and(|(date, _)| *date == target) {
                    continue;
                }
                let held = cursor
                    .checked_sub(1)
                    .map_or(self.notional.initial, |last| path[last].1);
                *balance = Some((held, held));
            }
        }
        Ok(balances)
    }
}

/// Try the schedule order first. A later movement can change a previously
/// visited day's closing balance, so defer errors until ordered replay.
fn record_ordered_rows(
    flows: &[CashFlow],
    mut opening: Money,
    balances: &mut [Option<(Money, Money)>],
    path: &mut Vec<(Date, Money)>,
) -> bool {
    let mut group = SmallVec::<[(usize, Date); 4]>::new();
    for (idx, flow) in flows.iter().enumerate() {
        let Some(date) = flow.get_balance_date() else {
            continue;
        };
        if let Some(&(prev_idx, prev)) = group.last() {
            if date < prev || (date == prev && compare_flows(&flows[prev_idx], flow).is_gt()) {
                return false;
            }
            if date != prev {
                let Ok(closing) = record_group(flows, opening, &group, balances, path) else {
                    return false;
                };
                opening = closing;
                group.clear();
            }
        }
        group.push((idx, date));
    }
    group.is_empty() || record_group(flows, opening, &group, balances, path).is_ok()
}

fn record_group(
    flows: &[CashFlow],
    opening: Money,
    group: &[(usize, Date)],
    balances: &mut [Option<(Money, Money)>],
    path: &mut Vec<(Date, Money)>,
) -> Result<Money> {
    let date = group[0].1;
    if let [(index, _)] = group {
        let closing = match movement(&flows[*index]) {
            None => ensure_non_negative_closing(date, opening)?,
            Some(delta) => {
                let closing = add_single_principal_delta(opening, delta, date)?;
                path.push((date, closing));
                closing
            }
        };
        balances[*index] = Some((opening, closing));
        return Ok(closing);
    }

    // A day's net movement can be valid even when an intermediate row
    // would go negative or exceed the Decimal range.
    let closing = closing_balance_group(flows, opening, date, group)?;
    let mut current = opening;
    let mut moved = false;
    for &(index, _) in group {
        let delta = movement(&flows[index]);
        moved |= delta.is_some();
        let next = match delta {
            None => (!current.amount_decimal().is_sign_negative()).then_some(current),
            Some(d) => add_single_principal_delta(current, d, date).ok(),
        };
        let Some(next) = next else {
            for &(unavailable, _) in group {
                balances[unavailable] = None;
            }
            break;
        };
        balances[index] = Some((current, next));
        current = next;
    }
    if moved {
        path.push((date, closing));
    }
    Ok(closing)
}

#[inline]
fn movement(flow: &CashFlow) -> Option<Money> {
    flow.get_principal_delta()
        .filter(|d| !d.amount_decimal().is_zero())
}

#[inline]
fn non_negative_scaled_to_money(
    mantissa: i128,
    scale: u32,
    currency: finstack_quant_core::currency::Currency,
) -> Option<Money> {
    if mantissa < 0 {
        return None;
    }
    // Principal replay resets the scale whenever a balance is paid down to zero.
    scaled_money(mantissa, if mantissa == 0 { 0 } else { scale }, currency)
}

#[inline]
fn ensure_non_negative_closing(date: Date, closing: Money) -> Result<Money> {
    if closing.amount_decimal().is_sign_negative() {
        return Err(Error::Validation(format!(
            "principal repayments exceed outstanding on {date}: {}",
            closing.amount_decimal()
        )));
    }
    Ok(closing)
}

#[inline]
fn add_single_principal_delta(opening: Money, delta: Money, date: Date) -> Result<Money> {
    let currency = opening.currency();
    if delta.currency() != currency {
        return Err(Error::CurrencyMismatch {
            expected: currency,
            actual: delta.currency(),
        });
    }
    let op_dec = opening.amount_decimal();
    let d_dec = delta.amount_decimal();
    if let Some((sum_m, sum_s)) = add_scaled_i128(
        op_dec.mantissa(),
        op_dec.scale(),
        d_dec.mantissa(),
        d_dec.scale(),
    ) && let Some(closing) = non_negative_scaled_to_money(sum_m, sum_s, currency)
    {
        return Ok(closing);
    }
    let closing = opening.checked_sum_exact([delta])?;
    ensure_non_negative_closing(date, closing)
}

fn balance_replay_order(flows: &[CashFlow]) -> Vec<(usize, Date)> {
    let mut order: Vec<(usize, Date)> = Vec::with_capacity(flows.len());
    for (index, flow) in flows.iter().enumerate() {
        if let Some(date) = flow.get_balance_date() {
            order.push((index, date));
        }
    }
    if is_canonically_sorted(flows) {
        order.sort_unstable_by_key(|&(index, date)| (date, index));
    } else {
        order.sort_by(|&(left, left_date), &(right, right_date)| {
            left_date
                .cmp(&right_date)
                .then_with(|| compare_flows(&flows[left], &flows[right]))
        });
    }
    order
}

fn closing_balance_group(
    flows: &[CashFlow],
    opening: Money,
    date: Date,
    group: &[(usize, Date)],
) -> Result<Money> {
    let currency = opening.currency();
    let op_dec = opening.amount_decimal();
    let mut acc = Some((op_dec.mantissa(), op_dec.scale()));
    for &(index, _) in group {
        if let Some(delta) = movement(&flows[index]) {
            if delta.currency() != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: delta.currency(),
                });
            }
            if let Some((m, s)) = acc {
                let d_dec = delta.amount_decimal();
                acc = add_scaled_i128(m, s, d_dec.mantissa(), d_dec.scale());
            }
        }
    }
    if let Some((m, s)) = acc
        && let Some(closing) = non_negative_scaled_to_money(m, s, currency)
    {
        return Ok(closing);
    }
    let changes = group
        .iter()
        .filter_map(|&(index, _)| movement(&flows[index]));
    let closing = opening.checked_sum_exact(changes)?;
    ensure_non_negative_closing(date, closing)
}

/// Most schedules can stream their balances without a separate index.
/// Restart from a fresh output when a late event reopens a date or the
/// widened sum needs the exact, currency-checked implementation.
fn replay_balances<T>(
    flows: &[CashFlow],
    initial: Money,
    start: impl Fn() -> T,
    mut visit: impl FnMut(&mut T, Date, Money),
) -> Result<T> {
    let mut out = start();
    if try_stream_closing_balances(flows, initial, |date, balance| {
        visit(&mut out, date, balance)
    })
    .is_none()
    {
        out = start();
        let mut balance = initial;
        let order = balance_replay_order(flows);
        for group in order.chunk_by(|left, right| left.1 == right.1) {
            let date = group[0].1;
            balance = closing_balance_group(flows, balance, date, group)?;
            visit(&mut out, date, balance);
        }
    }
    Ok(out)
}

pub(super) fn validate_balances(flows: &[CashFlow], initial: Money) -> Result<()> {
    replay_balances(flows, initial, || (), |_, _, _| {})
}

fn try_stream_closing_balances(
    flows: &[CashFlow],
    initial: Money,
    mut visit: impl FnMut(Date, Money),
) -> Option<()> {
    let currency = initial.currency();
    let init_dec = initial.amount_decimal();
    let mut acc_m = init_dec.mantissa();
    let mut acc_s = init_dec.scale();
    let mut cur_date: Option<Date> = None;

    for flow in flows {
        let Some(bal_date) = flow.get_balance_date() else {
            continue;
        };
        match cur_date {
            None => {
                cur_date = Some(bal_date);
            }
            Some(prev) if bal_date > prev => {
                let closing = non_negative_scaled_to_money(acc_m, acc_s, currency)?;
                visit(prev, closing);
                if acc_m == 0 {
                    acc_s = 0;
                }
                cur_date = Some(bal_date);
            }
            Some(prev) if bal_date == prev => {}
            Some(_) => return None,
        }
        if let Some(delta) = movement(flow) {
            if delta.currency() != currency {
                return None;
            }
            let d_dec = delta.amount_decimal();
            let (next_m, next_s) = add_scaled_i128(acc_m, acc_s, d_dec.mantissa(), d_dec.scale())?;
            acc_m = next_m;
            acc_s = next_s;
        }
    }
    if let Some(last_date) = cur_date {
        let closing = non_negative_scaled_to_money(acc_m, acc_s, currency)?;
        visit(last_date, closing);
    }
    Some(())
}
