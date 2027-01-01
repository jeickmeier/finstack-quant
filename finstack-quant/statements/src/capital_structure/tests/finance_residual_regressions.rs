//! Financial regressions for residual coupon and principal-date reconstruction.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, PrincipalEventSpec, RateSpec,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, PeriodId, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{EcfSweepSpec, PaymentPriority, WaterfallSpec};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use time::macros::date;

const INSTRUMENT: &str = "LOAN";

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite fixture amount")
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected:.12}, got {actual:.12}"
    );
}

#[test]
fn model_preserves_economic_amortization_across_quarter_end_with_optional_sweep() {
    let issue = date!(2023 - 12 - 31);
    let maturity = date!(2024 - 12 - 31);
    let mut loan = TermLoan::example().expect("canonical term loan");
    loan.id = INSTRUMENT.into();
    loan.notional_limit = usd(100.0);
    loan.issue_date = issue;
    loan.maturity = maturity;
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act365F;
    loan.business_day_convention = BusinessDayConvention::Following;
    loan.calendar_id = Some("weekends_only".into());
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: Decimal::new(1, 1),
    };
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let schedule = loan
        .raw_cashflow_schedule(&market, issue)
        .expect("loan cashflows");
    for (economic, settlement) in [
        (date!(2024 - 03 - 31), date!(2024 - 04 - 01)),
        (date!(2024 - 06 - 30), date!(2024 - 07 - 01)),
    ] {
        let amortization = schedule
            .get_flows()
            .iter()
            .find(|flow| {
                flow.get_kind() == CFKind::Amortization
                    && flow.get_balance_date().expect("principal row balance date") == economic
            })
            .expect("scheduled quarter-end principal movement");
        assert_eq!(amortization.get_date(), settlement);
        assert_close(amortization.get_amount().amount(), 10.0);
    }

    let quarters: Vec<_> = (1..=4)
        .map(|quarter| PeriodId::quarter(2024, quarter).expect("valid quarter"))
        .collect();
    let cash: Vec<_> = quarters
        .iter()
        .map(|period| (*period, AmountOrScalar::scalar(1_000.0)))
        .collect();
    let ebitda: Vec<_> = quarters
        .iter()
        .enumerate()
        .map(|(index, period)| {
            (
                *period,
                AmountOrScalar::scalar(if index == 0 { 40.0 } else { 0.0 }),
            )
        })
        .collect();
    for (waterfall, sweep) in [(false, false), (true, false), (true, true)] {
        let mut builder = {
            let mut model_builder = ModelBuilder::new("quarter-end-principal");
            model_builder
                .periods("2024Q1..2024Q4", None)
                .expect("reporting quarters");
            model_builder.value("cash", &cash);
            model_builder.value("ebitda", &ebitda);
            model_builder.add_debt(
                INSTRUMENT,
                FinancialStatementInstrument::TermLoan(loan.clone()),
            );
            model_builder
        };
        if sweep {
            builder.waterfall(WaterfallSpec {
                priority_of_payments: vec![
                    PaymentPriority::Fees,
                    PaymentPriority::Interest,
                    PaymentPriority::Amortization,
                    PaymentPriority::Sweep,
                    PaymentPriority::Equity,
                ],
                ecf_sweep: Some(EcfSweepSpec {
                    cash_measure: "ebitda".into(),
                    deductions: vec![
                        crate::capital_structure::EcfTerm::PaidCashInterest,
                        crate::capital_structure::EcfTerm::PaidFees,
                        crate::capital_structure::EcfTerm::PaidScheduledPrincipal,
                    ],
                    credits: Vec::new(),
                    sweep_fraction: 0.5,
                    facilities: crate::capital_structure::FacilitySelection::Named(vec![
                        INSTRUMENT.into(),
                    ]),
                    payment_lag_days: None,
                    step_down: None,
                    price: None,
                }),
                ..Default::default()
            });
        } else if waterfall {
            builder.waterfall(WaterfallSpec::default());
        }
        let model = {
            let mut model_builder_1 = builder;
            model_builder_1
                .compute("balance", "cs.debt_balance.LOAN")
                .expect("balance formula");
            model_builder_1
                .compute("principal", "cs.principal_payment.LOAN")
                .expect("principal formula");
            model_builder_1
                .build()
                .expect("canonical amortizing-loan model")
        };
        let result = Evaluator::new()
            .evaluate_with_market(
                &model,
                &market,
                issue,
                crate::evaluator::ObservationCutoff::FullSnapshot,
            )
            .expect("amortizing-loan model evaluation");

        // March/June economic amortization belongs to Q1/Q2 respectively,
        // while its April/July cash settlement belongs to Q2/Q3. The Q1-only
        // sweep reduces face by another 20, with no second reduction when
        // April's contractual cash settles, and lowers the final redemption.
        let expected_balances = if sweep {
            [70.0, 60.0, 50.0, 0.0]
        } else {
            [90.0, 80.0, 70.0, 0.0]
        };
        let expected_principal = if sweep {
            [20.0, 10.0, 20.0, 50.0]
        } else {
            [0.0, 10.0, 20.0, 70.0]
        };
        assert_eq!(quarters.len(), 4);
        for (index, period) in quarters.iter().enumerate() {
            assert_close(
                result.get("balance", period).expect("quarterly balance"),
                expected_balances[index],
            );
            let paid = result
                .get("principal", period)
                .expect("quarterly principal cash");
            assert_close(paid, expected_principal[index]);
        }
    }
}

/// A balance opened by this period's funding closes on the economic clock,
/// exactly like a balance carried in from the prior period.
#[test]
fn newly_funded_balance_closes_on_economic_principal_dates() {
    use finstack_quant_statements::capital_structure::calculate_period_flows;
    let periods = finstack_quant_core::dates::build_periods("2025Q1..2025Q2", None)
        .expect("valid periods")
        .into_periods();
    let market = MarketContext::new();
    for (economic, payment, expected_close) in [
        // Amortized in the quarter, settled after it: the balance is already lower.
        (date!(2025 - 03 - 31), date!(2025 - 04 - 02), 90.0),
        // Settled in the quarter, amortized after it: the balance is still whole.
        (date!(2025 - 04 - 02), date!(2025 - 03 - 28), 100.0),
        (date!(2025 - 03 - 15), date!(2025 - 03 - 15), 90.0),
    ] {
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                usd(100.0),
                date!(2025 - 01 - 15),
                date!(2025 - 01 - 15),
                date!(2026 - 01 - 15),
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(
                    economic,
                    payment,
                    usd(-10.0),
                    usd(10.0),
                    CFKind::Amortization,
                )
                .expect("dated repayment"),
            )
            .expect("valid principal event");
        let instrument = builder.build(None, None).expect("schedule");
        let bond =
            {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = instrument;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides =
            finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default();
        __overrides.validate()?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("TL-1".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(__spec)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)
            .custom_cashflows_opt(Some(__schedule))
            .build()
    })
}
            .expect("validated dated debt");
        let (_, closing, funding) = calculate_period_flows(
            &bond,
            &periods[0],
            usd(0.0),
            &market,
            periods[0].get_start(),
            None,
        )
        .expect("newly funded period flows");
        assert_close(funding.amount(), 100.0);
        assert_close(closing.amount(), expected_close);
    }
}

