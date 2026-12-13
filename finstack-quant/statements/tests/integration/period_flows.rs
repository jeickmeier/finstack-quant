use crate::support::ScheduleInstrument;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, Notional};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Period, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_statements::capital_structure::{SuppliedSchedule, calculate_period_flows};
use time::Month;

fn test_schedule(flows: Vec<CashFlow>, notional: f64, issue_date: Date) -> CashFlowSchedule {
    CashFlowSchedule::from_flows(
        flows,
        Notional::par(notional, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(issue_date),
            ..CashFlowMeta::default()
        },
    )
    .expect("valid schedule fixture")
}

#[test]
fn negative_debt_coupon_is_booked_as_issuer_income() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let period = Period {
        id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
        start,
        end,
        is_actual: false,
    };

    let instrument = ScheduleInstrument::new(test_schedule(
        vec![
            CashFlowParams::new(
                Date::from_calendar_date(2025, Month::February, 15).expect("valid date"),
                None,
                Money::from((-50_000_i64, Currency::USD)),
                CFKind::Fixed,
                0.25,
                None,
            )
            .with_accrual(
                finstack_quant_core::cashflow::CashFlowAccrual::new(
                    start,
                    time::macros::date!(2025 - 02 - 15),
                    DayCount::Act365F,
                    None,
                    Default::default(),
                )
                .expect("contractual fixture period"),
            )
            .build()
            .expect("valid cashflow"),
        ],
        1_000_000.0,
        start,
    ));

    let market_ctx = MarketContext::new();
    let (breakdown, _, _) = calculate_period_flows(
        &instrument,
        &period,
        Money::from((1_000_000_i64, Currency::USD)),
        &market_ctx,
        start,
        None,
    )
    .expect("period flow calculation should succeed");

    assert_eq!(breakdown.interest_expense_cash.amount(), 0.0);
    assert_eq!(breakdown.interest_income_cash_or_zero().amount(), 50_000.0);
}

/// A swap whose legs net to a *receipt* must not be booked as an expense.
///
/// Two-leg instruments emit both legs into one schedule as opposite-signed
/// flows. Netting them is correct, but taking `.abs()` of the net turned an
/// in-the-money hedge (pay-fixed while floating is higher) into a phantom
/// expense: P&L overstated by twice the receipt, and under a waterfall the
/// phantom expense consumed real cash in the Interest category. The receipt
/// belongs in `interest_income_cash`.
#[test]
fn swap_net_receipt_is_booked_as_income_not_expense() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let period = Period {
        id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
        start,
        end,
        is_actual: false,
    };
    let pay_date = Date::from_calendar_date(2025, Month::February, 15).expect("valid date");

    // Pay fixed 4% (outflow), receive floating 5.3% (inflow) => net receipt.
    let instrument = ScheduleInstrument::new(test_schedule(
        vec![
            CashFlowParams::new(
                pay_date,
                None,
                Money::from((-40_000_i64, Currency::USD)),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                pay_date,
                None,
                Money::from((53_000_i64, Currency::USD)),
                CFKind::Floating,
                0.25,
                None,
            )
            .build()
            .expect("valid cashflow"),
        ],
        1_000_000.0,
        start,
    ));

    let swap = finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::example()
        .expect("valid IRS fixture");
    let market_ctx = MarketContext::new();
    let (breakdown, _, _) = calculate_period_flows(
        &swap,
        &period,
        Money::from((1_000_000_i64, Currency::USD)),
        &market_ctx,
        start,
        Some(SuppliedSchedule::holder(&instrument.schedule)),
    )
    .expect("period flow calculation should succeed");

    assert_eq!(
        breakdown.interest_expense_cash.amount(),
        0.0,
        "a net receipt is not an interest expense"
    );
    assert_eq!(
        breakdown.interest_income_cash_or_zero().amount(),
        13_000.0,
        "the 13k net receipt must be booked as interest income"
    );
    assert_eq!(
        breakdown
            .net_interest_expense_cash()
            .expect("same currency")
            .amount(),
        -13_000.0,
        "net interest expense is negative when the hedge is in the money"
    );
}

/// A swap whose legs net to a payment stays an expense, with no income.
#[test]
fn swap_net_payment_is_booked_as_expense() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let period = Period {
        id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
        start,
        end,
        is_actual: false,
    };
    let pay_date = Date::from_calendar_date(2025, Month::February, 15).expect("valid date");

    // Pay fixed 4% (outflow), receive floating 1% (inflow) => net payment.
    let instrument = ScheduleInstrument::new(test_schedule(
        vec![
            CashFlowParams::new(
                pay_date,
                None,
                Money::from((-40_000_i64, Currency::USD)),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                pay_date,
                None,
                Money::from((10_000_i64, Currency::USD)),
                CFKind::Floating,
                0.25,
                None,
            )
            .build()
            .expect("valid cashflow"),
        ],
        1_000_000.0,
        start,
    ));

    let swap = finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::example()
        .expect("valid IRS fixture");
    let market_ctx = MarketContext::new();
    let (breakdown, _, _) = calculate_period_flows(
        &swap,
        &period,
        Money::from((1_000_000_i64, Currency::USD)),
        &market_ctx,
        start,
        Some(SuppliedSchedule::holder(&instrument.schedule)),
    )
    .expect("period flow calculation should succeed");

    assert_eq!(breakdown.interest_expense_cash.amount(), 30_000.0);
    assert_eq!(breakdown.interest_income_cash_or_zero().amount(), 0.0);
}

