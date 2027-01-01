//! Integration tests for Cash Flow Waterfall & Sweep Mechanics

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, PeriodId, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{EcfSweepSpec, WaterfallSpec};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use time::Month;

#[test]
fn test_ecf_sweep_basic() {
    // Create a simple model with a term loan and ECF sweep
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let model = {
        let mut model_builder = ModelBuilder::new("ecf_test");
        model_builder
            .periods("2025Q1..2025Q2", None)
            .expect("valid periods");
        model_builder.value(
            "cash",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_000_000_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_000_000_000.0),
                ),
            ],
        );
        model_builder.value(
            "ebitda",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_000_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_100_000.0),
                ),
            ],
        );
        model_builder.value(
            "taxes",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(200_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(220_000.0),
                ),
            ],
        );
        model_builder.value(
            "capex",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
            ],
        );
        model_builder.add_debt(
            "TL-001",
            FinancialStatementInstrument::TermLoan(
                TermLoan::builder()
                    .id("TL-001".into())
                    .currency(Currency::USD)
                    .notional_limit(
                        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                    )
                    .issue_date(issue)
                    .maturity(maturity)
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
                    .expect("valid term loan"),
            ),
        );
        model_builder.waterfall(WaterfallSpec {
            ecf_sweep: Some(EcfSweepSpec {
                cash_measure: "ebitda".to_string(),
                deductions: vec![
                    crate::capital_structure::EcfTerm::Input {
                        expression: "taxes".to_string(),
                    },
                    crate::capital_structure::EcfTerm::Input {
                        expression: "capex".to_string(),
                    },
                    crate::capital_structure::EcfTerm::PaidCashInterest,
                    crate::capital_structure::EcfTerm::PaidFees,
                    crate::capital_structure::EcfTerm::PaidScheduledPrincipal,
                ],
                credits: Vec::new(),
                sweep_fraction: 0.5,
                facilities: crate::capital_structure::FacilitySelection::AllEligible,
                payment_lag_days: None,
                step_down: None,
                price: None,
            }),
            priority_of_payments: vec![
                finstack_quant_statements::capital_structure::PaymentPriority::Fees,
                finstack_quant_statements::capital_structure::PaymentPriority::Interest,
                finstack_quant_statements::capital_structure::PaymentPriority::Amortization,
                finstack_quant_statements::capital_structure::PaymentPriority::Sweep,
                finstack_quant_statements::capital_structure::PaymentPriority::Equity,
            ],
            available_cash_node: "cash".into(),
            pik_toggle: None,
            ..Default::default()
        });
        model_builder.build().expect("model should build")
    };

    // Create market context
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve should build");
    let market_ctx = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Evaluate model
    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate_with_market(
            &model,
            &market_ctx,
            issue,
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("evaluation should succeed");

    // ECF worksheet, USD. Half of 700,000 before the first payment.
    // April 1 pays the original 90-day Act/360 coupon of 125,000.
    // Half of the remaining 655,000 is swept in Q2. The independent
    // settlement rows use exact dollar amounts.
    let cs = results.cs_cashflows.as_ref().expect("capital structure");
    for (quarter, interest, swept, close, equity) in [
        (1, 0.0, 350_000.0, 9_650_000.0, 999_650_000.0),
        (2, 125_000.0, 327_500.0, 9_322_500.0, 999_547_500.0),
    ] {
        let id = PeriodId::quarter(2025, quarter).expect("quarter");
        let loan = &cs.by_instrument["TL-001"][&id];
        assert_eq!(loan.interest_expense_cash.amount(), interest);
        assert_eq!(loan.sweep_prepayment.expect("sweep").amount(), swept);
        assert_eq!(loan.principal_payment.amount(), swept);
        assert_eq!(loan.debt_balance.amount(), close);
        assert_eq!(cs.equity_distribution[&id].amount(), equity);
    }

    // Verify that EBITDA values are present
    assert!(
        results
            .get(
                "ebitda",
                &PeriodId::quarter(2025, 1).expect("valid period fixture")
            )
            .is_some()
    );
    assert_eq!(
        results.get(
            "ebitda",
            &PeriodId::quarter(2025, 1).expect("valid period fixture")
        ),
        Some(1_000_000.0)
    );
}

