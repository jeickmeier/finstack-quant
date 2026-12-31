//! Prepayments made at a term loan's call price.
//!
//! Every amount is hand arithmetic on the authored terms: a loan callable at
//! 102 costs 20,000 of premium per 1,000,000 of principal.

use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, PeriodId, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    CapitalStructureCashflows, CashTrapSpec, CashTrapTrigger, DistributionGateSpec, EcfSweepSpec,
    FacilitySelection, PaymentClassSpec, PaymentPriority, PrepaymentPrice, PrepaymentSpec,
    ReserveSpec, ReserveTargetSpec, StatementProceedsSweepSpec, WaterfallSpec,
};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::fixed_income::bond::MakeWholeSpec;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::{
    ProceedsSource, ProceedsSweepRule,
};
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);
const CALL_SCHEDULE: Option<PrepaymentPrice> = Some(PrepaymentPrice::CallSchedule);

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite fixture amount")
}

fn quarter(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("quarter")
}

/// USD 20 million loan without coupons, so that every dollar paid is a
/// prepayment or its premium.
fn loan(id: &str, calls: &[(Date, f64, LoanCallType)]) -> TermLoan {
    let mut loan = TermLoan::example().expect("term loan example");
    loan.id = id.into();
    loan.notional_limit = usd(20_000_000.0);
    loan.issue_date = ISSUE;
    loan.maturity = date!(2028 - 01 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(0, 1),
    };
    loan.frequency = Tenor::annual();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = None;
    loan.amortization = AmortizationSpec::None;
    loan.call_schedule = (!calls.is_empty()).then(|| LoanCallSchedule {
        calls: calls
            .iter()
            .map(|(date, price, call_type)| LoanCall {
                date: *date,
                price_pct_of_par: *price,
                call_type: call_type.clone(),
            })
            .collect(),
    });
    loan
}

fn hard(price: f64) -> Vec<(Date, f64, LoanCallType)> {
    vec![(ISSUE, price, LoanCallType::Hard)]
}

fn voluntary(price: Option<PrepaymentPrice>) -> WaterfallSpec {
    WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::VoluntaryPrepayment,
            PaymentPriority::Equity,
        ],
        voluntary_prepayment: Some(PrepaymentSpec {
            amount: "request".into(),
            facilities: FacilitySelection::AllEligible,
            price,
        }),
        ..WaterfallSpec::default()
    }
}

/// Evaluate 2025 with the same `cash` and `request` in every quarter.
fn evaluate(
    debt: Vec<FinancialStatementInstrument>,
    waterfall: WaterfallSpec,
    (cash, request): (f64, f64),
    market: &MarketContext,
) -> crate::Result<StatementResult> {
    let mut builder = ModelBuilder::new("call-price");
    builder.periods("2025Q1..Q4", None).expect("quarters");
    for (node, amount) in [("cash", cash), ("request", request)] {
        let values: Vec<_> = (1..=4)
            .map(|q| (quarter(q), AmountOrScalar::scalar(amount)))
            .collect();
        builder.value(node, &values);
    }
    builder
        .compute("premium", "cs.prepayment_premium.total")
        .expect("premium node");
    for instrument in debt {
        let id = match &instrument {
            FinancialStatementInstrument::TermLoan(loan) => loan.id.to_string(),
            _ => "RCF".to_string(),
        };
        builder.add_debt(&id, instrument);
    }
    builder.waterfall(WaterfallSpec {
        available_cash_node: "cash".into(),
        ..waterfall
    });
    Evaluator::new().evaluate_with_market(
        &builder.build()?,
        market,
        ISSUE,
        ObservationCutoff::FullSnapshot,
    )
}

fn run(
    debt: Vec<FinancialStatementInstrument>,
    waterfall: WaterfallSpec,
    amounts: (f64, f64),
) -> CapitalStructureCashflows {
    evaluate(debt, waterfall, amounts, &MarketContext::new())
        .expect("evaluation")
        .cs_cashflows
        .expect("capital cashflows")
}

fn term(loan: TermLoan) -> FinancialStatementInstrument {
    FinancialStatementInstrument::TermLoan(loan)
}

