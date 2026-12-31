//! Atomic closing stock by principal date, independent of payment order.
use super::types::{CashFlowSchedule, Opening};
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};

impl CashFlowSchedule {
    /// Return the opening date's closing stock and each later date with nonzero effects.
    ///
    /// # Errors
    ///
    /// Untracked event collections have no closing stock. Propagates exact replay errors.
    pub fn outstanding_by_date(&self) -> Result<Vec<(Date, Money)>> {
        let opening = self.require_opening()?;
        let mut path = vec![(opening.opening_date, opening.balance)];
        replay(self.get_flows(), opening, |date, balance| {
            if date == opening.opening_date {
                path[0].1 = balance;
            } else {
                path.push((date, balance));
            }
        })?;
        Ok(path)
    }

    /// Return exact closing stock on requested economic dates.
    ///
    /// # Arguments
    ///
    /// * `dates` - Nondecreasing dates in the inclusive coverage interval. Duplicates are preserved.
    ///
    /// # Errors
    ///
    /// Rejects untracked principal even for empty queries, unsorted dates and uncovered dates.
    pub fn outstanding_at_dates(&self, dates: &[Date]) -> Result<Vec<Money>> {
        let opening = self.require_opening()?;
        if !dates.is_sorted() {
            return Err(Error::Validation(
                "outstanding snapshot dates must be sorted".into(),
            ));
        }
        if dates
            .first()
            .is_some_and(|date| *date < opening.opening_date)
            || dates
                .last()
                .is_some_and(|date| *date > opening.through_date)
        {
            return Err(Error::Validation(
                "balance query outside principal coverage".into(),
            ));
        }
        let path = self.outstanding_by_date()?;
        let mut index = 0;
        Ok(dates
            .iter()
            .map(|date| {
                while index + 1 < path.len() && path[index + 1].0 <= *date {
                    index += 1;
                }
                path[index].1
            })
            .collect())
    }

    fn require_opening(&self) -> Result<Opening> {
        self.get_opening().copied().ok_or_else(|| {
            Error::Validation("this cash collection has no tracked principal balance".into())
        })
    }
}

pub(super) fn replay(
    flows: &[CashFlow],
    opening: Opening,
    mut visit: impl FnMut(Date, Money),
) -> Result<()> {
    if opening.opening_date > opening.through_date
        || opening.balance.amount_decimal().is_sign_negative()
    {
        return Err(Error::Validation(
            "invalid opening balance or principal coverage".into(),
        ));
    }
    let mut movements = Vec::new();
    for flow in flows {
        if let Some(delta) = flow
            .get_principal_delta()
            .filter(|value| !value.amount_decimal().is_zero())
        {
            let date = flow
                .get_balance_date()
                .ok_or_else(|| Error::Validation("missing principal date".into()))?;
            if !(opening.opening_date..=opening.through_date).contains(&date) {
                return Err(Error::Validation(format!(
                    "principal movement on {date} outside coverage"
                )));
            }
            movements.push((date, delta));
        }
    }
    movements.sort_unstable_by_key(|(date, _)| *date);
    let mut balance = opening.balance;
    for group in movements.chunk_by(|a, b| a.0 == b.0) {
        let date = group[0].0;
        balance = balance.checked_sum_exact(group.iter().map(|(_, delta)| *delta))?;
        if balance.amount_decimal().is_sign_negative() {
            return Err(Error::Validation(format!(
                "principal repayments exceed outstanding on {date}: {}",
                balance.amount_decimal()
            )));
        }
        visit(date, balance);
    }
    Ok(())
}
