//! Balance lookups on a dated principal path that the caller already holds.

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;

/// Balance on `date` after that day's events, or `opening` before the first event.
///
/// `path` holds after-event balances in date order. One read of a tracked schedule
/// uses `CashFlowSchedule::outstanding_at_dates` instead.
pub(crate) fn balance_on(path: &[(Date, Money)], date: Date, opening: Money) -> Money {
    path[..path.partition_point(|(event, _)| *event <= date)]
        .last()
        .map_or(opening, |&(_, balance)| balance)
}

/// Principal that has left the interest-bearing balance by `date` but is paid
/// later, because its due date is not a business day.
pub(crate) fn principal_due_unpaid(schedule: &CashFlowSchedule, date: Date) -> f64 {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| {
            flow.get_balance_date()
                .is_some_and(|balance| balance <= date)
                && flow.get_date() > date
        })
        // The pending par is the explicit principal decrease.
        .map(|flow| {
            flow.get_principal_delta()
                .map_or(0.0, |delta| (-delta.amount()).max(0.0))
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::Month;

    #[test]
    fn reads_the_last_event_on_or_before_the_date_without_clamping() {
        let day = |d: u8| Date::from_calendar_date(2025, Month::January, d).expect("valid date");
        let usd = |amount: f64| Money::new(amount, Currency::USD).expect("valid money");
        let path = [(day(10), usd(60.0)), (day(20), usd(-5.0))];

        assert_eq!(balance_on(&path, day(5), usd(100.0)), usd(100.0));
        assert_eq!(balance_on(&path, day(10), usd(100.0)), usd(60.0));
        assert_eq!(balance_on(&path, day(15), usd(100.0)), usd(60.0));
        assert_eq!(balance_on(&path, day(20), usd(100.0)), usd(-5.0));
        assert_eq!(balance_on(&[], day(20), usd(100.0)), usd(100.0));
    }
}