#[test]
fn stepped_call_prices_apply_on_their_dates() {
    let stepped = loan(
        "TL",
        &[
            (ISSUE, 102.0, LoanCallType::Hard),
            (date!(2025 - 07 - 01), 101.0, LoanCallType::Hard),
            (date!(2025 - 10 - 01), 100.0, LoanCallType::Hard),
        ],
    );
    let result = evaluate(
        vec![term(stepped)],
        voluntary(CALL_SCHEDULE),
        (5_000_000.0, 1_000_000.0),
        &MarketContext::new(),
    )
    .expect("evaluation");
    let cs = result.cs_cashflows.as_ref().expect("capital cashflows");
    for (q, premium, balance, equity) in [
        (1, 20_000.0, 19_000_000.0, 3_980_000.0),
        (2, 20_000.0, 18_000_000.0, 3_980_000.0),
        (3, 10_000.0, 17_000_000.0, 3_990_000.0),
        (4, 0.0, 16_000_000.0, 4_000_000.0),
    ] {
        let period = quarter(q);
        let outcome = &cs.prepayments[&period][0];
        assert_eq!(outcome.paid, usd(1_000_000.0));
        assert_eq!(outcome.premium, usd(premium));
        assert_eq!(outcome.unpaid, usd(0.0));
        let row = &cs.by_instrument["TL"][&period];
        // The premium is neither principal nor interest expense.
        assert_eq!(row.principal_payment, usd(1_000_000.0));
        assert_eq!(row.voluntary_prepayment, Some(usd(1_000_000.0)));
        assert_eq!(row.prepayment_premium, Some(usd(premium)));
        assert_eq!(row.interest_expense_cash, usd(0.0));
        assert_eq!(row.debt_balance, usd(balance));
        assert_eq!(cs.equity_distribution[&period], usd(equity));
        assert_eq!(result.get("premium", &period), Some(premium));
    }
}

/// 10.10 million of cash at 101 repays 10.00 million and pays 0.10 million.
#[test]
fn cash_that_cannot_cover_the_premium_limits_principal() {
    let cs = run(
        vec![term(loan("TL", &hard(101.0)))],
        voluntary(CALL_SCHEDULE),
        (10_100_000.0, 15_000_000.0),
    );
    let first = &cs.prepayments[&quarter(1)][0];
    assert_eq!(first.requested, usd(15_000_000.0));
    assert_eq!(first.paid, usd(10_000_000.0));
    assert_eq!(first.premium, usd(100_000.0));
    assert_eq!(first.unpaid, usd(5_000_000.0));
    assert_eq!(cs.equity_distribution[&quarter(1)], usd(0.0));

    // Odd amounts keep every payable cent: 970.87 of principal costs 29.1261
    // of premium, rounded to 29.13, which uses exactly 1,000.00.
    let cs = run(
        vec![term(loan("TL", &hard(103.0)))],
        voluntary(CALL_SCHEDULE),
        (1_000.0, 5_000.0),
    );
    let first = &cs.prepayments[&quarter(1)][0];
    assert_eq!(first.paid, usd(970.87));
    assert_eq!(first.premium, usd(29.13));
}

#[test]
fn a_loan_in_its_non_call_period_is_skipped_unless_par_is_elected() {
    let non_call = loan("TL", &[(date!(2025 - 07 - 01), 102.0, LoanCallType::Hard)]);
    let amounts = (5_000_000.0, 1_000_000.0);
    let cs = run(
        vec![term(non_call.clone())],
        voluntary(CALL_SCHEDULE),
        amounts,
    );
    let skipped = &cs.prepayments[&quarter(2)][0];
    assert_eq!(skipped.paid, usd(0.0));
    assert_eq!(skipped.unpaid, usd(1_000_000.0));
    assert_eq!(skipped.not_callable, ["TL"]);
    let called = &cs.prepayments[&quarter(3)][0];
    assert_eq!(called.paid, usd(1_000_000.0));
    assert_eq!(called.premium, usd(20_000.0));
    assert!(called.not_callable.is_empty());

    let cs = run(
        vec![term(non_call)],
        voluntary(Some(PrepaymentPrice::AtPar)),
        amounts,
    );
    for q in 1..=4 {
        let outcome = &cs.prepayments[&quarter(q)][0];
        assert_eq!(outcome.paid, usd(1_000_000.0));
        assert_eq!(outcome.premium, usd(0.0));
        assert!(outcome.not_callable.is_empty());
    }
}

