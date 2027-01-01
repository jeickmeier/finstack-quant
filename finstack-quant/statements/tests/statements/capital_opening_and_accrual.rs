//! Opening principal reconciliation and contractual accrued cash interest
//! (STATEMENTS-CAPITAL-003).
#![allow(clippy::expect_used)]

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CouponType, FloatingLegCompounding, RateSpec,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, PeriodId, StubKind, Tenor, build_periods,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    PaymentPriority, WaterfallSpec, calculate_period_flows, scheduled_opening_principal,
};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::fixed_income::BondConvention;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use time::Month;

use finstack_quant_statements::capital_structure::SuppliedSchedule;

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money")
}

/// A semi-annual ACT/ACT ISMA bond accrues its coupon by actual days over
/// the actual days of the coupon period. The accrual needs the coupon
/// frequency, which only the instrument's own earning terms supply.
#[test]
fn an_isma_bond_accrues_its_contractual_coupon_mid_period() {
    let bond = {
    let __issue = date(2025, Month::January, 15);
    let __maturity = date(2030, Month::January, 15);
    let __conv: finstack_quant_valuations::instruments::fixed_income::BondConvention = BondConvention::UsTreasury;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: __conv.frequency(),
                day_count: __conv.day_count(),
                business_day_convention: __conv.business_day_convention(),
                calendar_id: Some(__conv.calendar_id().unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID).into()),
                stub: __conv.stub_convention(),
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("UST".into())
            .notional(usd(1_000_000.0))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(__conv.quote_compounding())
            .discount_curve_id("USD-TREASURY".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: __conv.settlement_days(),
                settlement_calendar_id: match __conv {
                    finstack_quant_valuations::instruments::fixed_income::BondConvention::UsTreasury | finstack_quant_valuations::instruments::fixed_income::BondConvention::UsAgency => Some("ficc_gsd".into()),
                    _ => None,
                },
                ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                ex_coupon_after_record: __conv == finstack_quant_valuations::instruments::fixed_income::BondConvention::UkGilt,
                ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
            })
            .build()
    })
}
    .expect("treasury bond");
    assert_eq!(bond.cashflow_spec.day_count(), DayCount::ActActIsma);

    let cashflows = crate::support::bond_flows(
        [("UST", bond)],
        "2025Q1..Q3",
        date(2025, Month::January, 15),
    );
    let accrued = |quarter: u8| {
        cashflows
            .get_component(
                "accrued_interest",
                "UST",
                &PeriodId::quarter(2025, quarter).expect("quarter"),
            )
            .expect("accrued")
    };

    // The first coupon of 20,000 runs 15 January to 15 July, 181 days. The
    // Q1 close earns through 31 March, 76 days; the Q2 close through 30 June,
    // 167 days. July 15 through September 30 is 78 days of the next 184-day
    // period. The comparison tolerance is one USD cent.
    for (quarter, expected) in [
        (1, 8397.790055248619),
        (2, 18453.03867403315),
        (3, 8478.260869565218),
    ] {
        let amount = accrued(quarter);
        assert!((amount - expected).abs() < 0.01, "Q{quarter}: {amount}");
    }
}

fn term_loan() -> TermLoan {
    TermLoan::builder()
        .id("TL".into())
        .currency(Currency::USD)
        .notional_limit(usd(10_000_000.0))
        .issue_date(date(2025, Month::January, 1))
        .maturity(date(2030, Month::January, 1))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .expect("valid term loan")
}

/// Interest earned and not yet due is accrued. On its due date an unpaid
/// coupon stops being accrued and becomes arrears, which stay separate
/// until they are paid.
#[test]
fn an_unpaid_coupon_moves_from_accrued_to_arrears_at_its_due_date() {
    let month = |m: u8| PeriodId::month(2025, m).expect("month");
    let mut builder = ModelBuilder::new("arrears");
    builder.periods("2025M1..M5", None).expect("periods");
    // No cash until May.
    let cash: Vec<(PeriodId, AmountOrScalar)> = (1..=5)
        .map(|m| {
            let amount = if m == 5 { 1_000_000.0 } else { 0.0 };
            (month(m), AmountOrScalar::scalar(amount))
        })
        .collect();
    builder.value("cash", &cash);
    builder
        .compute("accrued", "cs.accrued_interest.TL")
        .expect("formula");
    builder
        .compute("arrears", "cs.interest_arrears.TL")
        .expect("formula");
    builder
        .compute("paid", "cs.interest_expense_cash.TL")
        .expect("formula");
    builder.add_debt("TL", FinancialStatementInstrument::TermLoan(term_loan()));
    builder.waterfall(WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        available_cash_node: "cash".into(),
        ..Default::default()
    });
    let model = builder.build().expect("model");
    let results = Evaluator::new().evaluate(&model).expect("evaluation");
    let get = |node: &str, m: u8| results.get(node, &month(m)).expect("value");
    let close = |actual: f64, expected: f64| {
        assert!((actual - expected).abs() < 0.01, "{actual} vs {expected}");
    };
    // ACT/360 at 5% on USD 10m. All ledger amounts below are in USD.

    // March closes the day before the first coupon is due, earning through
    // 31 March: all 90 days, nothing overdue.
    close(get("accrued", 3), 125000.);
    close(get("arrears", 3), 0.0);
    // The 90-day coupon falls due on 1 April with no cash to pay it. It is
    // arrears, and the accrual holds only April's own 30 days.
    close(get("paid", 4), 0.0);
    close(get("arrears", 4), 125000.);
    close(get("accrued", 4), 41666.66666666667);
    // May pays the carried coupon: no arrears remain and the accrual is the
    // 61 days earned since 1 April.
    close(get("paid", 5), 125000.);
    close(get("arrears", 5), 0.0);
    close(get("accrued", 5), 84722.22222222222);
}