/// A loan funded on or after the model start repays exactly what it borrowed
/// when quarter-end amortization settles on the next business day.
#[test]
fn loan_funded_inside_the_model_repays_its_face_once() {
    let as_of = date!(2023 - 12 - 31);
    let quarters: Vec<_> = (1..=4)
        .map(|quarter| PeriodId::quarter(2024, quarter).expect("valid quarter"))
        .collect();
    let cash: Vec<_> = quarters
        .iter()
        .map(|period| (*period, AmountOrScalar::scalar(1_000.0)))
        .collect();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    for issue in [date!(2024 - 01 - 01), date!(2024 - 01 - 15)] {
        let mut loan = TermLoan::example().expect("canonical term loan");
        loan.id = INSTRUMENT.into();
        loan.notional_limit = usd(100.0);
        loan.issue_date = issue;
        loan.maturity = date!(2024 - 12 - 31);
        loan.rate = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(10, 2),
        };
        loan.frequency = Tenor::quarterly();
        loan.day_count = DayCount::Act365F;
        loan.stub = StubKind::ShortFront;
        loan.business_day_convention = BusinessDayConvention::Following;
        loan.calendar_id = Some("weekends_only".into());
        loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
            fraction: Decimal::new(1, 1),
        };
        let schedule = loan
            .raw_cashflow_schedule(&market, as_of)
            .expect("loan cashflows");
        let first = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == CFKind::Amortization)
            .expect("first amortization");
        assert_eq!(
            first
                .get_balance_date()
                .expect("principal row balance date"),
            date!(2024 - 03 - 31)
        );
        assert_eq!(first.get_date(), date!(2024 - 04 - 01));

        for waterfall in [false, true] {
            let mut builder = ModelBuilder::new("funded-inside-model");
            builder
                .periods("2024Q1..2024Q4", None)
                .expect("reporting quarters");
            builder.value("cash", &cash);
            builder.add_debt(
                INSTRUMENT,
                FinancialStatementInstrument::TermLoan(loan.clone()),
            );
            if waterfall {
                builder.waterfall(WaterfallSpec::default());
            }
            builder
                .compute("balance", "cs.debt_balance.LOAN")
                .expect("balance formula");
            builder
                .compute("principal", "cs.principal_payment.LOAN")
                .expect("principal formula");
            let model = builder.build().expect("amortizing-loan model");
            let result = Evaluator::new()
                .evaluate_with_market(
                    &model,
                    &market,
                    as_of,
                    crate::evaluator::ObservationCutoff::FullSnapshot,
                )
                .expect("amortizing-loan model evaluation");
            assert_eq!(quarters.len(), 4);
            for (period, (balance, principal)) in
                quarters
                    .iter()
                    .zip([(90.0, 0.0), (80.0, 10.0), (70.0, 20.0), (0.0, 70.0)])
            {
                assert_close(result.get("balance", period).expect("balance"), balance);
                let paid = result.get("principal", period).expect("principal cash");
                assert_close(paid, principal);
            }
        }
    }
}

/// A mandatory prepayment under `all_eligible` is paid across a real term
/// loan and a real revolver through the evaluator, the rung's requested, paid
/// and unpaid amounts are recorded, and a sizing input that reaches a
/// same-period `cs` output through another node is rejected before the run.
#[test]
fn evaluator_prepays_a_term_loan_and_a_revolver_and_records_the_outcome() {
    use finstack_quant_statements::capital_structure::{FacilitySelection, PrepaymentSpec};
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        DrawRepaySpec, RevolvingCredit,
    };

    let issue = date!(2023 - 12 - 31);
    let maturity = date!(2024 - 12 - 31);
    let mut loan = TermLoan::example().expect("canonical term loan");
    loan.id = INSTRUMENT.into();
    loan.notional_limit = usd(100.0);
    loan.issue_date = issue;
    loan.maturity = maturity;
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act365F;
    loan.business_day_convention = BusinessDayConvention::Following;
    loan.calendar_id = Some("weekends_only".into());
    loan.amortization = AmortizationSpec::None;
    let mut revolver = RevolvingCredit::example().expect("canonical revolver");
    revolver.id = "RCF".into();
    revolver.commitment = usd(200.0);
    revolver.drawn = usd(100.0);
    revolver.issue_date = issue;
    revolver.maturity = maturity;
    revolver.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    revolver.draw_repay_spec = DrawRepaySpec::Deterministic(Vec::new());
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");

    let quarters: Vec<_> = (1..=4)
        .map(|quarter| PeriodId::quarter(2024, quarter).expect("valid quarter"))
        .collect();
    let series = |amount: fn(usize) -> f64| -> Vec<_> {
        quarters
            .iter()
            .enumerate()
            .map(|(index, period)| (*period, AmountOrScalar::scalar(amount(index))))
            .collect()
    };
    let model = |amount: &str| {
        let mut builder = ModelBuilder::new("mixed-prepayment");
        builder
            .periods("2024Q1..2024Q4", None)
            .expect("reporting quarters");
        builder.value("cash", &series(|_| 1_000.0));
        builder.value(
            "request",
            &series(|index| if index == 0 { 60.0 } else { 0.0 }),
        );
        builder
            .compute("interest_alias", "cs.interest_expense_cash.total")
            .expect("alias of a waterfall output");
        builder.add_debt(
            INSTRUMENT,
            FinancialStatementInstrument::TermLoan(loan.clone()),
        );
        builder.add_debt(
            "RCF",
            FinancialStatementInstrument::RevolvingCredit(revolver.clone()),
        );
        builder.waterfall(WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                PaymentPriority::MandatoryPrepayment,
                PaymentPriority::Equity,
            ],
            mandatory_prepayment: Some(PrepaymentSpec {
                amount: amount.into(),
                facilities: FacilitySelection::AllEligible,
                price: None,
            }),
            ..Default::default()
        });
        builder.build()
    };
    let evaluate = |amount: &str| {
        let built = model(amount)?;
        Evaluator::new().evaluate_with_market(
            &built,
            &market,
            issue,
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
    };

    let result = evaluate("request").expect("mixed prepayment evaluation");
    let cashflows = result.cs_cashflows.as_ref().expect("capital cash flows");
    let first = &cashflows.prepayments[&quarters[0]];
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].kind, PaymentPriority::MandatoryPrepayment);
    assert_eq!(first[0].requested, usd(60.0));
    assert_eq!(first[0].paid, usd(60.0));
    assert_eq!(first[0].unpaid, usd(0.0));
    // Equal principal, one class: the request is shared equally.
    for id in [INSTRUMENT, "RCF"] {
        assert_eq!(
            cashflows.by_instrument[id][&quarters[0]].mandatory_prepayment,
            Some(usd(30.0))
        );
        assert_close(
            cashflows
                .get_component("debt_balance", id, &quarters[0])
                .expect("closing balance"),
            70.0,
        );
    }
    assert_eq!(cashflows.prepayments[&quarters[1]][0].requested, usd(0.0));

    let error = evaluate("interest_alias")
        .expect_err("a request sized from this period's interest")
        .to_string();
    assert!(error.contains("mandatory_prepayment"), "{error}");
    assert!(error.contains("interest_alias"), "{error}");
}

