//! Principal intervals used by coupon and fee accrual.

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use smallvec::{SmallVec, smallvec};

/// Sample the economic outstanding balance in effect on `date`.
#[inline]
pub(super) fn balance_at(history: &[(Date, Decimal)], date: Date, fallback: Decimal) -> Decimal {
    if let Some(&(last_date, last_bal)) = history.last()
        && last_date <= date
    {
        return last_bal;
    }
    let first = history.partition_point(|(d, _)| *d <= date);
    first.checked_sub(1).map_or(fallback, |i| history[i].1)
}

/// Partition an accrual window only where the economic balance changes.
pub(super) fn balance_segments(
    history: &[(Date, Decimal)],
    start: Date,
    end: Date,
    fallback: Decimal,
) -> SmallVec<[(Date, Date, Decimal); 1]> {
    if start >= end {
        return SmallVec::new();
    }
    if let Some(&(last_date, last_bal)) = history.last() {
        if last_date <= start {
            return smallvec![(start, end, last_bal)];
        }
    } else {
        return smallvec![(start, end, fallback)];
    }
    let first = history.partition_point(|(date, _)| *date <= start);
    let mut balance = first.checked_sub(1).map_or(fallback, |i| history[i].1);
    let mut segment_start = start;
    let mut segments = SmallVec::new();
    for &(date, next_balance) in history[first..].iter().take_while(|(date, _)| *date < end) {
        if next_balance != balance {
            if segment_start < date {
                segments.push((segment_start, date, balance));
            }
            segment_start = date;
            balance = next_balance;
        }
    }
    segments.push((segment_start, end, balance));
    segments
}

pub(super) fn accrual_context_state(
    schedule: &super::super::specs::ScheduleParams,
    coupon_period: Option<(
        finstack_quant_core::dates::Date,
        finstack_quant_core::dates::Date,
    )>,
    is_termination: bool,
) -> finstack_quant_core::Result<finstack_quant_core::dates::DayCountContextState> {
    finstack_quant_core::dates::DayCountContextState::new(
        Some(schedule.calendar_id.to_string()),
        matches!(
            schedule.day_count,
            finstack_quant_core::dates::DayCount::ActActIsma
                | finstack_quant_core::dates::DayCount::Act365L
        )
        .then_some(schedule.frequency),
        None,
        coupon_period,
        Some(is_termination),
    )
}

/// Close a model-generated stock change using Money's representational precision.
/// Return the closing stock and the exact movement posted between the two stocks.
pub(crate) fn post_modelled_principal(
    opening: Money,
    change: Money,
) -> finstack_quant_core::Result<(Money, Money)> {
    let closing = opening.checked_add(change).map_err(|error| {
        finstack_quant_core::Error::Validation(format!(
            "outstanding principal exceeds its supported precision: {error}"
        ))
    })?;
    let posted = closing.checked_sum_exact([opening.checked_neg()])?;
    if posted.amount_decimal().is_zero() && !change.amount_decimal().is_zero() {
        return Err(finstack_quant_core::Error::Validation(
            "nonzero modelled principal movement is below the representable stock precision".into(),
        ));
    }
    Ok((closing, posted))
}

#[cfg(test)]
mod tests {
    use super::balance_segments;
    use rust_decimal_macros::dec;
    use time::macros::date;

    #[test]
    fn balance_intervals_are_half_open_and_skip_unchanged_balances() {
        let start = date!(2025 - 01 - 15);
        let draw = date!(2025 - 02 - 15);
        let repayment = date!(2025 - 03 - 15);
        let end = date!(2025 - 04 - 15);
        let history = [
            (start, dec!(100)),
            (draw, dec!(150)),
            (date!(2025 - 03 - 01), dec!(150)),
            (repayment, dec!(50)),
            (end, dec!(0)),
        ];
        assert!(balance_segments(&history, start, start, dec!(0)).is_empty());
        assert_eq!(
            balance_segments(&[], start, end, dec!(25)).as_slice(),
            &[(start, end, dec!(25))]
        );
        assert_eq!(
            balance_segments(&history[..1], start, end, dec!(0)).as_slice(),
            &[(start, end, dec!(100))]
        );
        assert_eq!(
            balance_segments(&history, start, end, dec!(0)).as_slice(),
            &[
                (start, draw, dec!(100)),
                (draw, repayment, dec!(150)),
                (repayment, end, dec!(50)),
            ]
        );
    }
}