// Test dated contractual flows directly and through the complete evaluator.
mod period_flow_waterfall_integration {
    use crate::builder::ModelBuilder;
    use crate::evaluator::{Evaluator, ObservationCutoff};
    use crate::types::{AmountOrScalar, FinancialStatementInstrument};
    use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::cashflow::{CashFlow, CashFlowParams};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, PeriodId};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_statements::capital_structure::{WaterfallSpec, calculate_period_flows};
    use time::Month;

    fn schedule(flows: Vec<CashFlow>, notional: f64, issue_date: Date) -> CashFlowSchedule {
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

    /// Conservation through the full pipeline: an amortizing loan's fees +
    /// cash interest + principal + equity must equal available cash.
    #[test]
    fn waterfall_with_contractual_flows_conserves_available_cash() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let period = finstack_quant_core::dates::build_periods("2025Q1..2025Q1", None)
            .expect("reporting quarter")
            .into_periods()
            .remove(0);

        let instrument = schedule(
            vec![
                CashFlowParams::new(
                    Date::from_calendar_date(2025, Month::February, 15).expect("valid date"),
                    None,
                    Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
                    CFKind::Fixed,
                    0.25,
                    Some(0.04),
                )
                .with_accrual(
                    finstack_quant_core::cashflow::CashFlowAccrual::new(
                        issue,
                        time::macros::date!(2025 - 02 - 15),
                        DayCount::Act365F,
                        None,
                        Default::default(),
                    )
                    .expect("original coupon period"),
                )
                .build()
                .expect("valid cashflow"),
                {
                    let cash = Money::new(50_000.0, Currency::USD).expect("valid money fixture");
                    CashFlowParams::new(
                        Date::from_calendar_date(2025, Month::March, 15).expect("valid date"),
                        None,
                        cash,
                        CFKind::Amortization,
                        0.0,
                        None,
                    )
                    .with_principal(
                        Money::from((-50_000_i64, Currency::USD)),
                        Date::from_calendar_date(2025, Month::March, 15).expect("valid date"),
                    )
                    .build()
                    .expect("valid cashflow")
                },
            ],
            1_000_000.0,
            issue,
        );

        let market_ctx = MarketContext::new();
        let opening = Money::from((1_000_000_i64, Currency::USD));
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
        let (breakdown, _, _) =
            calculate_period_flows(&bond, &period, opening, &market_ctx, issue, None)
                .expect("period flows");

        assert_eq!(breakdown.debt_balance.amount(), 950_000.0);
        assert_eq!(breakdown.interest_expense_cash.amount(), 10_000.0);
        assert_eq!(breakdown.principal_payment.amount(), 50_000.0);

        let waterfall = WaterfallSpec {
            available_cash_node: "cash_available".into(),
            priority_of_payments: vec![
                finstack_quant_statements::capital_structure::PaymentPriority::Fees,
                finstack_quant_statements::capital_structure::PaymentPriority::Interest,
                finstack_quant_statements::capital_structure::PaymentPriority::Amortization,
                finstack_quant_statements::capital_structure::PaymentPriority::Equity,
            ],
            ecf_sweep: None,
            pik_toggle: None,
            ..Default::default()
        };

        let mut builder = ModelBuilder::new("contractual-debt");
        builder
            .periods("2025Q1..2025Q1", None)
            .expect("reporting quarter");
        builder.add_debt("TL-1", FinancialStatementInstrument::Bond(bond));
        builder.waterfall(waterfall);
        builder.value(
            "cash_available",
            &[(period.get_id(), AmountOrScalar::scalar(100_000.0))],
        );
        let model = builder.build().expect("valid waterfall");
        let result = Evaluator::new()
            .evaluate_with_market(&model, &market_ctx, issue, ObservationCutoff::FullSnapshot)
            .expect("debt service")
            .cs_cashflows
            .expect("debt flows");
        let tl = &result.by_instrument["TL-1"][&period.get_id()];
        let equity = result.equity_distribution[&period.get_id()].amount();
        assert_eq!(tl.fees.amount(), 0.0);
        assert_eq!(tl.debt_balance.amount(), 950_000.0);
        assert_eq!(result.available_cash[&period.get_id()].amount(), 100_000.0);
        assert!((tl.interest_expense_cash.amount() - 10_000.0).abs() < 1e-9);
        assert!((tl.principal_payment.amount() - 50_000.0).abs() < 1e-9);
        assert!((equity - 40_000.0).abs() < 1e-9);
    }

    #[test]
    fn evaluation_rejects_a_waterfall_without_its_cash_input() {
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
        let mut builder = ModelBuilder::new("missing-pool");
        builder.periods("2025Q1..2025Q1", None).expect("quarter");
        builder.add_debt(
            "TL",
            FinancialStatementInstrument::Bond(Bond::example().expect("valid bond")),
        );
        builder
            .compute("balance", "cs.debt_balance.TL")
            .expect("balance formula");
        builder.waterfall(WaterfallSpec::default());
        let error = builder
            .build()
            .and_then(|model| {
                Evaluator::new().evaluate_with_market(
                    &model,
                    &MarketContext::new(),
                    time::macros::date!(2025 - 01 - 01),
                    ObservationCutoff::FullSnapshot,
                )
            })
            .expect_err("no available cash");
        assert!(error.to_string().contains("cash"), "{error}");
    }

    /// Forward-dated instruments must report a zero balance before issuance
    /// (review: pre-issue periods fell back to the first *future* outstanding
    /// entry, i.e. the full notional).
    #[test]
    fn forward_dated_instrument_reports_zero_balance_before_issuance() {
        let issue = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        // Real forward-funded USD debt. The first coupon pays in Q4.
        use finstack_quant_core::types::{CurveId, InstrumentId, Rate};

        let bond = {
    let __issue = issue;
    let __maturity = time::macros::date!(2027 - 10 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.08).expect("coupon");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            .id(InstrumentId::new("DDTL-1"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .custom_cashflows_opt(Some(schedule(
                vec![
                    {
                        let cash =
                            Money::new(-1_000_000.0, Currency::USD).expect("valid money fixture");
                        CashFlowParams::new(issue, None, cash, CFKind::Notional, 0.0, None)
                            .with_principal(Money::from((1_000_000_i64, Currency::USD)), issue)
                            .build()
                            .expect("valid cashflow")
                    },
                    CashFlowParams::new(
                        Date::from_calendar_date(2025, Month::November, 15).expect("valid date"),
                        None,
                        Money::new(20_000.0, Currency::USD).expect("valid money fixture"),
                        CFKind::Fixed,
                        0.25,
                        Some(0.08),
                    )
                    .with_accrual(
                        finstack_quant_core::cashflow::CashFlowAccrual::new(
                            issue,
                            time::macros::date!(2025 - 11 - 15),
                            DayCount::Act365F,
                            None,
                            Default::default(),
                        )
                        .expect("original coupon period"),
                    )
                    .build()
                    .expect("valid cashflow"),
                ],
                // The dated draw establishes the principal; an opening notional
                // that also held it would double the schedule's balance.
                0.0,
                issue,
            )))
            .build()
    })
}
        .expect("valid bond");
        let cashflows = crate::support::bond_flows([("DDTL-1", bond)], "2025Q1..2025Q4", as_of);
        let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let q2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let q3 = PeriodId::quarter(2025, 3).expect("valid period fixture");
        let q4 = PeriodId::quarter(2025, 4).expect("Q4");
        assert_eq!(
            cashflows.by_instrument["DDTL-1"][&q4]
                .interest_expense_cash
                .amount(),
            20_000.0
        );
        for pre in [q1, q2] {
            assert_eq!(
                cashflows
                    .get_component("debt_balance", "DDTL-1", &pre)
                    .expect("balance present"),
                0.0,
                "pre-issuance period {pre} must report zero debt balance"
            );
        }
        assert_eq!(
            cashflows
                .get_component("debt_balance", "DDTL-1", &q3)
                .expect("balance present"),
            1_000_000.0,
            "post-issuance balance must equal the funded notional"
        );
    }
}