// Residual coupon rebuilding through the instrument owner (STATEMENTS-CAPITAL-005)

/// A 10% loan of 100 on 30/360 with semiannual coupons, issued 1 January 2025.
fn semiannual_loan(coupon_type: CouponType) -> TermLoan {
    let mut loan = TermLoan::example().expect("canonical term loan");
    loan.id = INSTRUMENT.into();
    loan.notional_limit = usd(100.0);
    loan.issue_date = date!(2025 - 01 - 01);
    loan.maturity = date!(2026 - 01 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    loan.frequency = Tenor::semi_annual();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.amortization = AmortizationSpec::None;
    loan.coupon_type = coupon_type;
    loan
}

#[test]
fn external_capitalization_moves_to_close_without_booking_another_coupon() {
    use crate::capital_structure::residual_schedule::rebuild_from_adjustments;
    use crate::capital_structure::{SuppliedSchedule, calculate_period_flows};
    use finstack_quant_valuations::instruments::fixed_income::loan_terms::{
        LoanScheduleAdjustments, PrincipalPosting,
    };

    let loan = semiannual_loan(CouponType::Cash);
    let market = MarketContext::new();
    let periods = finstack_quant_core::dates::build_periods("2025Q1..2025Q2", None)
        .expect("valid periods")
        .into_periods();
    let schedule = rebuild_from_adjustments(
        &loan,
        &market,
        loan.issue_date,
        &LoanScheduleAdjustments {
            postings: &[PrincipalPosting {
                effective_date: date!(2025 - 04 - 01),
                delta: usd(5.0),
            }],
            ..Default::default()
        },
    )
    .expect("principal posting");
    let (flows, closing, _) = calculate_period_flows(
        &loan,
        &periods[0],
        usd(0.0),
        &market,
        loan.issue_date,
        Some(SuppliedSchedule::holder(&schedule)),
    )
    .expect("first quarter");
    assert_eq!(closing, usd(105.0));
    assert_eq!(flows.funding_proceeds, Some(usd(100.0)));
    assert_eq!(flows.interest_expense_pik, usd(0.0));
    assert_close(flows.accrued_interest.amount(), 2.5);
}

fn prepay_then_equity(amount: &str) -> WaterfallSpec {
    WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::MandatoryPrepayment,
            PaymentPriority::Equity,
        ],
        mandatory_prepayment: Some(crate::capital_structure::PrepaymentSpec {
            amount: amount.into(),
            facilities: crate::capital_structure::FacilitySelection::AllEligible,
            price: None,
        }),
        ..Default::default()
    }
}

/// Evaluate `periods` of 2025 with `instrument`, ample cash and a `request`
/// node that is `first` in the first period and zero afterwards.
fn evaluate_2025(
    periods: &str,
    instrument: FinancialStatementInstrument,
    waterfall: WaterfallSpec,
    first: f64,
    extra: &[(&str, f64)],
) -> crate::Result<crate::evaluator::StatementResult> {
    evaluate_2025_with(
        periods,
        instrument,
        waterfall,
        &|_| 1_000.0,
        &|index| if index == 0 { first } else { 0.0 },
        extra,
        &MarketContext::new(),
    )
}

/// As [`evaluate_2025`], with the cash pool and the request stated per
/// period (by index) and an explicit market.
fn evaluate_2025_with(
    periods: &str,
    instrument: FinancialStatementInstrument,
    waterfall: WaterfallSpec,
    cash: &dyn Fn(usize) -> f64,
    request: &dyn Fn(usize) -> f64,
    extra: &[(&str, f64)],
    market: &MarketContext,
) -> crate::Result<crate::evaluator::StatementResult> {
    evaluate_2025_configured(
        periods,
        instrument,
        waterfall,
        cash,
        request,
        extra,
        market,
        &|_| {},
    )
}