#[test]
fn a_soft_call_and_an_uncalled_loan_prepay_at_par() {
    let amounts = (5_000_000.0, 1_000_000.0);
    let soft = loan("TL", &[(ISSUE, 101.0, LoanCallType::Soft)]);
    let at_par = run(vec![term(loan("TL", &[]))], voluntary(None), amounts);
    for (instrument, price) in [
        (soft, CALL_SCHEDULE),
        (loan("TL", &[]), CALL_SCHEDULE),
        (loan("TL", &[]), Some(PrepaymentPrice::AtPar)),
    ] {
        let cs = run(vec![term(instrument)], voluntary(price), amounts);
        assert_eq!(cs.prepayments, at_par.prepayments);
        assert_eq!(
            serde_json::to_value(&cs.by_instrument).expect("rows"),
            serde_json::to_value(&at_par.by_instrument).expect("rows")
        );
        assert_eq!(cs.equity_distribution, at_par.equity_distribution);
    }
    assert_eq!(
        at_par.by_instrument["TL"][&quarter(4)].debt_balance,
        usd(16_000_000.0)
    );
}

/// A revolver is repaid at par beside a loan called at 102. Equal principal
/// shares cost 2.02 per pair, so 10.10 million repays 5 million on each.
#[test]
fn a_revolver_and_a_called_loan_share_principal_pro_rata() {
    let mut revolver = RevolvingCredit::example().expect("revolver example");
    revolver.id = "RCF".into();
    revolver.commitment = usd(20_000_000.0);
    revolver.drawn = usd(20_000_000.0);
    revolver.issue_date = ISSUE;
    revolver.maturity = date!(2028 - 01 - 01);
    revolver.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(0, 1),
    };
    revolver.fees = RevolvingCreditFees::flat(0.0, 0.0, 0.0).expect("no fees");
    revolver.draw_repay_spec = DrawRepaySpec::Deterministic(Vec::new());
    revolver.lc = None;
    let discount = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", ISSUE, 0.04, DayCount::Act365F).expect("flat curve"))
        .expect("market");
    let result = evaluate(
        vec![
            term(loan("TL", &hard(102.0))),
            FinancialStatementInstrument::RevolvingCredit(revolver),
        ],
        voluntary(CALL_SCHEDULE),
        (10_100_000.0, 40_000_000.0),
        &discount,
    )
    .expect("evaluation");
    let cs = result.cs_cashflows.as_ref().expect("capital cashflows");
    let first = quarter(1);
    for (id, premium) in [("TL", 100_000.0), ("RCF", 0.0)] {
        let row = &cs.by_instrument[id][&first];
        assert_eq!(row.voluntary_prepayment, Some(usd(5_000_000.0)), "{id}");
        assert_eq!(row.prepayment_premium, Some(usd(premium)), "{id}");
    }
    assert_eq!(cs.prepayments[&first][0].premium, usd(100_000.0));
}

/// The senior loan takes the whole prepayment, so a junior make-whole needs no
/// reference curve until a payment reaches it.
#[test]
fn a_class_the_prepayment_does_not_reach_needs_no_price() {
    let class = |id: &str, rank: u32, instrument: &str| PaymentClassSpec {
        id: id.into(),
        rank,
        instrument_ids: vec![instrument.into()],
    };
    let junior = loan(
        "JR",
        &[(
            ISSUE,
            101.0,
            LoanCallType::MakeWhole(MakeWholeSpec {
                reference_curve_id: CurveId::new("USD-TSY"),
                spread_bp: 50.0,
            }),
        )],
    );
    let prepay = |request: f64| {
        evaluate(
            vec![term(loan("SR", &[])), term(junior.clone())],
            WaterfallSpec {
                payment_classes: vec![class("1L", 1, "SR"), class("2L", 2, "JR")],
                ..voluntary(CALL_SCHEDULE)
            },
            (25_000_000.0, request),
            &MarketContext::new(),
        )
    };
    let result = prepay(1_000_000.0).expect("the senior loan takes it all");
    let cs = result.cs_cashflows.as_ref().expect("capital cashflows");
    assert_eq!(cs.prepayments[&quarter(1)][0].paid, usd(1_000_000.0));
    // The senior loan is only 20 million.
    let error = prepay(21_000_000.0).expect_err("no curve").to_string();
    assert!(error.contains("'JR'"), "{error}");
}

