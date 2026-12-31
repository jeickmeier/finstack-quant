use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Period, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_statements::capital_structure::{SuppliedSchedule, calculate_period_flows};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use time::Month;

fn test_schedule(flows: Vec<CashFlow>, notional: f64, issue_date: Date) -> CashFlowSchedule {
    CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue_date,
            balance: finstack_quant_core::money::Money::new(notional, Currency::USD)
                .expect("valid notional fixture"),
            through_date: time::macros::date!(2035 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(issue_date),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture")
}

#[test]
fn record_015_residual_coupon_cannot_borrow_issue_and_payment_dates() {
    let issue = time::macros::date!(2025 - 01 - 01);
    let period = Period::new(
        PeriodId::quarter(2025, 1).unwrap(),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .unwrap();
    let coupon = CashFlowParams::new(
        time::macros::date!(2025 - 07 - 01),
        None,
        Money::from((50_000_i64, Currency::USD)),
        CFKind::Fixed,
        0.5,
        None,
    )
    .build()
    .unwrap();
    let schedule = test_schedule(vec![coupon], 1_000_000.0, issue);
    let error = calculate_period_flows(
        &Bond::example().unwrap(),
        &period,
        Money::from((1_000_000_i64, Currency::USD)),
        &MarketContext::new(),
        issue,
        Some(SuppliedSchedule::holder(&schedule)),
    )
    .expect_err("cash is known but its contractual earning period is absent");
    assert!(
        error
            .to_string()
            .contains("requires its contractual accrual period"),
        "{error}"
    );
}

#[test]
fn negative_debt_coupon_is_booked_as_issuer_income() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let period = Period::new(
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");

    let schedule = test_schedule(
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
    );

    let market_ctx = MarketContext::new();
    let (breakdown, _, _) = calculate_period_flows(
        &Bond::example().expect("valid bond"),
        &period,
        Money::from((1_000_000_i64, Currency::USD)),
        &market_ctx,
        start,
        Some(SuppliedSchedule::holder(&schedule)),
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
    let period = Period::new(
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");
    let pay_date = Date::from_calendar_date(2025, Month::February, 15).expect("valid date");

    // Pay fixed 4% (outflow), receive floating 5.3% (inflow) => net receipt.
    let schedule = test_schedule(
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
    );

    let swap = finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::example()
        .expect("valid IRS fixture");
    let market_ctx = MarketContext::new();
    let (breakdown, _, _) = calculate_period_flows(
        &swap,
        &period,
        Money::from((1_000_000_i64, Currency::USD)),
        &market_ctx,
        start,
        Some(SuppliedSchedule::holder(&schedule)),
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
    let period = Period::new(
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");
    let pay_date = Date::from_calendar_date(2025, Month::February, 15).expect("valid date");

    // Pay fixed 4% (outflow), receive floating 1% (inflow) => net payment.
    let schedule = test_schedule(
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
    );

    let swap = finstack_quant_valuations::instruments::rates::irs::InterestRateSwap::example()
        .expect("valid IRS fixture");
    let market_ctx = MarketContext::new();
    let (breakdown, _, _) = calculate_period_flows(
        &swap,
        &period,
        Money::from((1_000_000_i64, Currency::USD)),
        &market_ctx,
        start,
        Some(SuppliedSchedule::holder(&schedule)),
    )
    .expect("period flow calculation should succeed");

    assert_eq!(breakdown.interest_expense_cash.amount(), 30_000.0);
    assert_eq!(breakdown.interest_income_cash_or_zero().amount(), 0.0);
}

#[test]
fn calculate_period_flows_zero_opening_balance_preserves_new_draws() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let period = Period::new(
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");

    let schedule = test_schedule(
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
                Money::from((100_000_i64, Currency::USD)),
                Date::from_calendar_date(2025, Month::February, 15).expect("valid date"),
            )
            .build()
            .expect("valid cashflow")
        }],
        0.0,
        start,
    );

    let market_ctx = MarketContext::new();
    let (breakdown, closing_balance, _) = calculate_period_flows(
        &Bond::example().expect("valid bond"),
        &period,
        Money::from((0_i64, Currency::USD)),
        &market_ctx,
        start,
        Some(SuppliedSchedule::holder(&schedule)),
    )
    .expect("period flow calculation should succeed");

    assert_eq!(breakdown.interest_expense_cash.amount(), 0.0);
    assert_eq!(breakdown.principal_payment.amount(), 0.0);
    assert_eq!(breakdown.debt_balance.amount(), 100_000.0);
    assert_eq!(closing_balance.amount(), 100_000.0);
}

/// Payments exactly on the quarter boundary belong to the new quarter.
/// B2 used a post-payment opening that inflated subsequent cash flows.
#[test]
fn boundary_dated_amortization_matches_raw_schedule_without_scale_warning() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::dates::{Tenor, build_periods};
    use finstack_quant_core::math::Compounding;
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    use time::macros::date;

    let issue = date!(2025 - 01 - 01);
    let bond = Bond::builder()
        .id("QUARTERLY".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(date!(2026 - 01 - 01))
        .cashflow_spec(CashflowSpec::amortizing(
            CashflowSpec::fixed(0.04, Tenor::quarterly(), DayCount::Thirty360).unwrap(),
            AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: rust_decimal::Decimal::new(1, 1),
            },
        ))
        .quote_compounding(Compounding::QUARTERLY)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .unwrap();
    let market = MarketContext::new();
    let periods = build_periods("2025Q2..Q4", None).unwrap().into_periods();
    assert_eq!(periods.len(), 3);
    // 30/360, 1% per quarter on the opening face. USD 100k of principal
    // paid April 1, July 1 and October 1. January redemption is outside 2025.
    for (period, (open, coupon, close)) in periods.iter().zip([
        (1_000_000_i64, 10_000_i64, 900_000_i64),
        (900_000, 9_000, 800_000),
        (800_000, 8_000, 700_000),
    ]) {
        let (flows, closing, funded) = calculate_period_flows(
            &bond,
            period,
            Money::from((open, Currency::USD)),
            &market,
            issue,
            None,
        )
        .unwrap();
        assert_eq!(
            flows.interest_expense_cash,
            Money::from((coupon, Currency::USD))
        );
        assert_eq!(
            flows.principal_payment,
            Money::from((100_000_i64, Currency::USD))
        );
        assert_eq!(flows.debt_balance, Money::from((close, Currency::USD)));
        assert_eq!(closing, Money::from((close, Currency::USD)));
        assert_eq!(funded, Money::zero(Currency::USD));
    }
}

/// The ledger and the dated schedule must agree on the principal carried
/// into a period: a disagreement names both amounts and nothing is
/// rescaled.
#[test]
fn an_opening_balance_that_disagrees_with_the_schedule_is_an_error() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let period = Period::new(
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");
    let issue = Date::from_calendar_date(2024, Month::October, 1).expect("valid date");
    let schedule = test_schedule(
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
    );
    let market_ctx = MarketContext::new();
    let flows = |opening: i64| {
        calculate_period_flows(
            &Bond::example().expect("valid bond"),
            &period,
            Money::from((opening, Currency::USD)),
            &market_ctx,
            start,
            Some(SuppliedSchedule::holder(&schedule)),
        )
    };

    // Agreement: the coupon is read from the schedule as it stands.
    let (breakdown, closing, _) = flows(1_000_000).expect("agreeing opening");
    assert_eq!(breakdown.interest_expense_cash.amount(), 50_000.0);
    assert_eq!(closing.amount(), 1_000_000.0);

    // Half the scheduled principal used to halve the coupon.
    for opening in [500_000, 0, 1_100_000] {
        let error = flows(opening).expect_err("mismatched opening").to_string();
        for needle in [
            "instrument 'US912828XG33'",
            "2025Q1",
            "USD",
            &opening.to_string(),
            "1000000",
        ] {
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
    let period = Period::new(
        PeriodId::quarter(2025, 1).expect("valid period fixture"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");

    let schedule = test_schedule(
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
                    .with_principal(Money::from((-100_000_i64, Currency::USD)), start)
                    .build()
                    .expect("valid cashflow")
            },
        ],
        1_000_000.0,
        issue,
    );

    let market_ctx = MarketContext::new();
    let outstanding_path = schedule.outstanding_by_date().expect("outstanding path");
    assert_eq!(
        outstanding_path,
        [
            (issue, Money::from((1_000_000_i64, Currency::USD))),
            (start, Money::from((900_000_i64, Currency::USD))),
        ]
    );
    let scheduled_opening =
        finstack_quant_statements::capital_structure::scheduled_opening_principal(&schedule, start)
            .expect("scheduled opening");

    assert_eq!(
        scheduled_opening.amount(),
        1_000_000.0,
        "the < start snapshot is the pre-payment outstanding"
    );

    let (breakdown, _, _) = calculate_period_flows(
        &Bond::example().expect("valid bond"),
        &period,
        scheduled_opening,
        &market_ctx,
        issue,
        Some(SuppliedSchedule::holder(&schedule)),
    )
    .expect("period flow calculation should succeed");

    assert_eq!(breakdown.interest_expense_cash.amount(), 20_000.0);
    assert_eq!(breakdown.principal_payment.amount(), 100_000.0);
}