/// As [`evaluate_2025_with`], with `configure` adding formula nodes before
/// the model is built.
#[allow(clippy::too_many_arguments)]
fn evaluate_2025_configured(
    periods: &str,
    instrument: FinancialStatementInstrument,
    waterfall: WaterfallSpec,
    cash: &dyn Fn(usize) -> f64,
    request: &dyn Fn(usize) -> f64,
    extra: &[(&str, f64)],
    market: &MarketContext,
    configure: &dyn Fn(&mut ModelBuilder),
) -> crate::Result<crate::evaluator::StatementResult> {
    let mut builder = ModelBuilder::new("residual-rebuild");
    builder.periods(periods, None).expect("periods");
    let model_periods: Vec<PeriodId> = if periods.contains('M') {
        (1..=6)
            .map(|month| PeriodId::month(2025, month).expect("month"))
            .collect()
    } else {
        (1..=4)
            .map(|quarter| PeriodId::quarter(2025, quarter).expect("quarter"))
            .collect()
    };
    let series = |value: &dyn Fn(usize) -> f64| -> Vec<_> {
        model_periods
            .iter()
            .enumerate()
            .map(|(index, period)| (*period, AmountOrScalar::scalar(value(index))))
            .collect()
    };
    builder.value("cash", &series(cash));
    builder.value("request", &series(request));
    for (name, value) in extra {
        builder.value(*name, &series(&|_| *value));
    }
    let id = match &instrument {
        FinancialStatementInstrument::RevolvingCredit(_) => "RCF",
        _ => INSTRUMENT,
    };
    builder.add_debt(id, instrument);
    builder.waterfall(waterfall);
    configure(&mut builder);
    let model = builder.build()?;
    Evaluator::new().evaluate_with_market(
        &model,
        market,
        date!(2025 - 01 - 01),
        crate::evaluator::ObservationCutoff::FullSnapshot,
    )
}

fn component(
    result: &crate::evaluator::StatementResult,
    name: &str,
    id: &str,
    period: &str,
) -> f64 {
    let period: PeriodId = period.parse().expect("period id");
    result
        .cs_cashflows
        .as_ref()
        .expect("capital cash flows")
        .get_component(name, id, &period)
        .expect("component")
}

