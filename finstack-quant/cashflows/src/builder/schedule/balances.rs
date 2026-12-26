//! Principal replay by economic date, independent of cash settlement order.

use super::ordering::compare_flows;
use super::types::CashFlowSchedule;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};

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
        let mut path = Vec::new();
        replay_balances(&self.flows, self.notional.initial, |date, balance| {
            path.push((date, balance));
        })?;
        Ok(path)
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
        if !dates.is_sorted() {
            return Err(Error::Validation(
                "outstanding snapshot dates must be sorted".into(),
            ));
        }
        let path = self.outstanding_by_date()?;
        Ok(dates
            .iter()
            .map(|date| {
                // A query on an event date takes that day's closing balance.
                path[..path.partition_point(|(event, _)| event <= date)]
                    .last()
                    .map_or(self.notional.initial, |&(_, balance)| balance)
            })
            .collect())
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
        let mut held = self.notional.initial;
        replay_balances(&self.flows, held, |date, closing| {
            if date < as_of {
                held = closing;
            }
        })?;
        Ok(held)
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
        let mut path = Vec::new();
        let mut opening = self.notional.initial;
        for group in balance_replay_order(&self.flows).chunk_by(|left, right| left.1 == right.1) {
            opening = record_group(&self.flows, opening, group, &mut balances, &mut path)?;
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

fn record_group(
    flows: &[CashFlow],
    opening: Money,
    group: &[(usize, Date)],
    balances: &mut [Option<(Money, Money)>],
    path: &mut Vec<(Date, Money)>,
) -> Result<Money> {
    let date = group[0].1;
    // A day's net movement can be valid even when an intermediate row
    // would go negative or exceed the Decimal range.
    let closing = closing_balance(opening, date, group.iter().map(|&(index, _)| &flows[index]))?;
    let mut current = opening;
    let mut moved = false;
    for &(index, _) in group {
        let delta = movement(&flows[index]);
        moved |= delta.is_some();
        let Ok(next) = closing_balance(current, date, [&flows[index]]) else {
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

fn movement(flow: &CashFlow) -> Option<Money> {
    flow.get_principal_delta()
        .filter(|d| !d.amount_decimal().is_zero())
}

fn balance_replay_order(flows: &[CashFlow]) -> Vec<(usize, Date)> {
    let mut order: Vec<(usize, Date)> = Vec::with_capacity(flows.len());
    for (index, flow) in flows.iter().enumerate() {
        if let Some(date) = flow.get_balance_date() {
            order.push((index, date));
        }
    }
    order.sort_by(|&(left, left_date), &(right, right_date)| {
        left_date
            .cmp(&right_date)
            .then_with(|| compare_flows(&flows[left], &flows[right]))
    });
    order
}

/// Apply one date's principal movements to its opening balance.
fn closing_balance<'a>(
    opening: Money,
    date: Date,
    flows: impl IntoIterator<Item = &'a CashFlow>,
) -> Result<Money> {
    let closing = opening.checked_sum_exact(flows.into_iter().filter_map(movement))?;
    if closing.amount_decimal().is_sign_negative() {
        return Err(Error::Validation(format!(
            "principal repayments exceed outstanding on {date}: {}",
            closing.amount_decimal()
        )));
    }
    Ok(closing)
}

/// Visit the closing balance of each economic date in turn.
fn replay_balances(
    flows: &[CashFlow],
    initial: Money,
    mut visit: impl FnMut(Date, Money),
) -> Result<()> {
    let mut balance = initial;
    for group in balance_replay_order(flows).chunk_by(|left, right| left.1 == right.1) {
        let date = group[0].1;
        balance = closing_balance(balance, date, group.iter().map(|&(index, _)| &flows[index]))?;
        visit(date, balance);
    }
    Ok(())
}

pub(super) fn validate_balances(flows: &[CashFlow], initial: Money) -> Result<()> {
    replay_balances(flows, initial, |_, _| {})
}