/// Newly issued and redrawn debt closes on the dated schedule: every
/// funding, repayment and capitalization moves the balance on its
/// balance-effective date, whether its cash settles early or late.
#[test]
fn new_funding_and_redraws_close_on_balance_dates_not_cash_dates() {
    let principal_row = |cash_date: Date, balance_date: Date, cash: f64, delta: f64| {
        CashFlowParams::new(cash_date, None, usd(cash), CFKind::Notional, 0.0, None)
            .with_principal(usd(delta), balance_date)
            .build()
            .expect("valid principal row")
    };
    let issue = date(2025, Month::January, 15);
    let flows = vec![
        // Issued on 15 January for cash the same day.
        principal_row(issue, issue, -100.0, 100.0),
        // Repaid on 20 February; the cash settles late, on 5 April.
        principal_row(
            date(2025, Month::April, 5),
            date(2025, Month::February, 20),
            100.0,
            -100.0,
        ),
        // Redrawn on 2 April; the cash arrived early, on 28 March.
        principal_row(
            date(2025, Month::March, 28),
            date(2025, Month::April, 2),
            -60.0,
            60.0,
        ),
        // Interest capitalized on 31 March.
        CashFlowParams::new(
            date(2025, Month::March, 31),
            None,
            Money::zero(Currency::USD),
            CFKind::Pik,
            0.0,
            None,
        )
        .with_principal(usd(5.0), date(2025, Month::March, 31))
        .build()
        .expect("valid capitalization"),
    ];
    let schedule = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2025 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(0.0, Currency::USD).expect("notional"),
            through_date: time::macros::date!(2025 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");
    let instrument = term_loan();
    let periods = build_periods("2025Q1..Q2", None)
        .expect("periods")
        .into_periods();
    let market = MarketContext::new();
    let flows_of = |index: usize, opening: Money| {
        calculate_period_flows(
            &instrument,
            &periods[index],
            opening,
            &market,
            issue,
            Some(SuppliedSchedule::holder(&schedule)),
        )
    };

    // Q1: issued 100, repaid 100 on its balance date, capitalized 5. The late
    // repayment cash and the early redraw cash do not move the balance.
    let opening = scheduled_opening_principal(&schedule, periods[0].get_start()).expect("opening");
    assert_eq!(opening.amount(), 0.0);
    let (q1, q1_close, q1_funding) = flows_of(0, opening).expect("Q1");
    assert_eq!(q1_close.amount(), 5.0);
    assert_eq!(q1_funding.amount(), 100.0);
    assert_eq!(q1.principal_payment.amount(), 0.0);
    assert_eq!(q1.interest_expense_pik.amount(), 5.0);

    // Q2 opens where Q1 closed: the redraw is effective on 2 April and the
    // repayment cash of 100 settles on 5 April without moving the balance.
    assert_eq!(
        scheduled_opening_principal(&schedule, periods[1].get_start())
            .expect("opening")
            .amount(),
        5.0
    );
    let (q2, q2_close, q2_funding) = flows_of(1, q1_close).expect("Q2");
    assert_eq!(q2_close.amount(), 65.0);
    assert_eq!(q2_funding.amount(), 60.0);
    assert_eq!(q2.principal_payment.amount(), 100.0);

    // A ledger that disagrees with the schedule at the boundary is an error.
    let error = flows_of(1, usd(105.0))
        .expect_err("the ledger must agree with the schedule")
        .to_string();
    for needle in ["instrument 'TL'", "2025Q2", "USD", "105", "carries 5 USD"] {
        assert!(error.contains(needle), "{needle}: {error}");
    }
}

/// The record's example on a dated schedule: a 20 reduction effective
/// 31 March on a 100 instrument is due on 15 April, and 10 due on 20 March
/// reduces the face on 10 April (STATEMENTS-CAPITAL-004).
#[test]
fn principal_cash_and_face_are_reported_on_their_own_dates() {
    let repayment = |cash_date: Date, balance_date: Date, amount: f64| {
        CashFlowParams::new(
            cash_date,
            None,
            usd(amount),
            CFKind::Amortization,
            0.0,
            None,
        )
        .with_principal(usd(-amount), balance_date)
        .build()
        .expect("valid repayment")
    };
    let schedule = CashFlowSchedule::from_flows(
        vec![
            repayment(
                date(2025, Month::March, 20),
                date(2025, Month::April, 10),
                10.0,
            ),
            repayment(
                date(2025, Month::April, 15),
                date(2025, Month::March, 31),
                20.0,
            ),
        ],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: time::macros::date!(2025 - 01 - 01),
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                .expect("notional"),
            through_date: time::macros::date!(2025 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(date(2024, Month::January, 1)),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");
    let instrument = term_loan();
    let periods = build_periods("2025M3..M4", None)
        .expect("periods")
        .into_periods();
    let market = MarketContext::new();
    let read = |index: usize, opening: Money| {
        calculate_period_flows(
            &instrument,
            &periods[index],
            opening,
            &market,
            date(2025, Month::January, 1),
            Some(SuppliedSchedule::holder(&schedule)),
        )
        .expect("period flows")
    };

    // March: the 20 reduction is effective, its cash is owed and not yet
    // due; the 10 was paid ahead of its reduction and is reserved.
    let (march, march_close, _) = read(0, usd(100.0));
    assert_eq!(march_close.amount(), 80.0);
    assert_eq!(march.principal_payment.amount(), 10.0);
    assert_eq!(march.principal_pending, Some(usd(20.0)));
    assert_eq!(march.principal_advance_reserve, Some(usd(10.0)));
    assert_eq!(march.principal_arrears, Some(usd(0.0)));

    // April: the 20 is paid without moving the balance again, and the 10
    // reduction takes effect and releases its reserve.
    let (april, april_close, _) = read(1, march_close);
    assert_eq!(april_close.amount(), 70.0);
    assert_eq!(april.principal_payment.amount(), 20.0);
    assert_eq!(april.principal_pending, Some(usd(0.0)));
    assert_eq!(april.principal_advance_reserve, Some(usd(0.0)));
}

/// A cash pool that reads its own waterfall's payment through an alias is
/// rejected before any period runs (STATEMENTS-CAPITAL-006).
#[test]
fn a_pool_that_reads_its_own_payment_through_an_alias_is_rejected() {
    let build = |paid_formula: &str| {
        let mut builder = ModelBuilder::new("pool");
        builder.periods("2025Q1..Q2", None).expect("periods");
        let ebitda: Vec<(PeriodId, AmountOrScalar)> = (1..=2)
            .map(|q| {
                (
                    PeriodId::quarter(2025, q).expect("quarter"),
                    AmountOrScalar::amount(1_000_000.0, Currency::USD).expect("amount"),
                )
            })
            .collect();
        builder.value("ebitda", &ebitda);
        builder.compute("paid", paid_formula).expect("formula");
        builder.compute("net", "ebitda - paid").expect("formula");
        builder.compute("cash", "net").expect("formula");
        builder.add_debt("TL", FinancialStatementInstrument::TermLoan(term_loan()));
        builder.waterfall(WaterfallSpec {
            available_cash_node: "cash".into(),
            ..Default::default()
        });
        builder.build()
    };

    // The prior period's payment is committed and may fund the pool.
    let lagged = build("coalesce(lag(cs.principal_payment.TL, 1), 0 * ebitda)").expect("model");
    Evaluator::new().evaluate(&lagged).expect("lagged pool");

    // The same period's payment is an output of the waterfall it would fund.
    let error = match build("cs.interest_expense_cash.TL") {
        Ok(model) => Evaluator::new()
            .evaluate(&model)
            .expect_err("pool reads its own payment"),
        Err(error) => error,
    }
    .to_string();
    assert!(error.contains("cs.interest_expense_cash.TL"), "{error}");
    assert!(error.contains("cash -> net -> paid"), "{error}");
}

#[test]
fn sofr_loan_reporting_excludes_rates_after_the_period_close() {
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_core::dates::Period;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use time::macros::date;

    let mut loan = term_loan();
    loan.issue_date = date!(2025 - 03 - 03);
    loan.maturity = date!(2025 - 03 - 31);
    loan.frequency = Tenor::monthly();
    loan.stub = StubKind::ShortBack;
    let spec = FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp: 0.into(),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    };

    loan.rate = RateSpec::Floating(spec);
    loan.notional_limit = usd(100_000_000.0);
    let cutoff = date!(2025 - 03 - 17);
    // The reporting day [2025-03-16, 2025-03-17) closes the day before the
    // cutoff and earns through March 16, on the published fixings alone.
    let period = Period::new(
        PeriodId::day(2025, 75).expect("March 16"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");
    let history = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        (0..14)
            .map(|n| (loan.issue_date + time::Duration::days(n), 0.02))
            .collect(),
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("SOFR history");
    for future in [0.06, 0.14] {
        let market = MarketContext::new()
            .insert(
                ForwardCurve::flat("USD-SOFR", cutoff, future, DayCount::Act360).expect("forward"),
            )
            .expect("market")
            .insert_series(history.clone())
            .with_published_fixings(cutoff, vec!["USD-SOFR".into()])
            .expect("publication");
        let (flows, _, _) =
            calculate_period_flows(&loan, &period, loan.notional_limit, &market, cutoff, None)
                .expect("March 16 period close");
        assert!(
            (flows.accrued_interest.amount() - 77_804.02).abs() < 0.005,
            "earned {} at forward {future}",
            flows.accrued_interest
        );
    }
}