/// The record's example: 10% on 100 for an exact quarter and on 60 for the
/// next earns 2.50 and 1.50 inside one coupon, and the interest earned
/// before the sweep is preserved at each close.
#[test]
fn a_sweep_inside_a_coupon_earns_on_the_dated_principal() {
    let result = evaluate_2025(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(semiannual_loan(CouponType::Cash)),
        prepay_then_equity("request"),
        40.0,
        &[],
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    assert_close(get("debt_balance", "2025Q1"), 60.0);
    // Earned at the first close on 100, before the sweep takes effect.
    assert_close(get("accrued_interest", "2025Q1"), 2.5);
    // 2.50 on 100 and all 90 days of the second quarter on 60: the 1 July
    // coupon is unpaid at the June close.
    assert_close(get("accrued_interest", "2025Q2"), 4.0);
    // The 1 July coupon pays 2.50 + 1.50.
    assert_close(get("interest_expense_cash", "2025Q3"), 4.0);
    assert_close(get("debt_balance", "2025Q4"), 60.0);
}

/// The contractual 75% cash and 25% PIK split applies once to the rebuilt
/// coupon: 3 of cash and 1 capitalized on the coupon date.
#[test]
fn the_contractual_split_applies_once_to_a_rebuilt_coupon() {
    let result = evaluate_2025(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(semiannual_loan(
            CouponType::split(Decimal::new(75, 2)).expect("cash share"),
        )),
        prepay_then_equity("request"),
        40.0,
        &[],
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    assert_close(get("interest_expense_cash", "2025Q3"), 3.0);
    assert_close(get("interest_expense_pik", "2025Q3"), 1.0);
    // Scheduled cash service excludes the capitalized share and the sweep.
    assert_close(get("scheduled_cash_interest_due", "2025Q3"), 3.0);
    assert_close(get("scheduled_principal_due", "2025Q1"), 0.0);
    assert_close(get("debt_balance", "2025Q2"), 60.0);
    assert_close(get("debt_balance", "2025Q3"), 61.0);
}

#[test]
fn a_full_prepayment_requires_payoff_terms_for_earned_pik() {
    // The 100 of principal is swept after the first quarter. The semiannual
    // coupon has earned 2.50 of PIK that is not yet due for capitalization.
    let error = evaluate_2025(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(semiannual_loan(CouponType::Pik)),
        prepay_then_equity("request"),
        100.0,
        &[],
    )
    .expect_err("the model cannot infer how to settle earned PIK on a full payoff");
    assert!(
        error
            .to_string()
            .contains("full prepayment with earned, uncapitalized PIK")
    );
}

fn pik_toggle(fraction: Decimal, min_coupon_periods: usize) -> WaterfallSpec {
    WaterfallSpec {
        pik_toggle: Some(crate::capital_structure::PikToggleSpec {
            liquidity_metric: "liquidity".into(),
            threshold: 100.0,
            elections: vec![crate::capital_structure::PikElectionSpec {
                instrument_id: INSTRUMENT.into(),
                pik_fraction: fraction,
                min_coupon_periods,
                notice_days: 0,
                pik_margin_step_bp: Decimal::ZERO,
            }],
        }),
        ..Default::default()
    }
}

/// An 8% quarterly loan of 100 on 30/360: 2.00 a quarter.
fn quarterly_loan() -> TermLoan {
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.frequency = Tenor::quarterly();
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    loan
}

/// A PIK request takes effect at the start of the next coupon period, never
/// on a coupon already running, and capitalizes once on each coupon date.
#[test]
fn a_pik_election_starts_with_the_next_coupon_period() {
    let result = evaluate_2025(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(quarterly_loan()),
        pik_toggle(Decimal::ONE, 0),
        0.0,
        &[("liquidity", 10.0)],
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    // The first quarter's request covers coupon periods from 1 April. The
    // January to March coupon, paid on 1 April, stays cash.
    assert_close(get("interest_expense_cash", "2025Q2"), 2.0);
    assert_close(get("interest_expense_pik", "2025Q2"), 0.0);
    assert_close(get("debt_balance", "2025Q2"), 100.0);
    // The April to June coupon capitalizes on 1 July, the next on 1 October.
    assert_close(get("interest_expense_cash", "2025Q3"), 0.0);
    assert_close(get("interest_expense_pik", "2025Q3"), 2.0);
    assert_close(get("debt_balance", "2025Q3"), 102.0);
    assert_close(get("interest_expense_pik", "2025Q4"), 2.04);
    assert_close(get("debt_balance", "2025Q4"), 104.04);
}

/// A 200 commitment with 100 drawn at 8% on ACT/360, a 50 bp commitment fee
/// and a 25 bp usage fee, quarterly.
fn fee_revolver(
    events: Vec<
        finstack_quant_valuations::instruments::fixed_income::revolving_credit::DrawRepayEvent,
    >,
) -> FinancialStatementInstrument {
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
    };
    let mut facility = RevolvingCredit::example().expect("canonical revolver");
    facility.id = "RCF".into();
    facility.commitment = usd(200.0);
    facility.drawn = usd(100.0);
    facility.issue_date = date!(2025 - 01 - 01);
    facility.maturity = date!(2026 - 01 - 01);
    facility.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    facility.day_count = DayCount::Act360;
    facility.frequency = Tenor::quarterly();
    facility.fees = RevolvingCreditFees::flat(50.0, 25.0, 0.0).expect("fees");
    facility.draw_repay_spec = DrawRepaySpec::Deterministic(events);
    FinancialStatementInstrument::RevolvingCredit(facility)
}

/// A swept revolver's interest, usage fee and commitment fee follow the
/// drawn and undrawn balances from the day after the sweep, on actual days.
#[test]
fn a_swept_revolver_rebuilds_interest_and_fees_on_actual_days() {
    let result = evaluate_2025(
        "2025M01..2025M06",
        fee_revolver(Vec::new()),
        prepay_then_equity("request"),
        40.0,
        &[],
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, "RCF", period);
    assert_close(get("debt_balance", "2025M01"), 60.0);
    // The quarter's rows are paid in April: 31 days on 100 drawn, then 59 on
    // 60 drawn and 140 undrawn.
    // Act/360 interest on 6,640 drawn dollar-days. The fees are
    // 50 bp on 11,360 undrawn and 25 bp on 6,640 drawn dollar-days.
    assert_close(get("interest_expense_cash", "2025M04"), 1.4755555555555555);
    assert_close(
        get("scheduled_cash_interest_due", "2025M04"),
        1.4755555555555555,
    );
    assert_close(get("fees", "2025M04"), 0.2038888888888889);
    assert_close(get("scheduled_principal_due", "2025M01"), 0.0);
    // Interest through Jan 31 and Feb 28 on 3,100 and 4,780 dollar-days.
    assert_close(get("accrued_interest", "2025M01"), 0.6888888888888889);
    assert_close(get("accrued_interest", "2025M02"), 1.0622222222222222);
}

/// The facility's terms survive a zero balance: a contractual redraw after a
/// full sweep earns the facility's rate again.
#[test]
fn a_fully_swept_revolver_earns_again_on_a_contractual_redraw() {
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::DrawRepayEvent;
    let result = evaluate_2025(
        "2025Q1..2025Q4",
        fee_revolver(vec![DrawRepayEvent {
            date: date!(2025 - 07 - 01),
            amount: usd(80.0),
            is_draw: true,
        }]),
        prepay_then_equity("request"),
        100.0,
        &[],
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, "RCF", period);
    assert_close(get("debt_balance", "2025Q1"), 0.0);
    assert_close(get("debt_balance", "2025Q2"), 0.0);
    assert_close(get("debt_balance", "2025Q3"), 80.0);
    // Nothing was drawn in the second quarter; the third (92 days) earns 8%
    // on the 80 redrawn and is paid on 1 October.
    assert_close(get("interest_expense_cash", "2025Q3"), 0.0);
    assert_close(get("interest_expense_cash", "2025Q4"), 1.6355555555555557);
}

/// Unpaid scheduled principal is carried as arrears while the schedule keeps
/// its dated reductions, and a later sweep is posted on top: the loan repays
/// its face exactly once.
#[test]
fn arrears_and_a_later_sweep_repay_the_face_once() {
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.issue_date = date!(2024 - 12 - 31);
    loan.maturity = date!(2025 - 12 - 31);
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act365F;
    loan.business_day_convention = BusinessDayConvention::Following;
    loan.calendar_id = Some("weekends_only".into());
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: Decimal::new(1, 1),
    };
    // No cash in the second quarter, when the 30 June installment falls due;
    // a sweep of 20 in the third.
    let result = evaluate_2025_with(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(loan),
        prepay_then_equity("request"),
        &|index| if index == 1 { 0.0 } else { 1_000.0 },
        &|index| if index == 2 { 20.0 } else { 0.0 },
        &[],
        &MarketContext::new(),
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    let quarters = ["2025Q1", "2025Q2", "2025Q3", "2025Q4"];
    // Independent Act/365F worksheet. First three coupons accrue on
    // 9,000, 8,190 and 7,360 dollar-days. September 30 earns one day
    // before the sweep takes effect and 91 more days on 50. The missed
    // June installment and coupon settle in September alongside the sweep.
    for (
        p,
        (balance, principal_due, paid, arrears, interest_due, interest_paid, interest_arrears),
    ) in quarters.into_iter().zip([
        (
            90.,
            10.,
            10.,
            0.,
            2.4657534246575343,
            2.4657534246575343,
            0.,
        ),
        (80., 10., 0., 10., 2.243835616438356, 0., 2.243835616438356),
        (50., 10., 40., 0., 2.0164383561643837, 4.260273972602739, 0.),
        (0., 50., 50., 0., 1.2657534246575342, 1.2657534246575342, 0.),
    ]) {
        assert_eq!(get("debt_balance", p), balance);
        assert_eq!(get("scheduled_principal_due", p), principal_due);
        assert_eq!(get("principal_payment", p), paid);
        assert_eq!(get("principal_arrears", p), arrears);
        assert_close(get("scheduled_cash_interest_due", p), interest_due);
        assert_close(get("interest_expense_cash", p), interest_paid);
        assert_close(get("interest_arrears", p), interest_arrears);
    }
}

#[test]
fn an_election_with_no_coupon_period_left_changes_nothing() {
    // The loan matures on 1 July: requests made in the third and fourth
    // quarters, after the full payoff, have no coupon period to cover.
    let mut loan = quarterly_loan();
    loan.maturity = date!(2025 - 07 - 01);
    let result = evaluate_2025_with(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(loan),
        pik_toggle(Decimal::ONE, 0),
        &|_| 1_000.0,
        &|_| 0.0,
        &[("liquidity", 10.0)],
        &MarketContext::new(),
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    // The first quarter's request covers the April to June coupon, which
    // capitalizes at maturity and is redeemed with the principal.
    assert_close(get("interest_expense_pik", "2025Q3"), 2.0);
    assert_close(get("principal_payment", "2025Q3"), 102.0);
    assert_close(get("debt_balance", "2025Q3"), 0.0);
    assert_close(get("debt_balance", "2025Q4"), 0.0);
    assert_close(get("interest_expense_pik", "2025Q4"), 0.0);
}

/// A floating coupon rebuilt after a sweep keeps its locked observation: the
/// 5% fixing set before the run, not the 3% forward curve, and only the
/// principal it earns on changes.
#[test]
fn a_floating_coupon_keeps_its_rate_when_rebuilt_after_a_sweep() {
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act360;
    loan.rate = TermLoan::example_floating_with_ddtl()
        .expect("floating loan")
        .rate;
    let market = MarketContext::new()
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                date!(2025 - 01 - 01),
                0.03,
                DayCount::Act360,
            )
            .expect("forward curve"),
        )
        .expect("insert market curve");
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let market = market.insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(date!(2024 - 12 - 30), 0.05)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixing history"),
    );
    let april_coupon = |swept: f64| {
        let result = evaluate_2025_with(
            "2025M01..2025M06",
            FinancialStatementInstrument::TermLoan(loan.clone()),
            prepay_then_equity("request"),
            &|_| 1_000.0,
            &|index| if index == 0 { swept } else { 0.0 },
            &[],
            &market,
        )
        .expect("evaluation");
        component(&result, "interest_expense_cash", INSTRUMENT, "2025M04")
    };
    let plain = april_coupon(0.0);
    // The locked 5% fixing plus the 400 bp margin for 90 days on 100.
    assert_close(plain, 2.25);
    // 31 days on 100 and 59 on 60, at the same projected rate.
    assert_close(april_coupon(40.0), 1.66);
}

