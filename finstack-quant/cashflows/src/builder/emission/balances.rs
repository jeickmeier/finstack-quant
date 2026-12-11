//! Principal intervals used by coupon and fee accrual.

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// Principal balance intervals over an accrual window, stored inline on the
/// stack for the common single-segment case (zero heap allocation).
pub(super) enum BalanceSegments {
    Empty,
    Single([(Date, Date, Decimal); 1]),
    Many(Vec<(Date, Date, Decimal)>),
}

impl BalanceSegments {
    #[inline]
    pub(super) fn as_slice(&self) -> &[(Date, Date, Decimal)] {
        match self {
            Self::Empty => &[],
            Self::Single(one) => one.as_slice(),
            Self::Many(many) => many.as_slice(),
        }
    }
}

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
) -> BalanceSegments {
    if start >= end {
        return BalanceSegments::Empty;
    }
    if let Some(&(last_date, last_bal)) = history.last() {
        if last_date <= start {
            return BalanceSegments::Single([(start, end, last_bal)]);
        }
    } else {
        return BalanceSegments::Single([(start, end, fallback)]);
    }
    let first = history.partition_point(|(date, _)| *date <= start);
    let mut balance = first.checked_sub(1).map_or(fallback, |i| history[i].1);
    let mut segment_start = start;
    let mut many: Option<Vec<(Date, Date, Decimal)>> = None;
    for &(date, next_balance) in history[first..].iter().take_while(|(date, _)| *date < end) {
        if next_balance != balance {
            if segment_start < date {
                many.get_or_insert_with(|| Vec::with_capacity(4)).push((
                    segment_start,
                    date,
                    balance,
                ));
            }
            segment_start = date;
            balance = next_balance;
        }
    }
    match many {
        Some(mut vec) => {
            if segment_start < end {
                vec.push((segment_start, end, balance));
            }
            BalanceSegments::Many(vec)
        }
        None => {
            if segment_start < end {
                BalanceSegments::Single([(segment_start, end, balance)])
            } else {
                BalanceSegments::Empty
            }
        }
    }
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
pub(in crate::builder) fn post_modelled_principal(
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