#[test]
fn calculate_period_flows_zero_opening_balance_preserves_new_draws() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let period = Period {
        id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
        start,
        end,
        is_actual: false,
    };

    let instrument = ScheduleInstrument::new(test_schedule(
        vec![{
            let cash = Money::from((-100_000_i64, Currency::USD));
            CashFlowParams::new(
                Date::from_calendar_date(2025, Month::February, 15).expect("valid date"),
                None,
                cash,
                CFKind::RevolvingDraw,
                0.0,
                None,
            )
            .with_principal(
                cash.checked_neg(),
                Date::from_calendar_date(2025, Month::February, 15).expect("valid date"),
            )
            .build()
            .expect("valid cashflow")
        }],
        0.0,
        start,
    ));

    let market_ctx = MarketContext::new();
    let (breakdown, closing_balance, _) = calculate_period_flows(
        &instrument,
        &period,
        Money::from((0_i64, Currency::USD)),
        &market_ctx,
        start,
        None,
    )
    .expect("period flow calculation should succeed");

    assert_eq!(breakdown.interest_expense_cash.amount(), 0.0);
    assert_eq!(breakdown.principal_payment.amount(), 0.0);
    assert_eq!(breakdown.debt_balance.amount(), 100_000.0);
    assert_eq!(closing_balance.amount(), 100_000.0);
}

/// Regression test for the scale-denominator off-by-one (review B2):
/// a quarterly amortizing loan whose payments land exactly on period
/// boundaries must produce per-period interest equal to the raw schedule
/// with scale = 1.0 and no `residual_scale_mismatch` warning. The old
/// `*d <= period.start` filter took the post-payment balance as the
/// scheduled opening, inflating every flow by opening/post-payment.
#[test]
fn boundary_dated_amortization_matches_raw_schedule_without_scale_warning() {
    let q_start = |q: u8| {
        let month = match q {
            1 => Month::January,
            2 => Month::April,
            3 => Month::July,
            _ => Month::October,
        };
        Date::from_calendar_date(2025, month, 1).expect("valid date")
    };
    let issue = q_start(1);

    // Quarterly amortizer: payments dated exactly on the period
    // boundaries Apr 1 / Jul 1 / Oct 1 (1% coupon on the pre-payment
    // balance + 100k amortization).
    let mut flows = Vec::new();
    let mut outstanding = 1_000_000.0;
    for q in 2..=4 {
        flows.push(
            CashFlowParams::new(
                q_start(q),
                None,
                Money::new(outstanding * 0.01, Currency::USD).expect("valid money fixture"),
                CFKind::Fixed,
                0.25,
                Some(0.04),
            )
            .with_accrual(
                finstack_quant_core::cashflow::CashFlowAccrual::new(
                    q_start(q - 1),
                    q_start(q),
                    DayCount::Act365F,
                    None,
                    Default::default(),
                )
                .expect("contractual fixture period"),
            )
            .build()
            .expect("valid cashflow"),
        );
        flows.push({
            let cash = Money::from((100_000_i64, Currency::USD));
            CashFlowParams::new(q_start(q), None, cash, CFKind::Amortization, 0.0, None)
                .with_principal(cash.checked_neg(), q_start(q))
                .build()
                .expect("valid cashflow")
        });
        outstanding -= 100_000.0;
    }
    let instrument = ScheduleInstrument::new(test_schedule(flows, 1_000_000.0, issue));

    let market_ctx = MarketContext::new();
    let mut opening = Money::from((1_000_000_i64, Currency::USD));
    // Q2..Q4 each contain one boundary-dated coupon + amortization.
    let expected_interest = [10_000.0, 9_000.0, 8_000.0];
    for (idx, q) in (2u8..=4).enumerate() {
        let end = if q == 4 {
            Date::from_calendar_date(2026, Month::January, 1).expect("valid date")
        } else {
            q_start(q + 1)
        };
        let period = Period {
            id: PeriodId::quarter(2025, q).expect("valid period fixture"),
            start: q_start(q),
            end,
            is_actual: false,
        };
        let (breakdown, closing, _) =
            calculate_period_flows(&instrument, &period, opening, &market_ctx, issue, None)
                .expect("period flow calculation should succeed");

        assert!(
            (breakdown.interest_expense_cash.amount() - expected_interest[idx]).abs() < 1e-9,
            "Q{q} interest should equal the raw schedule ({}), got {}",
            expected_interest[idx],
            breakdown.interest_expense_cash.amount()
        );
        assert!(
            (breakdown.principal_payment.amount() - 100_000.0).abs() < 1e-9,
            "Q{q} principal should equal the raw schedule"
        );
        opening = closing;
    }
}