// Contractual PIK elections (STATEMENTS-CAPITAL-008)

/// The record's example: a 10 coupon with a 40% PIK election pays 6 in cash
/// and capitalizes 4 on the coupon date. Overdue cash interest of 3 stays a
/// cash claim: 9 of cash interest is due and nothing more capitalizes.
#[test]
fn an_elected_split_capitalizes_its_share_and_leaves_arrears_in_cash() {
    // 40% on 100 with quarterly coupons: 10 a coupon.
    let mut loan = quarterly_loan();
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(40, 2),
    };
    // Cash covers only 7 of the first coupon, paid on 1 April, so 3 is
    // overdue; the first quarter's request covers the coupon from 1 April.
    let result = evaluate_2025_with(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(loan),
        pik_toggle(Decimal::new(4, 1), 0),
        &|index| if index == 1 { 7.0 } else { 1_000.0 },
        &|_| 0.0,
        &[("liquidity", 10.0)],
        &MarketContext::new(),
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    assert_close(get("interest_expense_cash", "2025Q2"), 7.0);
    assert_close(get("interest_arrears", "2025Q2"), 3.0);
    assert_close(get("debt_balance", "2025Q2"), 100.0);
    // The elected coupon, paid on 1 July: 6 in cash plus the 3 overdue, and
    // 4 capitalized once.
    assert_close(get("interest_expense_cash", "2025Q3"), 9.0);
    assert_close(get("interest_expense_pik", "2025Q3"), 4.0);
    assert_close(get("interest_arrears", "2025Q3"), 0.0);
    assert_close(get("debt_balance", "2025Q3"), 104.0);
}

/// A PIK election lasts at least its minimum number of coupon periods,
/// counted in coupon periods of the loan and not in reporting periods.
#[test]
fn a_pik_election_lasts_its_minimum_number_of_coupon_periods() {
    // Liquidity is short in January only, in a monthly model of a
    // quarterly-coupon loan.
    let run = |min_coupon_periods: usize| {
        let mut builder_periods = Vec::new();
        for month in 1..=12 {
            builder_periods.push(PeriodId::month(2025, month).expect("month"));
        }
        let mut loan = quarterly_loan();
        loan.maturity = date!(2026 - 01 - 01);
        let mut builder = ModelBuilder::new("pik-duration");
        builder.periods("2025M01..2025M12", None).expect("periods");
        let series = |value: &dyn Fn(usize) -> f64| -> Vec<_> {
            builder_periods
                .iter()
                .enumerate()
                .map(|(index, period)| (*period, AmountOrScalar::scalar(value(index))))
                .collect()
        };
        builder.value("cash", &series(&|_| 1_000.0));
        builder.value(
            "liquidity",
            &series(&|index| if index == 0 { 10.0 } else { 500.0 }),
        );
        builder.add_debt(INSTRUMENT, FinancialStatementInstrument::TermLoan(loan));
        builder.waterfall(pik_toggle(Decimal::ONE, min_coupon_periods));
        let model = builder.build().expect("model");
        let result = Evaluator::new()
            .evaluate_with_market(
                &model,
                &MarketContext::new(),
                date!(2025 - 01 - 01),
                crate::evaluator::ObservationCutoff::FullSnapshot,
            )
            .expect("evaluation");
        // PIK capitalized on the 1 July, 1 October and 1 January coupons.
        ["2025M07", "2025M10"]
            .map(|period| component(&result, "interest_expense_pik", INSTRUMENT, period))
    };
    // January's request covers the coupon period from 1 April. February's
    // request for cash ends it at once when no minimum applies: the election
    // is replaced before its first period begins.
    assert_eq!(run(0), [0.0, 0.0]);
    // With a minimum of one coupon period the April to June coupon is PIK
    // and the next is cash; with two, both are PIK.
    assert_eq!(run(1), [2.0, 0.0]);
    let two = run(2);
    assert_close(two[0], 2.0);
    assert_close(two[1], 2.04);
}

/// Actual periods are not exercised: a historical election is recorded on
/// the loan itself.
#[test]
fn the_toggle_is_not_exercised_in_actual_periods() {
    let mut builder = ModelBuilder::new("pik-actuals");
    builder
        .periods("2025Q1..2025Q4", Some("2025Q2"))
        .expect("periods");
    let quarters: Vec<PeriodId> = (1..=4)
        .map(|quarter| PeriodId::quarter(2025, quarter).expect("quarter"))
        .collect();
    let series = |value: f64| -> Vec<_> {
        quarters
            .iter()
            .map(|period| (*period, AmountOrScalar::scalar(value)))
            .collect()
    };
    builder.value("cash", &series(1_000.0));
    builder.value("liquidity", &series(10.0));
    let mut loan = quarterly_loan();
    loan.maturity = date!(2026 - 04 - 01);
    builder.add_debt(INSTRUMENT, FinancialStatementInstrument::TermLoan(loan));
    builder.waterfall(pik_toggle(Decimal::ONE, 0));
    let model = builder.build().expect("model");
    let result = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    // The first forecast period is the third quarter; its request covers
    // coupon periods from 1 October, so nothing capitalizes in 2025 except
    // nothing at all: the 1 October coupon was earned before the election.
    for period in ["2025Q2", "2025Q3", "2025Q4"] {
        assert_close(get("interest_expense_pik", period), 0.0);
        assert_close(get("interest_expense_cash", period), 2.0);
    }
    assert_close(get("debt_balance", "2025Q4"), 100.0);
}