/// Cash too small to repay one more cent of the senior loan with its premium
/// is not passed to the junior class.
#[test]
fn a_junior_class_does_not_receive_cash_the_senior_premium_blocks() {
    let class = |id: &str, rank: u32, instrument: &str| PaymentClassSpec {
        id: id.into(),
        rank,
        instrument_ids: vec![instrument.into()],
    };
    let cs = run(
        vec![term(loan("SR", &hard(150.0))), term(loan("JR", &[]))],
        WaterfallSpec {
            payment_classes: vec![class("1L", 1, "SR"), class("2L", 2, "JR")],
            ..voluntary(CALL_SCHEDULE)
        },
        (0.01, 1_000.0),
    );
    assert_eq!(cs.prepayments[&quarter(1)][0].paid, usd(0.0));
    assert_eq!(cs.equity_distribution[&quarter(1)], usd(0.01));
}

/// Each priority that prepays from an authored amount: 1,000,000 of principal
/// at 102 costs 20,000 more, and at par nothing more.
#[test]
fn every_sized_prepayment_pays_the_elected_price() {
    let facilities = FacilitySelection::AllEligible;
    let rung = |priority: PaymentPriority| WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            priority,
            PaymentPriority::Equity,
        ],
        ..WaterfallSpec::default()
    };
    let sweep = |price, payment_lag_days| WaterfallSpec {
        ecf_sweep: Some(EcfSweepSpec {
            cash_measure: "request".into(),
            deductions: Vec::new(),
            credits: Vec::new(),
            sweep_fraction: 1.0,
            facilities: facilities.clone(),
            price,
            payment_lag_days,
            step_down: None,
        }),
        ..rung(PaymentPriority::Sweep)
    };
    let proceeds = |price, reinvestment_window_days| WaterfallSpec {
        proceeds_sweeps: vec![StatementProceedsSweepSpec {
            rule: ProceedsSweepRule {
                source: ProceedsSource::AssetDisposal,
                sweep_fraction: 1.0,
                de_minimis_threshold: None,
                reinvestment_window_days,
                application_order: None,
            },
            proceeds_expression: "request".into(),
            reinvestment_expression: None,
            facilities: facilities.clone(),
            price,
        }],
        ..rung(PaymentPriority::MandatoryPrepayment)
    };
    for (price, premium) in [
        (CALL_SCHEDULE, 20_000.0),
        (Some(PrepaymentPrice::AtPar), 0.0),
    ] {
        for (name, waterfall) in [
            ("voluntary", voluntary(price)),
            (
                "mandatory",
                WaterfallSpec {
                    mandatory_prepayment: Some(PrepaymentSpec {
                        amount: "request".into(),
                        facilities: facilities.clone(),
                        price,
                    }),
                    ..rung(PaymentPriority::MandatoryPrepayment)
                },
            ),
            ("sweep", sweep(price, None)),
            ("lagged sweep", sweep(price, Some(0))),
            ("proceeds", proceeds(price, None)),
            ("lagged proceeds", proceeds(price, Some(0))),
        ] {
            let cs = run(
                vec![term(loan("TL", &hard(102.0)))],
                waterfall,
                (5_000_000.0, 1_000_000.0),
            );
            let first = quarter(1);
            let row = &cs.by_instrument["TL"][&first];
            assert_eq!(row.principal_payment, usd(1_000_000.0), "{name}");
            assert_eq!(row.prepayment_premium, Some(usd(premium)), "{name}");
            assert_eq!(cs.prepayments[&first][0].premium, usd(premium), "{name}");
            assert_eq!(
                cs.equity_distribution[&first],
                usd(4_000_000.0 - premium),
                "{name}"
            );
        }
    }
}