/// The ledger and the dated schedule must agree on the principal carried
/// into a period: a disagreement names both amounts and nothing is
/// rescaled.
#[test]
fn an_opening_balance_that_disagrees_with_the_schedule_is_an_error() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let period = Period {
        id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
        start,
        end,
        is_actual: false,
    };
    let issue = Date::from_calendar_date(2024, Month::October, 1).expect("valid date");
    let instrument = ScheduleInstrument::new(test_schedule(
        vec![
            CashFlowParams::new(
                Date::from_calendar_date(2025, Month::February, 15).expect("valid date"),
                None,
                Money::from((50_000_i64, Currency::USD)),
                CFKind::Fixed,
                0.25,
                None,
            )
            .with_accrual(
                finstack_quant_core::cashflow::CashFlowAccrual::new(
                    issue,
                    time::macros::date!(2025 - 02 - 15),
                    DayCount::Act365F,
                    None,
                    Default::default(),
                )
                .expect("contractual fixture period"),
            )
            .build()
            .expect("valid cashflow"),
        ],
        1_000_000.0,
        issue,
    ));
    let market_ctx = MarketContext::new();
    let flows = |opening: i64| {
        calculate_period_flows(
            &instrument,
            &period,
            Money::from((opening, Currency::USD)),
            &market_ctx,
            start,
            None,
        )
    };

    // Agreement: the coupon is read from the schedule as it stands.
    let (breakdown, closing, _) = flows(1_000_000).expect("agreeing opening");
    assert_eq!(breakdown.interest_expense_cash.amount(), 50_000.0);
    assert_eq!(closing.amount(), 1_000_000.0);

    // Half the scheduled principal used to halve the coupon.
    for opening in [500_000, 0, 1_100_000] {
        let error = flows(opening).expect_err("mismatched opening").to_string();
        for needle in ["SCHEDULE", "2025Q1", "USD", &opening.to_string(), "1000000"] {
            assert!(error.contains(needle), "{needle}: {error}");
        }
    }
}

/// Coupon and amort dated on the first period start belong to that period
/// at contractual amounts when opening is the pre-payment `< start` snapshot.
#[test]
fn first_period_opening_books_boundary_dated_jan1_flows() {
    let issue = Date::from_calendar_date(2024, Month::October, 1).expect("valid date");
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
    let period = Period {
        id: PeriodId::quarter(2025, 1).expect("valid period fixture"),
        start,
        end,
        is_actual: false,
    };

    let instrument = ScheduleInstrument::new(test_schedule(
        vec![
            {
                let cash = Money::from((-1_000_000_i64, Currency::USD));
                CashFlowParams::new(issue, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(
                        finstack_quant_core::money::Money::zero(cash.currency()),
                        issue,
                    )
                    .build()
                    .expect("valid cashflow")
            },
            CashFlowParams::new(
                start,
                None,
                Money::from((20_000_i64, Currency::USD)),
                CFKind::Fixed,
                0.25,
                Some(0.08),
            )
            .with_accrual(
                finstack_quant_core::cashflow::CashFlowAccrual::new(
                    issue,
                    start,
                    DayCount::Act365F,
                    None,
                    Default::default(),
                )
                .expect("contractual fixture period"),
            )
            .build()
            .expect("valid cashflow"),
            {
                let cash = Money::from((100_000_i64, Currency::USD));
                CashFlowParams::new(start, None, cash, CFKind::Amortization, 0.0, None)
                    .with_principal(cash.checked_neg(), start)
                    .build()
                    .expect("valid cashflow")
            },
        ],
        1_000_000.0,
        issue,
    ));

    let market_ctx = MarketContext::new();
    let outstanding_path = instrument
        .schedule
        .outstanding_by_date()
        .expect("outstanding path");
    let scheduled_opening = outstanding_path
        .iter()
        .filter(|(d, _)| *d < period.start)
        .map(|(_, balance)| {
            if balance.amount() < 0.0 {
                Money::new(-balance.amount(), balance.currency()).expect("valid money fixture")
            } else {
                *balance
            }
        })
        .next_back()
        .unwrap_or(instrument.schedule.get_notional().initial);

    assert_eq!(
        scheduled_opening.amount(),
        1_000_000.0,
        "the < start snapshot is the pre-payment outstanding"
    );

    let (breakdown, _, _) = calculate_period_flows(
        &instrument,
        &period,
        scheduled_opening,
        &market_ctx,
        issue,
        None,
    )
    .expect("period flow calculation should succeed");

    assert_eq!(breakdown.interest_expense_cash.amount(), 20_000.0);
    assert_eq!(breakdown.principal_payment.amount(), 100_000.0);
}