/// A historical PIK toggle recorded on the loan is PIK in force for the
/// forecast exercise: a recovered metric ends it, after its minimum number
/// of coupon periods counted from the toggle's own date.
#[test]
fn a_contractual_toggle_in_force_is_ended_by_a_recovered_metric() {
    use finstack_quant_valuations::instruments::fixed_income::term_loan::{
        PikToggle, TermLoanCovenantEvents,
    };
    let run = |min_coupon_periods: usize| {
        let mut loan = quarterly_loan();
        loan.covenants = Some(TermLoanCovenantEvents {
            pik_toggles: vec![PikToggle {
                date: date!(2025 - 01 - 01),
                enable_pik: true,
            }],
            ..Default::default()
        });
        // Liquidity is above the threshold in every period: base terms are
        // requested throughout.
        let result = evaluate_2025(
            "2025Q1..2025Q4",
            FinancialStatementInstrument::TermLoan(loan),
            pik_toggle(Decimal::ONE, min_coupon_periods),
            0.0,
            &[("liquidity", 500.0)],
        )
        .expect("evaluation");
        ["2025Q2", "2025Q3", "2025Q4"]
            .map(|period| component(&result, "interest_expense_pik", INSTRUMENT, period))
    };
    // The January to March coupon was already PIK and capitalizes on 1 April.
    // With no minimum the first quarter's request restores cash from 1 April.
    let none = run(0);
    assert_close(none[0], 2.0);
    assert_close(none[1], 0.0);
    assert_close(none[2], 0.0);
    // A minimum of two coupon periods holds PIK through June.
    let two = run(2);
    assert_close(two[0], 2.0);
    assert_close(two[1], 2.04);
    assert_close(two[2], 0.0);
}

/// An election needs its notice: with 60 days, a request observed at the
/// 31 March close cannot start the 1 April coupon period and starts the
/// 1 July one.
#[test]
fn a_pik_election_waits_for_its_notice_period() {
    let run = |notice_days: u32| {
        let mut waterfall = pik_toggle(Decimal::ONE, 0);
        waterfall.pik_toggle.as_mut().expect("toggle").elections[0].notice_days = notice_days;
        let result = evaluate_2025(
            "2025Q1..2025Q4",
            FinancialStatementInstrument::TermLoan(quarterly_loan()),
            waterfall,
            0.0,
            &[("liquidity", 10.0)],
        )
        .expect("evaluation");
        ["2025Q3", "2025Q4"]
            .map(|period| component(&result, "interest_expense_pik", INSTRUMENT, period))
    };
    // No notice: the April to June coupon capitalizes on 1 July.
    let none = run(0);
    assert_close(none[0], 2.0);
    // Sixty days: that coupon stays cash and the next one capitalizes.
    let sixty = run(60);
    assert_close(sixty[0], 0.0);
    assert_close(sixty[1], 2.0);
}