/// Trapped cash pays both the principal and its premium: 1,020,000 repays
/// 1,000,000 at 102.
#[test]
fn trapped_cash_pays_its_own_premium() {
    let gate = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        distribution_gate: Some(DistributionGateSpec {
            condition: "request > 1".into(),
            trap_sweep_facilities: Some(FacilitySelection::AllEligible),
            trap_sweep_price: CALL_SCHEDULE,
        }),
        ..WaterfallSpec::default()
    };
    let trap = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Reserve,
            PaymentPriority::Equity,
        ],
        reserves: vec![ReserveSpec {
            id: "trap".into(),
            opening_balance: usd(0.0),
            target: ReserveTargetSpec::Fixed { amount: usd(0.0) },
            allow_debt_service_draw: false,
            release_excess: false,
            cash_trap: Some(CashTrapSpec {
                trigger: CashTrapTrigger::Expression {
                    condition: "request < 1".into(),
                },
                trap_fraction: 1.0,
            }),
            sweep_trapped_to: Some(FacilitySelection::AllEligible),
            sweep_trapped_price: CALL_SCHEDULE,
        }],
        ..WaterfallSpec::default()
    };
    for waterfall in [gate, trap] {
        let cs = run(
            vec![term(loan("TL", &hard(102.0)))],
            waterfall,
            (1_020_000.0, 0.0),
        );
        let first = quarter(1);
        let row = &cs.by_instrument["TL"][&first];
        assert_eq!(row.sweep_prepayment, Some(usd(1_000_000.0)));
        assert_eq!(row.prepayment_premium, Some(usd(20_000.0)));
        assert_eq!(cs.equity_distribution[&first], usd(0.0));
        assert_eq!(row.debt_balance, usd(19_000_000.0));
    }
}

/// An 8% annual-pay loan with a make-whole at the flat 4% reference curve plus
/// 50 bp, prepaid by 1,000,000 on 31 December 2025, one day before its coupon.
///
/// The premiums were computed at 40 digits with Python's `decimal`, outside
/// this repository's code. Per unit of principal the price is
/// `c e^(-k) + 0.08 e^(-366k) + 1.08 e^(-731k) - c` with `k = 0.045/365`, where
/// `c` is the 2025 coupon, all of it accrued. `c` is 0.08 for a loan without
/// earlier prepayments. After 1,000,000 repaid at each earlier quarter end it is
/// `0.08 x (20 + 19 + 18 + 17) / 4 / 17`, because the coupon still owes interest
/// on the larger balances.
#[test]
fn a_make_whole_prices_the_loan_that_is_left() {
    let make_whole = |first_call: Date| {
        let mut loan = loan(
            "TL",
            &[(
                first_call,
                101.0,
                LoanCallType::MakeWhole(MakeWholeSpec {
                    reference_curve_id: CurveId::new("USD-TSY"),
                    spread_bp: 50.0,
                }),
            )],
        );
        loan.rate = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        };
        term(loan)
    };
    let fourth_quarter = date!(2025 - 10 - 01);
    let amounts = (5_000_000.0, 1_000_000.0);
    for (first_call, rate, premium) in [
        (fourth_quarter, 0.04, 63_384.50),
        (ISSUE, 0.04, 63_383.63),
        // At 9.5% the remaining payments are worth less than the 101 floor.
        (fourth_quarter, 0.09, 10_000.0),
    ] {
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-TSY", ISSUE, rate, DayCount::Act365F).expect("flat curve"),
            )
            .expect("market");
        let result = evaluate(
            vec![make_whole(first_call)],
            voluntary(CALL_SCHEDULE),
            amounts,
            &market,
        )
        .expect("evaluation");
        let cs = result.cs_cashflows.as_ref().expect("capital cashflows");
        assert_eq!(cs.prepayments[&quarter(4)][0].premium, usd(premium));
    }

    let error = evaluate(
        vec![make_whole(ISSUE)],
        voluntary(CALL_SCHEDULE),
        amounts,
        &MarketContext::new(),
    )
    .expect_err("no reference curve")
    .to_string();
    assert!(error.contains("'TL'"), "{error}");
    assert!(error.contains("USD-TSY"), "{error}");
    // Nothing is priced, and no curve is needed, when nothing is prepaid.
    evaluate(
        vec![make_whole(ISSUE)],
        voluntary(CALL_SCHEDULE),
        (5_000_000.0, 0.0),
        &MarketContext::new(),
    )
    .expect("no prepayment requested");
}
