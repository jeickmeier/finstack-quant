//! Overnight and term loans, and the market whose fixings they roll.

use super::common::{forward_curve, rising_rate, schedule_params_with, usd};
use super::fixings::weekday_fixings;
use super::floating_rates::{sofr_rate, term_rate};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowBuilder, CashFlowSchedule, CouponType, FloatingCouponSpec,
    PrincipalExchange, ScheduleParams,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use time::Month;

pub(crate) fn quarterly_act360() -> ScheduleParams {
    schedule_params_with(Tenor::quarterly(), DayCount::Act360, |input| {
        input.stub = StubKind::ShortFront;
    })
}

/// Quarterly SOFR leg paid two business days after each adjusted accrual end.
pub(crate) fn quarterly_sofr_schedule() -> ScheduleParams {
    schedule_params_with(Tenor::quarterly(), DayCount::Act360, |input| {
        input.stub = StubKind::ShortFront;
        input.calendar_id = Some("usny".into());
        input.payment_lag_days = 2;
        input.adjust_accrual_dates = true;
    })
}

/// Builder of a bullet with both principal exchanges.
pub(crate) fn bullet(notional: Money, issue: Date, maturity: Date) -> CashFlowBuilder {
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(notional, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::None)
        .expect("valid amortization");
    builder
}

/// SOFR and 3M term curves with `history` weekday fixings of each index before
/// January 15, 2025, plus an optional later SOFR placeholder.
pub(crate) fn make_fixings_market(
    history: usize,
    sofr_placeholder: Option<(Date, f64)>,
) -> MarketContext {
    let origin = Date::from_calendar_date(2024, Month::December, 1).expect("valid curve origin");
    let fixing_series = |id: &str, observations| {
        ScalarTimeSeries::new(
            id,
            observations,
            Some(Currency::USD),
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("valid fixing series")
    };
    let mut sofr_fixings = weekday_fixings(
        Date::from_calendar_date(2025, Month::January, 13).expect("valid SOFR history end"),
        history,
    );
    sofr_fixings.extend(sofr_placeholder);
    let term_fixings = weekday_fixings(
        Date::from_calendar_date(2025, Month::January, 14).expect("valid term history end"),
        history,
    );

    MarketContext::new()
        .insert(forward_curve("USD-SOFR", origin, None, rising_rate))
        .expect("insert USD-SOFR curve")
        .insert(forward_curve(
            "USD-SOFR-3M",
            origin,
            Some(Tenor::quarterly()),
            |time| rising_rate(time) + 0.001 * time,
        ))
        .expect("insert USD-SOFR-3M curve")
        .insert_series(fixing_series("FIXING:USD-SOFR", sofr_fixings))
        .insert_series(fixing_series("FIXING:USD-SOFR-3M", term_fixings))
}

pub(crate) fn make_fixings_portfolio(
    market: &MarketContext,
    old_date: Date,
    n_schedules: usize,
) -> Vec<CashFlowSchedule> {
    (0..n_schedules)
        .map(|i| {
            let years = 3 + (i % 5) as i32;
            let notional = usd(1_000_000.0 + (i as f64) * 50_000.0);
            if i % 2 == 0 {
                let issue = old_date;
                let maturity = issue.add_months(years * 12).expect("valid maturity");
                let spread_bp = Decimal::from(100 + (i as i64 % 8) * 25);
                bullet(notional, issue, maturity)
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: sofr_rate(spread_bp),
                        coupon_type: CouponType::Cash,
                        schedule: quarterly_sofr_schedule(),
                    })
                    .expect("valid floating cf")
                    .build(Some(market), Some(old_date))
                    .expect("valid overnight schedule for fixing roll")
            } else {
                let slot = ((i / 2) % 10) as i64;
                let issue = old_date + time::Duration::days(7 + slot * 7);
                let maturity = issue.add_months(years * 12).expect("valid maturity");
                let spread_bp = Decimal::from(125 + (i as i64 % 8) * 25);
                bullet(notional, issue, maturity)
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: term_rate("USD-SOFR-3M", Some("sofr"), spread_bp),
                        coupon_type: CouponType::Cash,
                        schedule: quarterly_act360(),
                    })
                    .expect("valid floating cf")
                    .build(Some(market), Some(old_date))
                    .expect("valid term schedule for fixing roll")
            }
        })
        .collect()
}