/// A sweep with a payment lag is a dated obligation: 20 measured in the
/// first quarter is due 45 days after its close, in the second quarter,
/// where 10 of cash is left after interest. 10 is paid, 10 is carried as
/// arrears and paid first in the third quarter.
#[test]
fn a_lagged_sweep_is_paid_when_due_and_its_arrears_are_carried() {
    let waterfall = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Sweep,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(EcfSweepSpec {
            cash_measure: "request".into(),
            deductions: Vec::new(),
            credits: Vec::new(),
            sweep_fraction: 0.5,
            facilities: crate::capital_structure::FacilitySelection::AllEligible,
            payment_lag_days: Some(45),
            step_down: None,
            price: None,
        }),
        ..Default::default()
    };
    let result = evaluate_2025_with(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(quarterly_loan()),
        waterfall,
        // The second quarter has 12 of cash: 2 of interest and 10 for the
        // sweep.
        &|index| if index == 1 { 12.0 } else { 1_000.0 },
        &|index| if index == 0 { 40.0 } else { 0.0 },
        &[],
        &MarketContext::new(),
    )
    .expect("evaluation");
    let cashflows = result.cs_cashflows.as_ref().expect("capital cash flows");
    let sweep = |period: &str| {
        let id: PeriodId = period.parse().expect("period");
        let outcome = &cashflows.prepayments[&id][0];
        [
            outcome.requested.amount(),
            outcome.paid.amount(),
            outcome.unpaid.amount(),
            outcome.carried.amount(),
        ]
    };
    assert_eq!(sweep("2025Q1"), [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(sweep("2025Q2"), [20.0, 10.0, 10.0, 10.0]);
    assert_eq!(sweep("2025Q3"), [10.0, 10.0, 0.0, 0.0]);
    assert_eq!(sweep("2025Q4"), [0.0, 0.0, 0.0, 0.0]);
    let balance = |period: &str| component(&result, "debt_balance", INSTRUMENT, period);
    assert_close(balance("2025Q1"), 100.0);
    assert_close(balance("2025Q2"), 90.0);
    assert_close(balance("2025Q3"), 80.0);
}

// Capital-state orchestration and period snapshots (STATEMENTS-EVALUATION-012)

/// The record's example: 20 of cash interest is due and 12 of cash is
/// eligible, so 12 is paid and 8 is in arrears. A lag in the next period
/// reads the committed 12, and a formula that reads the final amount is
/// evaluated once, after the allocation.
#[test]
fn a_short_paid_coupon_is_committed_and_read_by_the_next_period() {
    let mut loan = quarterly_loan();
    loan.notional_limit = usd(1_000.0);
    let result = evaluate_2025_configured(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(loan),
        WaterfallSpec::default(),
        &|index| if index == 1 { 12.0 } else { 1_000.0 },
        &|_| 0.0,
        &[],
        &MarketContext::new(),
        &|builder| {
            builder
                .compute("paid", "cs.interest_expense_cash.total")
                .expect("post-allocation formula");
            builder
                .compute("paid_last_period", "lag(cs.interest_expense_cash.total, 1)")
                .expect("lagged capital reference");
            builder
                .compute("arrears", "cs.interest_arrears.total")
                .expect("arrears formula");
        },
    )
    .expect("evaluation");
    let quarter = |n: u8| PeriodId::quarter(2025, n).expect("quarter");
    // The 20 coupon falls due on 1 April, in the second quarter.
    assert_close(
        component(&result, "scheduled_cash_interest_due", INSTRUMENT, "2025Q2"),
        20.0,
    );
    assert_eq!(result.get_money("paid", &quarter(2)), Some(usd(12.0)));
    assert_eq!(result.get_money("arrears", &quarter(2)), Some(usd(8.0)));
    // The third quarter reads the committed snapshot of the second, and
    // pays its own 20 coupon plus the 8 carried.
    assert_close(
        result.get("paid_last_period", &quarter(3)).expect("lag"),
        12.0,
    );
    assert_eq!(result.get_money("paid", &quarter(3)), Some(usd(28.0)));
    assert_eq!(result.get_money("arrears", &quarter(3)), Some(usd(0.0)));
}

/// A cash and debt bridge built by hand for an amortizing loan with a sweep:
/// every period opens on the prior close, debt moves only by principal paid,
/// and the pool is fully used. 10% on 100 with 10 of amortization a quarter,
/// a sweep of 20 in the second quarter and a pool of 100 each quarter.
#[test]
fn the_cash_and_debt_bridge_reconciles_across_periods() {
    let mut loan = quarterly_loan();
    loan.issue_date = date!(2024 - 12 - 31);
    loan.maturity = date!(2025 - 12 - 31);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: Decimal::new(1, 1),
    };
    let evaluate = || {
        evaluate_2025_with(
            "2025Q1..2025Q4",
            FinancialStatementInstrument::TermLoan(loan.clone()),
            prepay_then_equity("request"),
            &|_| 100.0,
            &|index| if index == 1 { 20.0 } else { 0.0 },
            &[],
            &MarketContext::new(),
        )
        .expect("evaluation")
    };
    let result = evaluate();
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    let cashflows = result.cs_cashflows.as_ref().expect("capital cash flows");
    // (opening, interest, principal, closing, equity) by hand. Interest is a
    // 30/360 quarter on the balance after the prior coupon date's
    // amortization. The sweep is posted at the 30 June close and earns from
    // 1 July, so the coupon period that starts on 30 June carries one day at
    // the pre-sweep 80: 60 for 89 days and 80 for one.

    let ledger = [
        ("2025Q1", 100.0, 2.5, 10.0, 90.0, 87.5),
        ("2025Q2", 90.0, 2.25, 30.0, 60.0, 67.75),
        (
            "2025Q3",
            60.0,
            1.5055555555555555,
            10.0,
            50.0,
            88.49444444444444,
        ),
        ("2025Q4", 50.0, 1.25, 50.0, 0.0, 48.75),
    ];
    for (period, opening, interest, principal, closing, equity) in ledger {
        assert_close(get("opening_balance", period), opening);
        assert_close(get("interest_expense_cash", period), interest);
        assert_close(get("principal_payment", period), principal);
        assert_close(get("debt_balance", period), closing);
        let id: PeriodId = period.parse().expect("period");
        assert_close(cashflows.equity_distribution[&id].amount(), equity);
        assert_eq!(cashflows.available_cash[&id], usd(100.0));
    }

    // The same model evaluated again gives the same result, cell for cell.
    // Elapsed time is the one field that differs between runs.
    let comparable = |mut result: crate::evaluator::StatementResult| {
        result.meta.eval_time_ms = None;
        serde_json::to_value(&result).expect("serialize")
    };
    assert_eq!(comparable(result.clone()), comparable(evaluate()));
}

/// A loan issued on a period boundary belongs to the period it starts:
/// nothing is outstanding before it, and its first coupon accrues from the
/// boundary.
#[test]
fn a_loan_issued_on_a_period_boundary_starts_in_that_period() {
    let mut loan = quarterly_loan();
    loan.issue_date = date!(2025 - 04 - 01);
    loan.maturity = date!(2026 - 04 - 01);
    let result = evaluate_2025(
        "2025Q1..2025Q4",
        FinancialStatementInstrument::TermLoan(loan),
        WaterfallSpec::default(),
        0.0,
        &[],
    )
    .expect("evaluation");
    let get = |name: &str, period: &str| component(&result, name, INSTRUMENT, period);
    assert_close(get("debt_balance", "2025Q1"), 0.0);
    assert_close(get("interest_expense_cash", "2025Q1"), 0.0);
    assert_close(get("opening_balance", "2025Q2"), 0.0);
    assert_close(get("debt_balance", "2025Q2"), 100.0);
    // The first coupon, for April to June, is paid on 1 July.
    assert_close(get("interest_expense_cash", "2025Q2"), 0.0);
    assert_close(get("interest_expense_cash", "2025Q3"), 2.0);
    // The waterfall ran in the first quarter with no claim to pay.
    let cashflows = result.cs_cashflows.as_ref().expect("capital cash flows");
    assert_eq!(
        cashflows.equity_distribution[&PeriodId::quarter(2025, 1).expect("quarter")],
        usd(1_000.0)
    );
}

/// The PIK metric is an input of the stage it decides: it may not read a
/// same-period capital output, directly or through another node.
#[test]
fn a_pik_metric_may_not_read_this_periods_capital_outputs() {
    let run = |metric: &str| {
        let mut waterfall = pik_toggle(Decimal::ONE, 0);
        waterfall
            .pik_toggle
            .as_mut()
            .expect("toggle")
            .liquidity_metric = metric.into();
        evaluate_2025_configured(
            "2025Q1..2025Q4",
            FinancialStatementInstrument::TermLoan(quarterly_loan()),
            waterfall,
            &|_| 1_000.0,
            &|_| 0.0,
            &[],
            &MarketContext::new(),
            &|builder| {
                builder
                    .compute("interest_alias", "cs.interest_expense_cash.total")
                    .expect("alias");
            },
        )
    };
    let error = run("interest_alias")
        .expect_err("metric reads the stage output")
        .to_string();
    assert!(error.contains("pik_toggle.liquidity_metric"), "{error}");
    assert!(error.contains("interest_alias"), "{error}");
    // A prior period is committed; the first period has none, so the metric
    // states its own fallback.
    run("coalesce(lag(cs.interest_expense_cash.total, 1), 0)")
        .expect("a prior period is committed");
}
